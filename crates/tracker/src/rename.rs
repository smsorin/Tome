//! Renames pages, and changes the references to them (R8, D-059).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::Context;
use graph::index::normalize;
use graph::rename::{rename_refs, title_problem};
use serde::{Deserialize, Serialize};

use crate::{AppState, MoveError, PageData, write};

/// Where a page went.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RenamedPage {
    /// Its title now.
    pub to: String,
    /// The file it had before.
    pub path: String,
}

/// The pages renamed so far, by their old name, for edits made on devices that
/// didn't know yet. In `.jj/tracker/`, like all that isn't part of the notes.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Renamed(BTreeMap<String, RenamedPage>);

impl Renamed {
    const FILE: &str = "renamed.json";

    fn path(root: &Path) -> PathBuf {
        root.join(".jj/tracker").join(Self::FILE)
    }

    pub fn load(root: &Path) -> anyhow::Result<Self> {
        let path = Self::path(root);
        let reading = || format!("reading {}", path.display());
        match std::fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes).with_context(reading),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e).with_context(reading),
        }
    }

    fn save(&self, root: &Path) -> anyhow::Result<()> {
        let json = serde_json::to_string_pretty(self)?;
        write::atomic_write(root, &format!(".jj/tracker/{}", Self::FILE), &json)
            .with_context(|| format!("writing {}", Self::FILE))
    }

    pub fn get(&self, name: &str) -> Option<&RenamedPage> {
        self.0.get(&normalize(name))
    }

    fn add(&mut self, from: &str, to: &str, path: &str) {
        for earlier in self.0.values_mut() {
            if normalize(&earlier.to) == normalize(from) {
                earlier.to = to.to_owned();
            }
        }
        self.0.remove(&normalize(to));
        let (to, path) = (to.to_owned(), path.to_owned());
        if normalize(from) != normalize(&to) {
            self.0.insert(normalize(from), RenamedPage { to, path });
        }
    }
}

/// A page's file that gets another name.
struct Move {
    from: String,
    to: String,
    old_title: String,
    title: String,
}

/// The new name of `name` when `old` is renamed to `new`: also for the pages
/// below it (`old/...`).
fn renamed(name: &str, old: &str, new: &str) -> Option<String> {
    if normalize(name) == normalize(old) {
        return Some(new.to_owned());
    }
    let levels = old.split('/').count();
    let (at, _) = name.match_indices('/').nth(levels - 1)?;
    (normalize(&name[..at]) == normalize(old)).then(|| format!("{new}{}", &name[at..]))
}

impl AppState {
    /// Where an edit of the page `name`, based on `base`, belongs if the page
    /// was renamed since then. A page made anew under the old name isn't it.
    pub(crate) fn renamed_since(
        &self,
        name: &str,
        base: &str,
    ) -> Result<Option<RenamedPage>, crate::SaveError> {
        if self.index().resolve(name).is_some() {
            return Ok(None);
        }
        let Some(page) = Renamed::load(self.repo.root())?.0.remove(&normalize(name)) else {
            return Ok(None);
        };
        let done = self.graph.find_done(name).map_err(anyhow::Error::from)?;
        if done.is_some() {
            return Ok(None);
        }
        match self.repo.file_at(base, &page.path) {
            Ok(text) => Ok(text.map(|_| page)),
            Err(vcs::Error::UnknownVersion(v)) => Err(crate::SaveError::UnknownVersion(v)),
            Err(e) => Err(anyhow::Error::from(e).into()),
        }
    }

    /// Gives the page `name` the title `new`, and the pages below it one below
    /// that, and changes all references to them, also in done tasks. In a
    /// commit of its own, so that it can be undone.
    pub fn rename(&self, name: &str, new: &str) -> Result<PageData, MoveError> {
        let _guard = self.writes.lock().expect("write lock poisoned");
        let refuse = |why: String| Err(MoveError::Refused(why));
        let new = new.trim();
        let page = self
            .graph
            .view(&self.index(), name, self.today())
            .map_err(anyhow::Error::from)?;
        let old = page.title;
        if old == new {
            return Ok(self.page_data(new)?);
        }
        if page.kind == graph::PageKind::Journal {
            return refuse(format!("{old} is a journal, named after its day"));
        }
        if let Some(problem) = title_problem(new) {
            return refuse(problem.into());
        }

        // Everything is worked out before anything is written.
        // TODO(file watcher): the index may not know about changes from outside.
        let index = self.graph.build_index().map_err(anyhow::Error::from)?;
        let done = self.graph.done_files().map_err(anyhow::Error::from)?;
        let open = index.pages().map(|p| (&p.summary.title, &p.summary.path));
        let files: Vec<(&String, &String)> = open.chain(done.iter().map(|(t, p)| (t, p))).collect();
        let mut moves = Vec::new();
        for (title, from) in &files {
            if from.starts_with("journals/") {
                continue;
            }
            let Some(title_now) = renamed(title, &old, new) else {
                continue;
            };
            let dir = from.split('/').next().expect("split gives a part");
            moves.push(Move {
                from: from.to_string(),
                to: format!("{dir}/{}.md", graph::page_file_stem(&title_now)),
                old_title: title.to_string(),
                title: title_now,
            });
        }
        let titles = moves.iter().map(|m| m.title.as_str());
        for title in titles.chain([new]) {
            if self.graph.config().parse_journal_title(title).is_some() {
                return refuse(format!("{title} is the name of a journal"));
            }
            if let Some(problem) = title_problem(title) {
                return refuse(format!("{title}: {problem}"));
            }
            // A name that this page has already, as an alias or in other
            // letters, is free.
            let open = index.resolve(title).map(|p| &p.summary);
            let done = self.graph.find_done(title).map_err(anyhow::Error::from)?;
            let taken = open.map(|s| (s.title.clone(), s.path.clone())).or(done);
            if let Some((other, path)) = taken
                && !(moves.iter()).any(|m| m.from == path && m.title == title)
            {
                return refuse(if normalize(&other) == normalize(title) {
                    format!("there is already a page called {other}")
                } else {
                    format!("the page {other} already goes by the name {title}")
                });
            }
        }
        let new_name = |name: &str| {
            let renamed = renamed(name, &old, new)?;
            // Not references to journals, or to other pages by an alias.
            let other = index
                .resolve(name)
                .is_some_and(|p| p.summary.id != normalize(name));
            let journal = self.graph.config().parse_journal_title(name).is_some();
            (!other && !journal).then_some(renamed)
        };
        let mut texts = Vec::new();
        for (_, path) in &files {
            let text = self.graph.read(path).map_err(anyhow::Error::from)?;
            if let Some(text) = rename_refs(&text, new_name) {
                texts.push((path.as_str(), text));
            }
        }

        self.commit_all(None)
            .context("nothing was renamed, as the notes can't be committed first")?;
        if let Err(e) = self.write_renamed(&texts, &moves) {
            // Back to how it was: there's nothing but this since the commit.
            self.repo.restore().map_err(anyhow::Error::from)?;
            return Err(e.context("nothing was renamed").into());
        }
        let changed = moves.iter().map(|m| m.to.as_str());
        let changed: Vec<_> = changed.chain(texts.iter().map(|(path, _)| *path)).collect();
        let index = self.graph.build_index().map_err(anyhow::Error::from)?;
        self.update_index(|current| *current = index);
        tracing::info!(old, new, files = changed.len(), "renamed");
        if self
            .commit_all(Some(&format!("tracker: rename {old} to {new}")))
            .is_err()
        {
            self.commits.edited(changed); // tried again later
        }
        Ok(self.page_data(new)?)
    }

    fn write_renamed(&self, texts: &[(&str, String)], moves: &[Move]) -> anyhow::Result<()> {
        let root = self.graph.root();
        for (path, text) in texts {
            write::atomic_write(root, path, text).with_context(|| format!("writing {path}"))?;
        }
        for Move { from, to, .. } in moves {
            // Where case doesn't matter, the new name can be the file itself.
            if from.to_lowercase() != to.to_lowercase() && root.join(to).exists() {
                anyhow::bail!("{to} already exists");
            }
            self.move_file(from, to)?;
        }
        let mut renamed = Renamed::load(self.repo.root())?;
        for m in moves {
            renamed.add(&m.old_title, &m.title, &m.from);
        }
        renamed.save(self.repo.root())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_below_are_renamed_along() {
        let new = |name| renamed(name, "a/B", "C");
        assert_eq!(new("A/b").as_deref(), Some("C"));
        assert_eq!(new("a/b/Sub/x").as_deref(), Some("C/Sub/x"));
        for other in ["a", "a/bc", "a/bc/b", "x/a/b", "a/B2"] {
            assert_eq!(new(other), None, "{other}");
        }
    }

    #[test]
    fn follows_pages_renamed_again_and_back() {
        let mut renamed = Renamed::default();
        renamed.add("A", "B", "pages/A.md");
        renamed.add("B", "C", "pages/B.md");
        let to = |r: &Renamed, name| r.get(name).map(|r| (r.to.clone(), r.path.clone()));
        let page = |to: &str, path: &str| Some((to.to_owned(), path.to_owned()));
        assert_eq!(to(&renamed, " a"), page("C", "pages/A.md"));
        assert_eq!(to(&renamed, "B"), page("C", "pages/B.md"));
        renamed.add("C", "A", "pages/C.md");
        assert_eq!(to(&renamed, "A"), None);
        assert_eq!(to(&renamed, "B"), page("A", "pages/B.md"));
        // Only other letters: the same name.
        renamed.add("A", "a", "pages/A.md");
        assert_eq!(to(&renamed, "A"), None);
        assert_eq!(to(&renamed, "B"), page("a", "pages/B.md"));
    }
}
