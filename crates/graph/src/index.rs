//! In-memory index over all pages: name/alias resolution and backlinks.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::Serialize;
use ts_rs::TS;

use crate::parse::{ParsedPage, Property, aliases, parse_page, property_refs};
use crate::task::{Task, TaskKind, TaskList, TaskSummary};
use crate::{Config, PageKind, PageSummary};
use chrono::NaiveDate;

#[derive(Debug)]
pub struct IndexedPage {
    pub summary: PageSummary,
    pub aliases: Vec<String>,
    pub task: Option<Task>,
    pub parsed: ParsedPage,
}

impl IndexedPage {
    fn new(mut summary: PageSummary, content: &str) -> Self {
        let parsed = parse_page(content);
        summary.color = match summary.kind {
            PageKind::Journal => crate::day_color(&parsed.page_properties),
            PageKind::Page => None,
        };
        let aliases = aliases(&parsed.page_properties);
        Self {
            summary,
            aliases,
            task: Task::from_properties(&parsed.page_properties),
            parsed,
        }
    }
}

/// Where a reference occurs: a page and a block index (`None` = page properties).
type Occurrence = (usize, Option<usize>);

#[derive(Debug, Default)]
pub struct Index {
    pages: Vec<IndexedPage>,
    by_name: HashMap<String, usize>,
    backlinks: HashMap<String, Vec<Occurrence>>,
    /// By page id: how many other open tasks link to it in their blocker.
    blocks: HashMap<String, usize>,
}

/// Linked references to a page, grouped by the page they occur in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct BacklinkGroup {
    pub title: String,
    pub kind: PageKind,
    pub journal_date: Option<String>,
    pub blocks: Vec<BacklinkBlock>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct BacklinkBlock {
    /// 1-based line in the source file.
    #[ts(type = "number")]
    pub line: usize,
    /// First lines of the ancestor blocks, outermost first.
    pub breadcrumbs: Vec<String>,
    pub text: String,
    pub properties: Vec<Property>,
}

pub fn normalize(name: &str) -> String {
    name.trim().to_lowercase()
}

impl Index {
    /// Builds the index from page summaries and their file contents.
    pub fn build(pages: impl IntoIterator<Item = (PageSummary, String)>) -> Self {
        let mut index = Self::default();
        for (summary, content) in pages {
            index.pages.push(IndexedPage::new(summary, &content));
        }
        index.reindex();
        index
    }

    /// Adds or replaces (by path) one page after it was written. Pages stay
    /// sorted by kind, then id, like [`crate::Graph::list_pages`].
    pub fn upsert(&mut self, summary: PageSummary, content: &str) {
        let page = IndexedPage::new(summary, content);
        self.pages.retain(|p| p.summary.path != page.summary.path);
        let key = |s: &PageSummary| (s.kind as u8, s.id.clone());
        let at = self
            .pages
            .partition_point(|p| key(&p.summary) <= key(&page.summary));
        self.pages.insert(at, page);
        self.reindex();
    }

    /// The block on page `title` that has the passage `sentence` (see
    /// [`crate::passages`]). If it's the page's name, its first block.
    pub fn block_saying(&self, title: &str, sentence: &str) -> Option<BacklinkGroup> {
        let page = self.resolve(title)?;
        let blocks = &page.parsed.blocks;
        let block = blocks
            .iter()
            .position(|b| crate::passages::says(&b.text, sentence))
            .or_else(|| blocks.iter().position(|b| !b.text.is_empty()))?;
        Some(group_of(page, [Some(block)]))
    }

    /// Drops the page at `path` (moved to `done/`).
    pub fn remove(&mut self, path: &str) {
        self.pages.retain(|p| p.summary.path != path);
        self.reindex();
    }

    /// Recomputes name resolution and backlinks from the parsed pages.
    fn reindex(&mut self) {
        self.by_name.clear();
        // Real pages first, then journals (which win on a name clash, e.g.
        // `2026/12/24` vs. a namespaced page), then aliases where still free.
        for kind in [PageKind::Page, PageKind::Journal] {
            for (i, page) in self.pages.iter().enumerate() {
                if page.summary.kind == kind {
                    self.by_name.insert(page.summary.id.clone(), i);
                }
            }
        }
        for (i, page) in self.pages.iter().enumerate() {
            for alias in &page.aliases {
                self.by_name.entry(normalize(alias)).or_insert(i);
            }
        }

        let mut backlinks: HashMap<String, Vec<Occurrence>> = HashMap::new();
        for (i, page) in self.pages.iter().enumerate() {
            let parsed = &page.parsed;
            let occurrences = parsed.page_refs.iter().map(|r| (r, None)).chain(
                parsed
                    .blocks
                    .iter()
                    .enumerate()
                    .flat_map(|(b, block)| block.refs.iter().map(move |r| (r, Some(b)))),
            );
            for (target, block) in occurrences {
                let key = self.canonical_id(target);
                let list = backlinks.entry(key).or_default();
                if list.last() != Some(&(i, block)) {
                    list.push((i, block));
                }
            }
        }
        // The latest journal that mentions each page (for sorting by recency).
        for page in &mut self.pages {
            page.summary.mentioned = None;
        }
        for (id, occurrences) in &backlinks {
            let latest = occurrences
                .iter()
                .filter_map(|&(i, _)| self.pages[i].summary.journal_date.clone())
                .max();
            if let Some(&i) = self.by_name.get(id) {
                self.pages[i].summary.mentioned = latest;
            }
        }
        self.backlinks = backlinks;

        let mut blocks = HashMap::new();
        for page in &self.pages {
            let refs = page.task.iter().flat_map(Task::blocker_refs);
            // Once per task, also if it's linked twice or by several names.
            let ids: HashSet<String> = refs.map(|r| self.canonical_id(&r)).collect();
            for id in ids {
                if id != page.summary.id {
                    *blocks.entry(id).or_default() += 1;
                }
            }
        }
        self.blocks = blocks;
    }

    /// How many other open tasks and sparks name the page `name` in their blocker.
    pub fn blocks(&self, name: &str) -> usize {
        self.blocks
            .get(&self.canonical_id(name))
            .copied()
            .unwrap_or(0)
    }

    pub fn pages(&self) -> impl Iterator<Item = &IndexedPage> {
        self.pages.iter()
    }

    /// All indexed (i.e. not done) tasks, as of `today`.
    pub fn tasks(&self, today: NaiveDate) -> TaskList {
        TaskList::new(self.pages.iter().filter_map(|p| {
            Some(TaskSummary {
                title: p.summary.title.clone(),
                task: p.task.as_ref()?.info(today, false),
                blocks: self.blocks(&p.summary.id),
            })
        }))
    }

    /// Normalized names (titles and aliases) that lead to an indexed task,
    /// and its kind.
    pub fn task_names(&self) -> impl Iterator<Item = (&str, TaskKind)> {
        self.by_name
            .iter()
            .filter_map(|(name, &i)| Some((name.as_str(), self.pages[i].task.as_ref()?.kind)))
    }

    /// Names that are referenced but lead to no indexed page, by normalized
    /// name, as first written. Journal titles aren't included: every day has a
    /// journal. Nor are day colors (`color:: #D97706`), which only look like
    /// tags. Tasks in `done/` are, as they aren't indexed.
    pub fn unwritten(&self, config: &Config) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        for page in &self.pages {
            let blocks = page.parsed.blocks.iter().flat_map(|b| &b.refs);
            let properties = page.parsed.page_properties.iter();
            let properties = properties
                .filter(|p| !p.0.eq_ignore_ascii_case("color"))
                .flat_map(property_refs);
            for name in properties.chain(blocks.cloned()) {
                if self.resolve(&name).is_none() && config.parse_journal_title(&name).is_none() {
                    out.entry(normalize(&name)).or_insert(name);
                }
            }
        }
        out
    }

    /// Finds a page by name or alias (case-insensitive).
    pub fn resolve(&self, name: &str) -> Option<&IndexedPage> {
        self.by_name.get(&normalize(name)).map(|&i| &self.pages[i])
    }

    /// The id references to `name` are filed under: the resolved page's id,
    /// or the normalized name for pages that don't exist (yet).
    pub fn canonical_id(&self, name: &str) -> String {
        self.resolve(name)
            .map(|p| p.summary.id.clone())
            .unwrap_or_else(|| normalize(name))
    }

    /// Linked references to `name`, excluding the page's references to itself.
    /// Journals come first (newest first), then pages by name.
    pub fn backlinks(&self, name: &str) -> Vec<BacklinkGroup> {
        self.backlinks_to_any(&[self.canonical_id(name)])
    }

    /// Linked references to any of `ids` (see [`Self::canonical_id`]), for
    /// pages that aren't indexed but go by several names (done tasks).
    pub fn backlinks_to_any(&self, ids: &[String]) -> Vec<BacklinkGroup> {
        let mut occurrences: Vec<Occurrence> = ids
            .iter()
            .filter_map(|id| self.backlinks.get(id))
            .flatten()
            .copied()
            .collect();
        occurrences.sort_unstable();
        occurrences.dedup();
        let mut groups: Vec<(usize, BacklinkGroup)> = Vec::new();
        for (page_idx, block) in occurrences {
            let page = &self.pages[page_idx];
            if ids.contains(&page.summary.id) {
                continue;
            }
            let entry = match groups.iter_mut().find(|(i, _)| *i == page_idx) {
                Some((_, group)) => group,
                None => {
                    groups.push((page_idx, group_of(page, [])));
                    &mut groups.last_mut().expect("just pushed").1
                }
            };
            entry.blocks.push(backlink_block(&page.parsed, block));
        }
        let mut groups: Vec<BacklinkGroup> = groups.into_iter().map(|(_, g)| g).collect();
        groups.sort_by(|a, b| match (a.kind, b.kind) {
            (PageKind::Journal, PageKind::Journal) => b.journal_date.cmp(&a.journal_date),
            (PageKind::Journal, PageKind::Page) => std::cmp::Ordering::Less,
            (PageKind::Page, PageKind::Journal) => std::cmp::Ordering::Greater,
            (PageKind::Page, PageKind::Page) => normalize(&a.title).cmp(&normalize(&b.title)),
        });
        groups
    }
}

/// Some of a page's blocks (`None`: its properties), to show under its title.
pub(crate) fn group_of(
    page: &IndexedPage,
    blocks: impl IntoIterator<Item = Option<usize>>,
) -> BacklinkGroup {
    BacklinkGroup {
        title: page.summary.title.clone(),
        kind: page.summary.kind,
        journal_date: page.summary.journal_date.clone(),
        blocks: blocks
            .into_iter()
            .map(|b| backlink_block(&page.parsed, b))
            .collect(),
    }
}

fn backlink_block(parsed: &ParsedPage, block: Option<usize>) -> BacklinkBlock {
    let Some(b) = block else {
        return BacklinkBlock {
            line: 1,
            breadcrumbs: Vec::new(),
            text: String::new(),
            properties: parsed.page_properties.clone(),
        };
    };
    let block = &parsed.blocks[b];
    let mut breadcrumbs = Vec::new();
    let mut parent = block.parent;
    while let Some(p) = parent {
        let ancestor = &parsed.blocks[p];
        breadcrumbs.push(ancestor.text.lines().next().unwrap_or("").to_owned());
        parent = ancestor.parent;
    }
    breadcrumbs.reverse();
    BacklinkBlock {
        line: block.line,
        breadcrumbs,
        text: block.text.clone(),
        properties: block.properties.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(title: &str, kind: PageKind, date: Option<&str>) -> PageSummary {
        PageSummary {
            id: normalize(title),
            title: title.into(),
            kind,
            path: format!("{title}.md"),
            journal_date: date.map(Into::into),
            color: None,
            edited: None,
            mentioned: None,
        }
    }

    fn index() -> Index {
        Index::build([
            (
                page("Alpha", PageKind::Page, None),
                "alias:: A1, [[A2]]\ntags:: topic\n\n- links to [[Beta]] and itself [[alpha]] and [[A1]]\n".into(),
            ),
            (
                page("Beta", PageKind::Page, None),
                "- parent\n\t- child mentions [[A1]] #topic\n\t\t- deep [[A2]]\n".into(),
            ),
            (
                page("2026/12/20", PageKind::Journal, Some("2026-12-20")),
                "- [[beta]] and #missing\n".into(),
            ),
            (
                page("2026/12/24", PageKind::Journal, Some("2026-12-24")),
                "- [[Beta]] twice [[BETA]]\n- again [[Beta]]\n".into(),
            ),
            (
                page("2026/12/24", PageKind::Page, None),
                "- namespaced page that clashes with a journal title\n".into(),
            ),
        ])
    }

    #[test]
    fn resolves_names_aliases_and_journals() {
        let idx = index();
        assert_eq!(idx.resolve("ALPHA").unwrap().summary.title, "Alpha");
        assert_eq!(idx.resolve(" a1 ").unwrap().summary.title, "Alpha");
        assert_eq!(idx.resolve("A2").unwrap().summary.title, "Alpha");
        assert_eq!(
            idx.resolve("2026/12/24").unwrap().summary.kind,
            PageKind::Journal
        );
        assert!(idx.resolve("nope").is_none());
        assert_eq!(idx.canonical_id("A1"), "alpha");
        assert_eq!(idx.canonical_id("Missing Page"), "missing page");
        assert_eq!(idx.pages().count(), 5);
    }

    #[test]
    fn backlinks_grouped_and_ordered() {
        let groups = index().backlinks("beta");
        let titles: Vec<_> = groups.iter().map(|g| g.title.as_str()).collect();
        assert_eq!(titles, ["2026/12/24", "2026/12/20", "Alpha"]);
        // One entry per block, even with several refs in the same block.
        assert_eq!(groups[0].blocks.len(), 2);
        assert_eq!(groups[0].blocks[1].line, 2);
        assert_eq!(
            groups[2].blocks[0].text,
            "links to [[Beta]] and itself [[alpha]] and [[A1]]"
        );
    }

    #[test]
    fn backlinks_via_alias_with_breadcrumbs_excluding_self() {
        let groups = index().backlinks("Alpha");
        assert_eq!(groups.len(), 1, "self references are excluded: {groups:?}");
        let beta = &groups[0];
        assert_eq!(beta.title, "Beta");
        assert_eq!(beta.blocks.len(), 2);
        assert_eq!(beta.blocks[0].breadcrumbs, ["parent"]);
        assert_eq!(
            beta.blocks[1].breadcrumbs,
            ["parent", "child mentions [[A1]] #topic"]
        );
    }

    #[test]
    fn page_property_references() {
        let groups = index().backlinks("topic");
        let alpha = groups.iter().find(|g| g.title == "Alpha").unwrap();
        assert_eq!(alpha.blocks[0].text, "");
        assert_eq!(
            alpha.blocks[0].properties[1],
            Property("tags".into(), "topic".into())
        );
        assert_eq!(groups.len(), 2);
    }

    #[test]
    fn lists_tasks() {
        let idx = Index::build([
            (
                page("T1", PageKind::Page, None),
                "type:: task\nnext:: go\ndeadline:: 2026-12-30\n".into(),
            ),
            (page("T2", PageKind::Page, None), "type:: task\n".into()),
            (page("Plain", PageKind::Page, None), "- x\n".into()),
        ]);
        let list = idx.tasks(NaiveDate::from_ymd_opt(2026, 12, 24).unwrap());
        assert_eq!(list.waiting[0].title, "T1");
        assert_eq!(list.attention[0].title, "T2");
        assert_eq!(list.attention.len() + list.waiting.len(), 2);
    }

    #[test]
    fn counts_the_tasks_each_one_blocks() {
        let mut idx = Index::build([
            (
                page("Permit", PageKind::Page, None),
                "type:: task\nalias:: Paperwork\nblocker:: [[Permit]] itself doesn't count\n".into(),
            ),
            (
                page("Dig", PageKind::Page, None),
                "type:: task\nblocker:: [[permit]], also known as [[Paperwork]]\n".into(),
            ),
            (
                page("Build", PageKind::Page, None),
                "type:: task\nblocker:: [[Dig]] and #Paperwork\n".into(),
            ),
            (
                page("Party", PageKind::Page, None),
                "type:: spark\nblocker:: [[Build]]\n".into(),
            ),
            // Neither a mention elsewhere nor a blocker on another kind of page counts.
            (
                page("Call", PageKind::Page, None),
                "type:: task\nnext:: ask about the [[Permit]]\n\n- [[Permit]]\n  blocker:: [[Permit]]\n".into(),
            ),
            (page("Plain", PageKind::Page, None), "blocker:: [[Permit]]\n".into()),
        ]);
        let counts =
            |idx: &Index| ["Permit", "PAPERWORK", "Dig", "Build", "Party"].map(|n| idx.blocks(n));
        // Only directly: Party isn't counted for Dig.
        assert_eq!(counts(&idx), [2, 2, 1, 1, 0]);
        let list = idx.tasks(NaiveDate::from_ymd_opt(2026, 12, 24).unwrap());
        let permit = list.blocked.iter().find(|t| t.title == "Permit").unwrap();
        assert_eq!(permit.blocks, 2);

        // Build is done (moved out of the index): it isn't waiting any more. Party still names it.
        idx.remove("Build.md");
        assert_eq!(counts(&idx), [1, 1, 0, 1, 0]);
    }

    #[test]
    fn pages_know_the_latest_journal_that_mentions_them() {
        let mut idx = index();
        let mentioned =
            |idx: &Index, name: &str| idx.resolve(name).unwrap().summary.mentioned.clone();
        // Beta: in the 20th's and the 24th's journals, and in Alpha (not a journal).
        assert_eq!(mentioned(&idx, "Beta").as_deref(), Some("2026-12-24"));
        // Alpha is only mentioned (by alias) from Beta, a page.
        assert_eq!(mentioned(&idx, "Alpha"), None);

        // A later journal mentioning Alpha by an alias; the 24th's no longer mentions Beta.
        idx.upsert(
            page("2026/12/30", PageKind::Journal, Some("2026-12-30")),
            "- [[A2]]\n",
        );
        idx.upsert(
            page("2026/12/24", PageKind::Journal, Some("2026-12-24")),
            "- nothing\n",
        );
        assert_eq!(mentioned(&idx, "Alpha").as_deref(), Some("2026-12-30"));
        assert_eq!(mentioned(&idx, "Beta").as_deref(), Some("2026-12-20"));
    }

    #[test]
    fn finds_the_block_with_a_sentence() {
        let content = "- \n- First\n\t- Fed an **elephant**. Rested\n";
        let empty = (page("Empty", PageKind::Page, None), String::new());
        let index = Index::build([(page("Zoo", PageKind::Page, None), content.into()), empty]);
        let group = index.block_saying("zoo", "Rested").unwrap();
        assert_eq!(group.title, "Zoo");
        assert_eq!(group.blocks[0].text, "Fed an **elephant**. Rested");
        assert_eq!(group.blocks[0].breadcrumbs, ["First"]);
        assert_eq!(
            index.block_saying("Zoo", "Zoo").unwrap().blocks[0].text,
            "First"
        );
        assert!(index.block_saying("Empty", "Empty").is_none());
        assert!(index.block_saying("Gone", "Rested").is_none());
    }

    #[test]
    fn upsert_adds_and_replaces_pages() {
        let mut idx = index();
        assert!(idx.backlinks("Gamma").is_empty());

        // A new page, linking to Gamma and aliasing itself.
        idx.upsert(
            page("Delta", PageKind::Page, None),
            "alias:: D\n\n- see [[Gamma]]\n",
        );
        assert_eq!(idx.resolve("d").unwrap().summary.title, "Delta");
        assert_eq!(idx.backlinks("gamma")[0].title, "Delta");

        // Sorted position: by kind, then id.
        let mut sorted = Index::build([
            (page("Alpha", PageKind::Page, None), String::new()),
            (page("Zeta", PageKind::Page, None), String::new()),
            (
                page("2026/12/20", PageKind::Journal, Some("2026-12-20")),
                String::new(),
            ),
        ]);
        sorted.upsert(page("Delta", PageKind::Page, None), "");
        sorted.upsert(
            page("2026/12/24", PageKind::Journal, Some("2026-12-24")),
            "",
        );
        let titles: Vec<_> = sorted.pages().map(|p| p.summary.title.as_str()).collect();
        assert_eq!(
            titles,
            ["Alpha", "Delta", "Zeta", "2026/12/20", "2026/12/24"]
        );

        // Rewriting it (same path) drops the old references and alias.
        idx.upsert(
            page("Delta", PageKind::Page, None),
            "- now about [[Beta]]\n",
        );
        assert!(idx.backlinks("gamma").is_empty());
        assert!(idx.resolve("d").is_none());
        assert!(idx.backlinks("beta").iter().any(|g| g.title == "Delta"));
        assert_eq!(idx.pages().count(), 6);

        // Removing it drops its references too.
        idx.remove("Delta.md");
        assert!(idx.resolve("delta").is_none());
        assert!(!idx.backlinks("beta").iter().any(|g| g.title == "Delta"));
        assert_eq!(idx.pages().count(), 5);
    }

    #[test]
    fn lists_names_without_a_page() {
        let config = Config::from_edn(r#"{:journal/page-title-format "yyyy/MM/dd"}"#);
        let unwritten =
            |idx: &Index| -> Vec<(String, String)> { idx.unwritten(&config).into_iter().collect() };
        let pair = |id: &str, name: &str| (id.to_owned(), name.to_owned());
        let mut idx = index();
        // From page properties (`tags::`) and blocks; not the pages, aliases and journals.
        assert_eq!(
            unwritten(&idx),
            [pair("missing", "missing"), pair("topic", "topic")]
        );

        // Once each, as first written. Days without a journal aren't names.
        idx.upsert(
            page("Aaa", PageKind::Page, None),
            "- [[Big Idea]], #[[big idea]], [[2026/12/31]]\n  owner:: [[Bob]]\n- `[[code]]`\n",
        );
        // Gets a page.
        idx.upsert(page("Topic", PageKind::Page, None), "");
        assert_eq!(
            unwritten(&idx),
            [
                pair("big idea", "Big Idea"),
                pair("bob", "Bob"),
                pair("missing", "missing")
            ]
        );
    }

    #[test]
    fn missing_pages_still_have_backlinks() {
        let groups = index().backlinks("Missing");
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].title, "2026/12/20");
        assert!(index().backlinks("nobody-links-here").is_empty());
    }
}
