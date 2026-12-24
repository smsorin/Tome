//! LogSeq-style graph: discovering pages/journals on disk, parsing and indexing them.
//!
//! The format is documented in `documents/logseq-format.md`. This crate is pure
//! (no HTTP, no VCS) so it can be tested in isolation.

pub mod config;
pub mod index;
mod names;
pub mod parse;

use std::path::{Path, PathBuf};

use chrono::NaiveDate;
use serde::Serialize;
use ts_rs::TS;

pub use config::Config;
pub use index::{BacklinkBlock, BacklinkGroup, Index};
pub use names::{journal_date_from_file_stem, page_title_from_file_stem};
pub use parse::Property;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("graph root {0} is not a directory")]
    NotADirectory(PathBuf),
    #[error("failed to scan graph: {0}")]
    Walk(#[from] walkdir::Error),
    #[error("failed to read {path}: {source}")]
    Read {
        path: String,
        source: std::io::Error,
    },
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
    /// Display title, original casing. Journals use the graph's title format.
    pub title: String,
    pub kind: PageKind,
    /// Path relative to the graph root, with `/` separators.
    pub path: String,
    /// ISO date (`YYYY-MM-DD`) for journals.
    pub journal_date: Option<String>,
}

/// A page with its raw content and linked references.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct PageView {
    pub title: String,
    pub kind: PageKind,
    /// `None` if the page has no file yet (it's only referenced).
    pub path: Option<String>,
    pub journal_date: Option<String>,
    pub aliases: Vec<String>,
    /// Raw file content, exactly as on disk.
    pub content: String,
    pub backlinks: Vec<BacklinkGroup>,
}

/// An opened graph directory.
#[derive(Debug)]
pub struct Graph {
    root: PathBuf,
    config: Config,
}

impl Graph {
    pub fn open(root: impl Into<PathBuf>) -> Result<Self> {
        let root = root.into();
        if !root.is_dir() {
            return Err(Error::NotADirectory(root));
        }
        let config = std::fs::read_to_string(root.join("logseq/config.edn"))
            .map(|text| Config::from_edn(&text))
            .unwrap_or_default();
        Ok(Self { root, config })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    /// Lists all pages and journals, sorted by kind then id.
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
                let date = match kind {
                    PageKind::Journal => journal_date_from_file_stem(stem)
                        .and_then(|d| NaiveDate::parse_from_str(&d, "%Y-%m-%d").ok()),
                    PageKind::Page => None,
                };
                let title = match date {
                    Some(date) => self.config.journal_title(date),
                    None => page_title_from_file_stem(stem),
                };
                out.push(PageSummary {
                    id: index::normalize(&title),
                    title,
                    kind,
                    path: format!("{dir}/{}", entry.file_name().to_string_lossy()),
                    journal_date: date.map(|d| d.format("%Y-%m-%d").to_string()),
                });
            }
        }
        out.sort_by(|a, b| (a.kind as u8, &a.id).cmp(&(b.kind as u8, &b.id)));
        Ok(out)
    }

    /// Reads a file given its path relative to the graph root.
    pub fn read(&self, rel_path: &str) -> Result<String> {
        std::fs::read_to_string(self.root.join(rel_path)).map_err(|source| Error::Read {
            path: rel_path.to_owned(),
            source,
        })
    }

    /// Scans and parses every page into a fresh index.
    pub fn build_index(&self) -> Result<Index> {
        let pages = self
            .list_pages()?
            .into_iter()
            .map(|summary| Ok((summary.clone(), self.read(&summary.path)?)))
            .collect::<Result<Vec<_>>>()?;
        Ok(Index::build(pages))
    }

    /// The page view for `name`: content is read fresh from disk, backlinks
    /// come from `index`. Unknown names give an empty, file-less page.
    pub fn view(&self, index: &Index, name: &str) -> Result<PageView> {
        let backlinks = index.backlinks(name);
        let Some(page) = index.resolve(name) else {
            return Ok(PageView {
                title: name.trim().to_owned(),
                kind: PageKind::Page,
                path: None,
                journal_date: None,
                aliases: Vec::new(),
                content: String::new(),
                backlinks,
            });
        };
        let s = &page.summary;
        Ok(PageView {
            title: s.title.clone(),
            kind: s.kind,
            path: Some(s.path.clone()),
            journal_date: s.journal_date.clone(),
            aliases: page.aliases.clone(),
            content: self.read(&s.path)?,
            backlinks,
        })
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
        // The fixture config sets :journal/page-title-format "yyyy/MM/dd".
        assert!(titles.contains(&(PageKind::Journal, "2026/12/24")));

        let journal = pages
            .iter()
            .find(|p| p.path == "journals/2026_12_24.md")
            .unwrap();
        assert_eq!(journal.journal_date.as_deref(), Some("2026-12-24"));
        assert_eq!(journal.id, "2026/12/24");
    }

    #[test]
    fn default_config_without_config_edn() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("journals")).unwrap();
        std::fs::write(dir.path().join("journals/2026_01_02.md"), "- x").unwrap();
        let graph = Graph::open(dir.path()).unwrap();
        assert_eq!(graph.config(), &Config::default());
        assert_eq!(graph.list_pages().unwrap()[0].title, "Jan 2nd, 2026");
    }

    #[test]
    fn invalid_journal_date_falls_back_to_file_name() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("journals")).unwrap();
        std::fs::write(dir.path().join("journals/2026_02_30.md"), "- x").unwrap();
        let page = &Graph::open(dir.path()).unwrap().list_pages().unwrap()[0];
        assert_eq!(page.title, "2026_02_30");
        assert_eq!(page.journal_date, None);
    }

    #[test]
    fn views_existing_alias_and_missing_pages() {
        let graph = Graph::open(fixture_graph()).unwrap();
        let index = graph.build_index().unwrap();

        let alpha = graph.view(&index, "alpha").unwrap();
        assert_eq!(alpha.title, "Project Alpha");
        assert_eq!(alpha.aliases, ["Alpha"]);
        assert!(alpha.content.starts_with("alias:: Alpha"));
        assert!(!alpha.backlinks.is_empty());

        let missing = graph.view(&index, " Deep Work ").unwrap();
        assert_eq!(missing.title, "Deep Work");
        assert_eq!(missing.path, None);
        assert_eq!(missing.content, "");
        assert_eq!(missing.backlinks[0].title, "2026/12/24");
    }

    #[test]
    fn view_reports_unreadable_file() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("pages")).unwrap();
        std::fs::write(dir.path().join("pages/Gone.md"), "- x").unwrap();
        let graph = Graph::open(dir.path()).unwrap();
        let index = graph.build_index().unwrap();
        std::fs::remove_file(dir.path().join("pages/Gone.md")).unwrap();
        let err = graph.view(&index, "Gone").unwrap_err();
        assert!(err.to_string().starts_with("failed to read pages/Gone.md"));
    }

    #[test]
    fn build_index_reports_unreadable_file() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("pages")).unwrap();
        std::fs::write(dir.path().join("pages/Bad.md"), [0xff, 0xfe]).unwrap();
        let err = Graph::open(dir.path()).unwrap().build_index().unwrap_err();
        assert!(matches!(err, Error::Read { .. }));
    }

    #[test]
    fn skips_non_markdown_and_tolerates_odd_layouts() {
        let dir = tempfile::tempdir().unwrap();
        // No pages/ dir at all; journals/ with a mix of entries.
        let journals = dir.path().join("journals");
        std::fs::create_dir_all(journals.join("nested")).unwrap();
        std::fs::write(journals.join("notes.txt"), "x").unwrap();
        std::fs::write(journals.join("README"), "x").unwrap();
        std::fs::write(journals.join("nested/2026_01_01.md"), "x").unwrap();
        std::fs::write(journals.join("Some Journal.md"), "- x").unwrap();

        let pages = Graph::open(dir.path()).unwrap().list_pages().unwrap();
        assert_eq!(pages.len(), 1);
        let page = &pages[0];
        assert_eq!(page.kind, PageKind::Journal);
        assert_eq!(page.title, "Some Journal");
        assert_eq!(page.id, "some journal");
        assert_eq!(page.journal_date, None);
    }

    #[cfg(unix)]
    #[test]
    fn skips_non_utf8_file_names() {
        use std::os::unix::ffi::OsStrExt;
        let dir = tempfile::tempdir().unwrap();
        let pages = dir.path().join("pages");
        std::fs::create_dir(&pages).unwrap();
        std::fs::write(pages.join(std::ffi::OsStr::from_bytes(b"bad\xff.md")), "x").unwrap();
        std::fs::write(pages.join("good.md"), "x").unwrap();
        let titles: Vec<_> = Graph::open(dir.path())
            .unwrap()
            .list_pages()
            .unwrap()
            .into_iter()
            .map(|p| p.title)
            .collect();
        assert_eq!(titles, ["good"]);
    }

    #[cfg(unix)]
    #[test]
    fn unreadable_directory_is_an_error() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let pages = dir.path().join("pages");
        std::fs::create_dir(&pages).unwrap();
        std::fs::set_permissions(&pages, std::fs::Permissions::from_mode(0o000)).unwrap();
        let result = Graph::open(dir.path()).unwrap().list_pages();
        std::fs::set_permissions(&pages, std::fs::Permissions::from_mode(0o755)).unwrap();
        let err = result.unwrap_err();
        assert!(matches!(err, Error::Walk(_)));
        assert!(err.to_string().starts_with("failed to scan graph"));
    }

    #[test]
    fn root_accessor() {
        let graph = Graph::open(fixture_graph()).unwrap();
        assert_eq!(graph.root(), fixture_graph());
    }

    #[test]
    fn rejects_missing_root() {
        assert!(matches!(
            Graph::open("/definitely/not/here"),
            Err(Error::NotADirectory(_))
        ));
    }
}
