//! LogSeq-style graph: discovering pages/journals on disk, parsing and indexing them.
//!
//! The format is documented in `documents/logseq-format.md`. This crate is pure
//! (no HTTP, no VCS) so it can be tested in isolation.

mod names;

use std::path::{Path, PathBuf};

use serde::Serialize;
use ts_rs::TS;

pub use names::{journal_date_from_file_stem, page_title_from_file_stem};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("graph root {0} is not a directory")]
    NotADirectory(PathBuf),
    #[error("failed to scan graph: {0}")]
    Walk(#[from] walkdir::Error),
}

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum PageKind {
    Page,
    Journal,
}

/// A page as listed in the page index (no content).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct PageSummary {
    /// Normalized (lowercase) name, used for matching references.
    pub id: String,
    /// Display title, original casing.
    pub title: String,
    pub kind: PageKind,
    /// Path relative to the graph root, with `/` separators.
    pub path: String,
    /// ISO date (`YYYY-MM-DD`) for journals.
    pub journal_date: Option<String>,
}

/// An opened graph directory.
#[derive(Debug)]
pub struct Graph {
    root: PathBuf,
}

impl Graph {
    pub fn open(root: impl Into<PathBuf>) -> Result<Self> {
        let root = root.into();
        if !root.is_dir() {
            return Err(Error::NotADirectory(root));
        }
        Ok(Self { root })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Lists all pages and journals, sorted by kind then title.
    pub fn list_pages(&self) -> Result<Vec<PageSummary>> {
        let mut out = Vec::new();
        for (dir, kind) in [("pages", PageKind::Page), ("journals", PageKind::Journal)] {
            let dir_path = self.root.join(dir);
            if !dir_path.is_dir() {
                continue;
            }
            for entry in walkdir::WalkDir::new(&dir_path).min_depth(1).max_depth(1) {
                let entry = entry?;
                let path = entry.path();
                if !entry.file_type().is_file() || path.extension().is_none_or(|e| e != "md") {
                    continue;
                }
                let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                    continue;
                };
                let (title, journal_date) = match kind {
                    PageKind::Journal => match journal_date_from_file_stem(stem) {
                        Some(date) => (date.clone(), Some(date)),
                        None => (page_title_from_file_stem(stem), None),
                    },
                    PageKind::Page => (page_title_from_file_stem(stem), None),
                };
                out.push(PageSummary {
                    id: title.to_lowercase(),
                    title,
                    kind,
                    path: format!("{dir}/{}", entry.file_name().to_string_lossy()),
                    journal_date,
                });
            }
        }
        out.sort_by(|a, b| (a.kind as u8, &a.id).cmp(&(b.kind as u8, &b.id)));
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture_graph() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/graph")
    }

    #[test]
    fn lists_fixture_pages_and_journals() {
        let graph = Graph::open(fixture_graph()).unwrap();
        let pages = graph.list_pages().unwrap();

        let titles: Vec<_> = pages.iter().map(|p| (p.kind, p.title.as_str())).collect();
        assert!(titles.contains(&(PageKind::Page, "Books/Fiction")));
        assert!(titles.contains(&(PageKind::Page, "Q&A")));
        assert!(titles.contains(&(PageKind::Journal, "2026-12-24")));

        let journal = pages
            .iter()
            .find(|p| p.path == "journals/2026_12_24.md")
            .unwrap();
        assert_eq!(journal.journal_date.as_deref(), Some("2026-12-24"));
    }

    #[test]
    fn rejects_missing_root() {
        assert!(matches!(
            Graph::open("/definitely/not/here"),
            Err(Error::NotADirectory(_))
        ));
    }
}
