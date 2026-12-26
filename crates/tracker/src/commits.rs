//! Commits what's edited in Tracker by itself, in batches (V1, D-010, D-052).

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;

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
        let now = Instant::now();
        let mut batch = self.batch.lock().expect("batch lock poisoned");
        let batch = batch.get_or_insert_with(|| Batch {
            first: now,
            last: now,
            paths: BTreeSet::new(),
        });
        batch.last = now;
        batch.paths.extend(paths.into_iter().map(str::to_owned));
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
        let batch = self.commits.batch.lock().expect("batch lock poisoned");
        let paths = { batch }.take().map(|b| b.paths);
        let Some(paths) = paths else { return };
        let list = paths.iter().map(String::as_str).collect::<Vec<_>>();
        match self.repo.commit(&format!("tracker: {}", list.join(", "))) {
            Ok(true) => tracing::info!(files = paths.len(), "committed"),
            // Edited back, or committed by the user.
            Ok(false) => return self.commits.failed(None),
            Err(e) => {
                tracing::error!("committing failed, trying again later: {e}");
                self.commits.failed(Some(e.to_string()));
                return self.commits.edited(list);
            }
        }
        let moved = self.repo.advance_bookmark(BOOKMARK);
        let error = moved.err().map(|e| {
            let error = format!("the bookmark {BOOKMARK} can't be moved to the commit: {e}");
            tracing::warn!("committed, but {error}");
            error
        });
        self.commits.failed(error);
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
