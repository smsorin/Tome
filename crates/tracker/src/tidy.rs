//! Removes the empty bullets in all notes, when asked to on the settings page
//! (D-060). New ones are removed by the browser when an edited page is left.

use anyhow::Context;
use serde::Serialize;
use ts_rs::TS;

use crate::{AppState, write};

/// How many there are, or were.
#[derive(Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct EmptyBullets {
    pub bullets: usize,
    pub pages: usize,
}

/// A page without its empty bullets.
struct Tidied {
    path: String,
    text: String,
    removed: usize,
}

impl AppState {
    pub fn empty_bullets(&self) -> anyhow::Result<EmptyBullets> {
        Ok(count(&self.tidied()?))
    }

    pub fn remove_empty_bullets(&self) -> anyhow::Result<EmptyBullets> {
        let _guard = self.writes.lock().expect("write lock poisoned");
        let tidied = self.tidied()?;
        if !tidied.is_empty() {
            let changed: Vec<_> = tidied.iter().map(|t| t.path.as_str()).collect();
            self.in_one_commit("tracker: remove empty bullets", &changed, || {
                for Tidied { path, text, .. } in &tidied {
                    write::atomic_write(self.graph.root(), path, text)
                        .with_context(|| format!("writing {path}"))?;
                }
                Ok(())
            })?;
        }
        Ok(count(&tidied))
    }

    /// The pages, journals and done tasks that have some.
    fn tidied(&self) -> anyhow::Result<Vec<Tidied>> {
        let open = self.graph.list_pages()?.into_iter().map(|p| p.path);
        let done = self.graph.done_files()?.into_iter().map(|(_, path)| path);
        let mut out = Vec::new();
        for path in open.chain(done) {
            let text = self.graph.read(&path)?;
            if let Some((text, removed)) = graph::tidy::tidy(&text) {
                out.push(Tidied {
                    path,
                    text,
                    removed,
                });
            }
        }
        Ok(out)
    }
}

fn count(tidied: &[Tidied]) -> EmptyBullets {
    EmptyBullets {
        bullets: tidied.iter().map(|t| t.removed).sum(),
        pages: tidied.len(),
    }
}
