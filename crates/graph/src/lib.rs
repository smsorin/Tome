//! LogSeq-style graph: discovering pages/journals on disk, parsing and indexing them.
//!
//! The format is documented in `documents/logseq-format.md`. This crate is pure
//! (no HTTP, no VCS) so it can be tested in isolation.

pub mod config;
pub mod index;
mod names;
pub mod parse;
pub mod passages;
pub mod prose;
pub mod rename;
pub mod task;
pub mod tidy;
pub mod todo;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use chrono::NaiveDate;
use serde::Serialize;
use ts_rs::TS;

pub use config::Config;
pub use index::{BacklinkBlock, BacklinkGroup, Index};
pub use names::{journal_date_from_file_stem, page_file_stem, page_title_from_file_stem};
pub use parse::Property;
pub use task::{TaskInfo, TaskKind, TaskList};
pub use todo::TodoList;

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
    /// The journal's day color (`color::` page property), see [`day_color`].
    pub color: Option<String>,
    /// When the file was last modified (Unix seconds), if known.
    #[ts(type = "number | null")]
    pub edited: Option<i64>,
    /// The latest date (`YYYY-MM-DD`) of a journal that mentions the page.
    pub mentioned: Option<String>,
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
    /// The journal's day color, see [`day_color`].
    pub color: Option<String>,
    pub aliases: Vec<String>,
    /// Set for task pages (`type:: task` or `type:: spark`).
    pub task: Option<TaskInfo>,
    /// How many other open tasks and sparks name this page in their blocker
    /// (0 for a done task: it no longer stands in the way).
    #[ts(type = "number")]
    pub blocks: usize,
    /// Raw file content, exactly as on disk.
    pub content: String,
    pub backlinks: Vec<BacklinkGroup>,
}

/// Done tasks are moved here; it's not indexed.
pub const DONE_DIR: &str = "done";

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
        for dir in ["pages", "journals"] {
            let dir_path = self.root.join(dir);
            if !dir_path.is_dir() {
                continue;
            }
            for entry in walkdir::WalkDir::new(&dir_path).min_depth(1).max_depth(1) {
                let entry = entry?;
                if !entry.file_type().is_file() {
                    continue;
                }
                let Some(name) = entry.file_name().to_str() else {
                    continue;
                };
                out.extend(self.summarize(&format!("{dir}/{name}")));
            }
        }
        out.sort_by(|a, b| (a.kind as u8, &a.id).cmp(&(b.kind as u8, &b.id)));
        Ok(out)
    }

    /// The index entry for an indexed path (`pages/*.md` or `journals/*.md`).
    /// Other paths (e.g. `done/`) aren't indexed: `None`.
    pub fn summarize(&self, rel_path: &str) -> Option<PageSummary> {
        let (dir, file_name) = rel_path.split_once('/')?;
        let kind = match dir {
            "pages" => PageKind::Page,
            "journals" => PageKind::Journal,
            _ => return None,
        };
        let stem = file_name.strip_suffix(".md")?;
        if stem.is_empty() || stem.contains('/') {
            return None;
        }
        let date = match kind {
            PageKind::Journal => journal_date_from_file_stem(stem)
                .and_then(|d| NaiveDate::parse_from_str(&d, "%Y-%m-%d").ok()),
            PageKind::Page => None,
        };
        let title = match date {
            Some(date) => self.config.journal_title(date),
            None => page_title_from_file_stem(stem),
        };
        Some(PageSummary {
            id: index::normalize(&title),
            title,
            kind,
            path: rel_path.to_owned(),
            journal_date: date.map(|d| d.format("%Y-%m-%d").to_string()),
            color: None,
            edited: self.modified(rel_path),
            mentioned: None,
        })
    }

    /// The title of the page in `rel_path`, also for done tasks. `None` if
    /// the file isn't a page.
    pub fn title_of(&self, rel_path: &str) -> Option<String> {
        let (dir, file_name) = rel_path.split_once('/')?;
        let dir = if dir == DONE_DIR { "pages" } else { dir };
        let summary = self.summarize(&format!("{dir}/{file_name}"))?;
        Some(summary.title)
    }

    /// The file's modification time in Unix seconds (`None` if unreadable).
    fn modified(&self, rel_path: &str) -> Option<i64> {
        let time = std::fs::metadata(self.root.join(rel_path))
            .ok()?
            .modified()
            .ok()?;
        let secs = time.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
        i64::try_from(secs).ok()
    }

    /// The file that holds page `name`: its current file (indexed or in
    /// `done/`), or where a new page of that name goes: `journals/` for
    /// journal titles, `pages/` otherwise.
    pub fn file_for(&self, index: &Index, name: &str) -> Result<String> {
        if let Some(page) = index.resolve(name) {
            return Ok(page.summary.path.clone());
        }
        if let Some((_, path)) = self.find_done(name)? {
            return Ok(path);
        }
        Ok(match self.config.parse_journal_title(name) {
            Some(date) => format!("journals/{}.md", date.format("%Y_%m_%d")),
            None => format!("pages/{}.md", names::page_file_stem(name)),
        })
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

    /// The page view for `name` as of `today`: content is read fresh from
    /// disk, backlinks come from `index`. Names not in the index are looked
    /// up in `done/` (by title or alias); unknown names give an empty, file-less page.
    pub fn view(&self, index: &Index, name: &str, today: NaiveDate) -> Result<PageView> {
        if let Some(page) = index.resolve(name) {
            let s = &page.summary;
            return Ok(PageView {
                title: s.title.clone(),
                kind: s.kind,
                path: Some(s.path.clone()),
                journal_date: s.journal_date.clone(),
                color: s.color.clone(),
                aliases: page.aliases.clone(),
                task: page.task.as_ref().map(|t| t.info(today, false)),
                blocks: index.blocks(name),
                content: self.read(&s.path)?,
                backlinks: index.backlinks(name),
            });
        }
        if let Some((title, path)) = self.find_done(name)? {
            let content = self.read(&path)?;
            let props = parse::parse_page(&content).page_properties;
            let aliases = parse::aliases(&props);
            return Ok(PageView {
                backlinks: self.done_backlinks(index, &title, &path, &aliases)?,
                title,
                kind: PageKind::Page,
                path: Some(path),
                journal_date: None,
                color: None,
                aliases,
                task: task::Task::from_properties(&props).map(|t| t.info(today, true)),
                blocks: 0,
                content,
            });
        }
        let date = self.config.parse_journal_title(name);
        Ok(PageView {
            title: date.map_or_else(|| name.trim().to_owned(), |d| self.config.journal_title(d)),
            kind: if date.is_some() {
                PageKind::Journal
            } else {
                PageKind::Page
            },
            path: None,
            journal_date: date.map(|d| d.format("%Y-%m-%d").to_string()),
            color: None,
            aliases: Vec::new(),
            task: None,
            blocks: index.blocks(name),
            content: String::new(),
            backlinks: index.backlinks(name),
        })
    }

    /// Normalized names whose links open a task, and its kind: titles and
    /// aliases of open tasks and of tasks in `done/`.
    pub fn task_names(&self, index: &Index) -> BTreeMap<String, TaskKind> {
        let done: Vec<_> = self
            .done_files()
            .unwrap_or_default()
            .into_iter()
            .filter_map(|(title, path)| Some((title, self.properties(&path)?)))
            .collect();
        let kind = |props: &[Property]| task::Task::from_properties(props).map(|t| t.kind);
        // Which page a name opens: as in `find_done`, titles before aliases.
        let mut opens = BTreeMap::new();
        for (title, props) in &done {
            opens.entry(index::normalize(title)).or_insert(kind(props));
        }
        for (_, props) in &done {
            for alias in parse::aliases(props) {
                opens.entry(index::normalize(&alias)).or_insert(kind(props));
            }
        }
        // An indexed page of the same name is what the link opens.
        opens
            .into_iter()
            .filter(|(name, _)| index.resolve(name).is_none())
            .filter_map(|(name, kind)| Some((name, kind?)))
            .chain(index.task_names().map(|(n, kind)| (n.to_owned(), kind)))
            .collect()
    }

    /// Names that are referenced but have no page yet, as first written,
    /// sorted. Tasks in `done/` have one.
    pub fn unwritten(&self, index: &Index) -> Vec<String> {
        let mut names = index.unwritten(&self.config);
        for (title, path) in self.done_files().unwrap_or_default() {
            names.remove(&index::normalize(&title));
            for alias in parse::aliases(&self.properties(&path).unwrap_or_default()) {
                names.remove(&index::normalize(&alias));
            }
        }
        names.into_values().collect()
    }

    /// The page properties of a file; `None` if it can't be read.
    fn properties(&self, rel_path: &str) -> Option<Vec<Property>> {
        Some(parse::parse_page(&self.read(rel_path).ok()?).page_properties)
    }

    /// The pages in `done/`: (title, path), sorted by file name.
    pub fn done_files(&self) -> Result<Vec<(String, String)>> {
        let dir = self.root.join(DONE_DIR);
        if !dir.is_dir() {
            return Ok(Vec::new());
        }
        let mut out = Vec::new();
        for entry in walkdir::WalkDir::new(&dir)
            .min_depth(1)
            .max_depth(1)
            .sort_by_file_name()
        {
            let entry = entry?;
            let file_name = entry.file_name().to_string_lossy();
            if let Some(stem) = file_name.strip_suffix(".md")
                && entry.file_type().is_file()
            {
                out.push((
                    page_title_from_file_stem(stem),
                    format!("{DONE_DIR}/{file_name}"),
                ));
            }
        }
        Ok(out)
    }

    /// Finds a page in `done/` (case-insensitive): (title, path). By title,
    /// else by alias, which reads the files, as they aren't indexed.
    pub fn find_done(&self, name: &str) -> Result<Option<(String, String)>> {
        let wanted = index::normalize(name);
        let files = self.done_files()?;
        let by_title = files
            .iter()
            .find(|(title, _)| index::normalize(title) == wanted);
        let found = by_title.or_else(|| {
            files.iter().find(|(_, path)| {
                self.properties(path).is_some_and(|props| {
                    parse::aliases(&props)
                        .iter()
                        .any(|a| index::normalize(a) == wanted)
                })
            })
        });
        Ok(found.cloned())
    }

    /// Linked references to a page in `done/`, by its title and by those of
    /// its aliases that open it (and not some other page).
    fn done_backlinks(
        &self,
        index: &Index,
        title: &str,
        path: &str,
        aliases: &[String],
    ) -> Result<Vec<BacklinkGroup>> {
        let mut ids = vec![index::normalize(title)];
        for alias in aliases {
            if index.resolve(alias).is_none()
                && self.find_done(alias)?.is_some_and(|(_, p)| p == path)
            {
                ids.push(index::normalize(alias));
            }
        }
        Ok(index.backlinks_to_any(&ids))
    }
}

/// The task banner for the file at `path` holding `content`, as of `today`
/// (`None` if the page isn't a task). Files in `done/` are done tasks.
pub fn task_info(path: &str, content: &str, today: NaiveDate) -> Option<TaskInfo> {
    let props = parse::parse_page(content).page_properties;
    let done = path
        .strip_prefix(DONE_DIR)
        .is_some_and(|rest| rest.starts_with('/'));
    task::Task::from_properties(&props).map(|t| t.info(today, done))
}

/// A journal's day color: its `color::` page property, when that is a CSS
/// hex color (`#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`) or a color name
/// (letters only, e.g. `teal`). Lowercased. Other values are ignored.
pub fn day_color(props: &[Property]) -> Option<String> {
    let value = props
        .iter()
        .find(|p| p.0.eq_ignore_ascii_case("color"))?
        .1
        .trim()
        .to_ascii_lowercase();
    let valid = match value.strip_prefix('#') {
        Some(hex) => {
            [3, 4, 6, 8].contains(&hex.len()) && hex.chars().all(|c| c.is_ascii_hexdigit())
        }
        None => (1..=30).contains(&value.len()) && value.chars().all(|c| c.is_ascii_lowercase()),
    };
    valid.then_some(value)
}

/// The day color of the file at `path` holding `content`: only journals
/// (`journals/`) have one.
pub fn journal_color(path: &str, content: &str) -> Option<String> {
    path.strip_prefix("journals/")?;
    day_color(&parse::parse_page(content).page_properties)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, 24).unwrap()
    }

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
    fn summaries_carry_the_file_modification_time() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("pages")).unwrap();
        let file = std::fs::File::create(dir.path().join("pages/A.md")).unwrap();
        let time = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_798_200_000);
        file.set_modified(time).unwrap();
        let graph = Graph::open(dir.path()).unwrap();
        assert_eq!(
            graph.summarize("pages/A.md").unwrap().edited,
            Some(1_798_200_000)
        );
        // No file (yet): no time.
        assert_eq!(graph.summarize("pages/B.md").unwrap().edited, None);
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

        let alpha = graph.view(&index, "alpha", today()).unwrap();
        assert_eq!(alpha.title, "Project Alpha");
        assert_eq!(alpha.aliases, ["Alpha"]);
        assert!(alpha.content.starts_with("alias:: Alpha"));
        assert!(!alpha.backlinks.is_empty());

        let missing = graph.view(&index, " Deep Work ", today()).unwrap();
        assert_eq!(missing.title, "Deep Work");
        assert_eq!(missing.path, None);
        assert_eq!(missing.content, "");
        assert_eq!(missing.backlinks[0].title, "2026/12/24");
    }

    #[test]
    fn missing_journal_titles_are_journals() {
        let graph = Graph::open(fixture_graph()).unwrap();
        let index = graph.build_index().unwrap();
        let view = graph.view(&index, "2026/12/23", today()).unwrap();
        assert_eq!(view.kind, PageKind::Journal);
        assert_eq!(view.journal_date.as_deref(), Some("2026-12-23"));
        assert_eq!(view.path, None);
    }

    #[test]
    fn file_for_existing_done_and_new_pages() {
        let graph = Graph::open(fixture_graph()).unwrap();
        let index = graph.build_index().unwrap();
        let file = |name: &str| graph.file_for(&index, name).unwrap();
        assert_eq!(file("alpha"), "pages/Project Alpha.md");
        assert_eq!(file("2026/12/24"), "journals/2026_12_24.md");
        assert_eq!(file("Buy gifts"), "done/Buy gifts.md");
        assert_eq!(file("2026/12/25"), "journals/2026_12_25.md");
        assert_eq!(file("New/Sub page?"), "pages/New___Sub page%3F.md");
    }

    #[test]
    fn summarizes_only_indexed_paths() {
        let graph = Graph::open(fixture_graph()).unwrap();
        let s = graph.summarize("pages/Books___Fiction.md").unwrap();
        assert_eq!(
            (s.title.as_str(), s.kind),
            ("Books/Fiction", PageKind::Page)
        );
        let j = graph.summarize("journals/2026_12_25.md").unwrap();
        assert_eq!(j.title, "2026/12/25");
        assert_eq!(j.journal_date.as_deref(), Some("2026-12-25"));
        for other in [
            "done/Buy gifts.md",
            "pages/x.txt",
            "pages/.md",
            "pages",
            "pages/a/b.md",
            "assets/a.md",
        ] {
            assert_eq!(graph.summarize(other), None, "{other}");
        }
        let title = |path| graph.title_of(path);
        assert_eq!(title("done/Buy gifts.md").as_deref(), Some("Buy gifts"));
        let journal = title("journals/2026_12_25.md");
        assert_eq!(journal.as_deref(), Some("2026/12/25"));
        assert_eq!(title("done/notes.txt"), None);
        assert_eq!(title("done"), None);
    }

    #[test]
    fn task_pages_and_done_tasks() {
        let graph = Graph::open(fixture_graph()).unwrap();
        let index = graph.build_index().unwrap();

        let open = graph.view(&index, "Plan trip", today()).unwrap();
        let task = open.task.unwrap();
        assert_eq!(task.state, task::TaskState::Waiting);
        assert_eq!(task.days_left, Some(17));

        // Done tasks aren't indexed but still open from links.
        assert!(index.resolve("Buy gifts").is_none());
        let done = graph.view(&index, "buy GIFTS", today()).unwrap();
        assert_eq!(done.title, "Buy gifts");
        assert_eq!(done.path.as_deref(), Some("done/Buy gifts.md"));
        assert_eq!(done.aliases, ["Presents"]);
        assert_eq!(done.task.unwrap().state, task::TaskState::Done);
        assert_eq!(done.backlinks[0].title, "2026/12/20");

        // Plain pages are not tasks; done/ only holds .md files we look at.
        assert!(graph.view(&index, "Q&A", today()).unwrap().task.is_none());
        assert!(graph.view(&index, "notes", today()).unwrap().path.is_none());

        let tasks = index.tasks(today());
        assert!(tasks.attention.iter().all(|t| t.title != "Buy gifts"));

        // From content, as after a save.
        let content = "type:: task\nnext:: call\ndeadline:: 2026-12-01\n\n- notes\n";
        let info = task_info("pages/T.md", content, today()).unwrap();
        assert_eq!(info.state, task::TaskState::Attention);
        assert_eq!(info.next.as_deref(), Some("call"));
        let done = task_info("done/T.md", content, today()).unwrap();
        assert_eq!(done.state, task::TaskState::Done);
        assert_eq!(
            task_info("doneish/T.md", content, today()).unwrap().state,
            task::TaskState::Attention
        );
        assert!(task_info("pages/T.md", "- not a task\n", today()).is_none());
    }

    #[test]
    fn unwritten_names_leave_out_done_tasks() {
        let graph = Graph::open(fixture_graph()).unwrap();
        let index = graph.build_index().unwrap();
        // Not "Buy gifts", which is in done/, nor names only used there, nor a day's color.
        assert_eq!(
            graph.unwritten(&index),
            ["Bob", "City Hall", "Deep Work", "project", "reading"]
        );

        let dir = tempfile::tempdir().unwrap();
        for (path, content) in [
            ("pages/A.md", "- [[Old]], [[Ancient]] and [[New]]\n"),
            ("done/Old.md", "alias:: Ancient\ntype:: task\n"),
        ] {
            let path = dir.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, content).unwrap();
        }
        let graph = Graph::open(dir.path()).unwrap();
        assert_eq!(graph.unwritten(&graph.build_index().unwrap()), ["New"]);
    }

    #[test]
    fn task_names_cover_aliases_and_done_tasks() {
        let dir = tempfile::tempdir().unwrap();
        let write = |path: &str, content: &str| {
            let path = dir.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, content).unwrap();
        };
        let graph = Graph::open(dir.path()).unwrap();
        // No done/ (or anything else) yet.
        assert!(graph.task_names(&graph.build_index().unwrap()).is_empty());

        write("pages/Fix Bike.md", "alias:: Bicycle\ntype:: task\n");
        write("pages/Plain.md", "- not a task\n");
        write("pages/Reused.md", "- a page again\n");
        write(
            "done/Old___Task.md",
            "alias:: Ancient, Plain, Just a page\ntype:: task\n",
        );
        write("done/Reused.md", "type:: task\n");
        write("pages/Moon.md", "alias:: Luna\ntype:: spark\n");
        write("done/Tried.md", "type:: spark\n");
        write("done/Just a page.md", "- x\n");
        write("done/notes.txt", "type:: task\n");
        write("done/Dir.md/x", "type:: task\n");
        let index = graph.build_index().unwrap();
        assert_eq!(
            graph.task_names(&index),
            BTreeMap::from(
                [
                    ("ancient", TaskKind::Task),
                    ("bicycle", TaskKind::Task),
                    ("fix bike", TaskKind::Task),
                    ("luna", TaskKind::Spark),
                    ("moon", TaskKind::Spark),
                    ("old/task", TaskKind::Task),
                    ("tried", TaskKind::Spark),
                ]
                .map(|(name, kind)| (name.to_owned(), kind))
            )
        );
    }

    #[test]
    fn done_tasks_open_by_alias_with_all_their_backlinks() {
        let dir = tempfile::tempdir().unwrap();
        for d in ["pages", "done"] {
            std::fs::create_dir(dir.path().join(d)).unwrap();
        }
        let write = |path: &str, content: &str| {
            std::fs::write(dir.path().join(path), content).unwrap();
        };
        write(
            "done/Buy gifts.md",
            "alias:: Presents, Taken, Other\ntype:: task\n",
        );
        write("done/Other.md", "- a done page of that name\n");
        write("pages/Taken.md", "- an indexed page of that name\n");
        write(
            "pages/Notes.md",
            "- [[Presents]] and [[buy gifts]]\n- [[Taken]]\n- [[Other]]\n- [[Buy gifts]]\n",
        );
        let graph = Graph::open(dir.path()).unwrap();
        let index = graph.build_index().unwrap();
        let path = |name: &str| graph.view(&index, name, today()).unwrap().path.unwrap();
        assert_eq!(path("presents"), "done/Buy gifts.md");
        assert_eq!(path("Taken"), "pages/Taken.md");
        assert_eq!(path("Other"), "done/Other.md");
        // Saving through the alias goes to the same file.
        assert_eq!(
            graph.file_for(&index, "Presents").unwrap(),
            "done/Buy gifts.md"
        );

        for name in ["Presents", "Buy gifts"] {
            let view = graph.view(&index, name, today()).unwrap();
            assert_eq!(view.title, "Buy gifts");
            // Once per block, and not the links that open other pages.
            let lines: Vec<_> = view.backlinks[0].blocks.iter().map(|b| b.line).collect();
            assert_eq!((view.backlinks.len(), lines), (1, vec![1, 4]));
        }
    }

    #[test]
    fn journals_have_a_day_color() {
        let prop = |v: &str| vec![Property("Color".into(), v.into())];
        for ok in [
            "#abc",
            "#ABCD",
            " #a1b2c3 ",
            "#a1b2c3d4",
            "teal",
            "RebeccaPurple",
        ] {
            assert!(day_color(&prop(ok)).is_some(), "{ok}");
        }
        assert_eq!(day_color(&prop(" #A1B2C3 ")).as_deref(), Some("#a1b2c3"));
        for bad in [
            "",
            "#",
            "#ab",
            "#abcde",
            "#ggg",
            "red;x",
            "url(x)",
            "light blue",
            "rgb(1,2,3)",
            "abcdefghijklmnopqrstuvwxyzabcde",
        ] {
            assert_eq!(day_color(&prop(bad)), None, "{bad}");
        }
        assert_eq!(day_color(&[Property("colour".into(), "red".into())]), None);

        let graph = Graph::open(fixture_graph()).unwrap();
        let index = graph.build_index().unwrap();
        let day = index.resolve("2026/12/11").unwrap();
        assert_eq!(day.summary.color.as_deref(), Some("#d97706"));
        let view = graph.view(&index, "2026/12/11", today()).unwrap();
        assert_eq!(view.color.as_deref(), Some("#d97706"));
        assert_eq!(
            graph.view(&index, "2026/12/24", today()).unwrap().color,
            None
        );

        // Only journals: a page with color:: has none.
        let page = Index::build([(
            graph.summarize("pages/P.md").unwrap(),
            "color:: red\n".to_owned(),
        )]);
        assert_eq!(page.resolve("P").unwrap().summary.color, None);
        assert_eq!(journal_color("pages/P.md", "color:: red\n"), None);
        assert_eq!(
            journal_color("journals/2026_12_01.md", "color:: Red\n\n- x\n").as_deref(),
            Some("red")
        );
    }

    #[test]
    fn done_dir_errors_and_non_task_done_pages() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("done")).unwrap();
        std::fs::create_dir(dir.path().join("done/Sub.md")).unwrap();
        std::fs::write(dir.path().join("done/Old Page.md"), "- just a page").unwrap();
        let graph = Graph::open(dir.path()).unwrap();
        let index = graph.build_index().unwrap();
        let view = graph.view(&index, "old page", today()).unwrap();
        assert_eq!(view.path.as_deref(), Some("done/Old Page.md"));
        assert!(view.task.is_none());
        assert!(graph.view(&index, "Sub", today()).unwrap().path.is_none());

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let done = dir.path().join("done");
            std::fs::set_permissions(&done, std::fs::Permissions::from_mode(0o000)).unwrap();
            let result = graph.view(&index, "anything", today());
            std::fs::set_permissions(&done, std::fs::Permissions::from_mode(0o755)).unwrap();
            assert!(matches!(result, Err(Error::Walk(_))));
        }
    }

    #[test]
    fn view_reports_unreadable_file() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("pages")).unwrap();
        std::fs::write(dir.path().join("pages/Gone.md"), "- x").unwrap();
        let graph = Graph::open(dir.path()).unwrap();
        let index = graph.build_index().unwrap();
        std::fs::remove_file(dir.path().join("pages/Gone.md")).unwrap();
        let err = graph.view(&index, "Gone", today()).unwrap_err();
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
