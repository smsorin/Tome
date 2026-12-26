//! Commits what's edited in Tracker by itself, in batches (V1, D-010, D-052).

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::Context;
use serde::Serialize;
use tokio::sync::Notify;
use tokio::time::Instant;
use ts_rs::TS;

use crate::AppState;

/// The bookmark that's moved to each commit (V4).
const BOOKMARK: &str = "main";

pub struct Commits {
    batch: Mutex<Option<Batch>>,
    /// Why the last commit failed, if it did.
    error: Mutex<Option<String>>,
    started: Notify,
    /// Commit once there was no edit for this long...
    pub idle: Duration,
    /// ...or at the latest this long after the first one.
    pub longest: Duration,
}

/// Edits that aren't committed yet.
struct Batch {
    first: Instant,
    last: Instant,
    paths: BTreeSet<String>,
}

/// For the settings page.
#[derive(Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct CommitsStatus {
    /// When the last commit was made, by Tracker or not (Unix time).
    #[ts(type = "number | null")]
    pub last: Option<i64>,
    /// How many files were edited in Tracker since.
    pub waiting: usize,
    /// When those are committed at the latest, if there are no more edits.
    #[ts(type = "number | null")]
    pub due: Option<i64>,
    /// Why the last try failed, if it did.
    pub error: Option<String>,
}

impl Default for Commits {
    fn default() -> Self {
        Self {
            batch: Mutex::new(None),
            error: Mutex::new(None),
            started: Notify::new(),
            idle: Duration::from_secs(10 * 60),
            longest: Duration::from_secs(60 * 60),
        }
    }
}

impl Commits {
    /// Tracker wrote `paths`.
    pub fn edited<'a>(&self, paths: impl IntoIterator<Item = &'a str>) {
        let mut paths = paths.into_iter().peekable();
        if paths.peek().is_none() {
            return;
        }
        let now = Instant::now();
        let mut batch = self.batch.lock().expect("batch lock poisoned");
        let batch = batch.get_or_insert_with(|| Batch {
            first: now,
            last: now,
            paths: BTreeSet::new(),
        });
        batch.last = now;
        batch.paths.extend(paths.map(str::to_owned));
        self.started.notify_one();
    }

    pub fn status(&self, last: Option<i64>) -> CommitsStatus {
        let batch = self.batch.lock().expect("batch lock poisoned");
        let waiting = batch.as_ref().map_or(0, |b| b.paths.len());
        drop(batch);
        CommitsStatus {
            last,
            waiting,
            due: self.due().map(crate::unix_time),
            error: self.error.lock().expect("error lock poisoned").clone(),
        }
    }

    fn failed(&self, error: Option<String>) {
        *self.error.lock().expect("error lock poisoned") = error;
    }

    /// When to commit, if there's anything to.
    fn due(&self) -> Option<Instant> {
        let batch = self.batch.lock().expect("batch lock poisoned");
        let batch = batch.as_ref()?;
        Some((batch.last + self.idle).min(batch.first + self.longest))
    }
}

impl AppState {
    /// Commits everything in the working copy, if something was edited in
    /// Tracker since the last commit. After a failure, the next try is after
    /// the usual wait.
    pub fn commit_edits(&self) {
        let _guard = self.writes.lock().expect("write lock poisoned");
        if self.commits.due().is_some() {
            // Logged, and shown on the settings page.
            let _ = self.commit_all(None);
        }
    }

    /// Commits everything in the working copy at once, with `message`, or else
    /// one that lists the edited files. Call it with the lock on writes held.
    pub(crate) fn commit_all(&self, message: Option<&str>) -> vcs::Result<()> {
        let batch = self.commits.batch.lock().expect("batch lock poisoned");
        let paths = { batch }.take().map(|b| b.paths).unwrap_or_default();
        let list = paths.iter().map(String::as_str).collect::<Vec<_>>();
        let edits = match list.join(", ") {
            none if none.is_empty() => "tracker: changes made elsewhere".to_owned(),
            files => format!("tracker: {files}"),
        };
        match self.repo.commit(message.unwrap_or(&edits)) {
            Ok(true) => tracing::info!(files = paths.len(), "committed"),
            Ok(false) => {
                // Edited back, or committed by the user.
                self.commits.failed(None);
                return Ok(());
            }
            Err(e) => {
                tracing::error!("committing failed, trying again later: {e}");
                self.commits.failed(Some(e.to_string()));
                self.commits.edited(list);
                return Err(e);
            }
        }
        let moved = self.repo.advance_bookmark(BOOKMARK);
        let error = moved.err().map(|e| {
            let error = format!("the bookmark {BOOKMARK} can't be moved to the commit: {e}");
            tracing::warn!("committed, but {error}");
            error
        });
        self.commits.failed(error);
        Ok(())
    }
}

impl AppState {
    /// Changes many files at once, in a commit of its own so that it can be
    /// undone: all of `changed`, or none if `write` fails. Call it with the
    /// lock on writes held.
    pub(crate) fn in_one_commit(
        &self,
        message: &str,
        changed: &[&str],
        write: impl FnOnce() -> anyhow::Result<()>,
    ) -> anyhow::Result<()> {
        self.commit_all(None)
            .context("nothing was changed, as the notes can't be committed first")?;
        if let Err(e) = write() {
            // Back to how it was: there's nothing but this since the commit.
            self.repo.restore()?;
            return Err(e.context("nothing was changed"));
        }
        let index = self.graph.build_index()?;
        self.update_index(|current| *current = index);
        tracing::info!(files = changed.len(), "{message}");
        if self.commit_all(Some(message)).is_err() {
            self.commits.edited(changed.iter().copied()); // tried again later
        }
        Ok(())
    }
}

/// Commits when it's time, for as long as the server runs.
pub async fn run(state: Arc<AppState>) {
    loop {
        match state.commits.due() {
            None => state.commits.started.notified().await,
            Some(due) if due > Instant::now() => tokio::time::sleep_until(due).await,
            Some(_) => {
                let state = state.clone();
                let done = tokio::task::spawn_blocking(move || state.commit_edits()).await;
                done.expect("committing doesn't panic");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn is_due_after_a_pause_or_an_hour() {
        let commits = Commits::default();
        assert_eq!(commits.due(), None);
        let start = Instant::now();
        let minutes = |m: u64| Duration::from_secs(m * 60);
        commits.edited(["a.md"]);
        assert_eq!(commits.due(), Some(start + minutes(10)));
        tokio::time::advance(minutes(5)).await;
        commits.edited(["a.md"]);
        assert_eq!(commits.due(), Some(start + minutes(15)));
        tokio::time::advance(minutes(50)).await;
        commits.edited(["b.md"]);
        assert_eq!(commits.due(), Some(start + minutes(60)));
    }
}
