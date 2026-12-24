//! In-memory index over all pages: name/alias resolution and backlinks.

use std::collections::HashMap;

use serde::Serialize;
use ts_rs::TS;

use crate::parse::{ParsedPage, Property, parse_page, property_refs};
use crate::task::{Task, TaskList, TaskSummary};
use crate::{PageKind, PageSummary};
use chrono::NaiveDate;

#[derive(Debug)]
pub struct IndexedPage {
    pub summary: PageSummary,
    pub aliases: Vec<String>,
    pub task: Option<Task>,
    pub parsed: ParsedPage,
}

/// Where a reference occurs: a page and a block index (`None` = page properties).
type Occurrence = (usize, Option<usize>);

#[derive(Debug, Default)]
pub struct Index {
    pages: Vec<IndexedPage>,
    by_name: HashMap<String, usize>,
    backlinks: HashMap<String, Vec<Occurrence>>,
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
            let parsed = parse_page(&content);
            let aliases = parsed
                .page_properties
                .iter()
                .filter(|p| p.0.eq_ignore_ascii_case("alias"))
                .flat_map(property_refs)
                .collect();
            index.pages.push(IndexedPage {
                summary,
                aliases,
                task: Task::from_properties(&parsed.page_properties),
                parsed,
            });
        }

        // Real pages first, then journals (which win on a name clash, e.g.
        // `2026/12/24` vs. a namespaced page), then aliases where still free.
        for kind in [PageKind::Page, PageKind::Journal] {
            for (i, page) in index.pages.iter().enumerate() {
                if page.summary.kind == kind {
                    index.by_name.insert(page.summary.id.clone(), i);
                }
            }
        }
        for (i, page) in index.pages.iter().enumerate() {
            for alias in &page.aliases {
                index.by_name.entry(normalize(alias)).or_insert(i);
            }
        }

        let mut backlinks: HashMap<String, Vec<Occurrence>> = HashMap::new();
        for (i, page) in index.pages.iter().enumerate() {
            let parsed = &page.parsed;
            let occurrences = parsed.page_refs.iter().map(|r| (r, None)).chain(
                parsed
                    .blocks
                    .iter()
                    .enumerate()
                    .flat_map(|(b, block)| block.refs.iter().map(move |r| (r, Some(b)))),
            );
            for (target, block) in occurrences {
                let key = index.canonical_id(target);
                let list = backlinks.entry(key).or_default();
                if list.last() != Some(&(i, block)) {
                    list.push((i, block));
                }
            }
        }
        index.backlinks = backlinks;
        index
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
            })
        }))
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
        let id = self.canonical_id(name);
        let Some(occurrences) = self.backlinks.get(&id) else {
            return Vec::new();
        };
        let mut groups: Vec<(usize, BacklinkGroup)> = Vec::new();
        for &(page_idx, block) in occurrences {
            let page = &self.pages[page_idx];
            if page.summary.id == id {
                continue;
            }
            let entry = match groups.iter_mut().find(|(i, _)| *i == page_idx) {
                Some((_, group)) => group,
                None => {
                    groups.push((
                        page_idx,
                        BacklinkGroup {
                            title: page.summary.title.clone(),
                            kind: page.summary.kind,
                            journal_date: page.summary.journal_date.clone(),
                            blocks: Vec::new(),
                        },
                    ));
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
    fn missing_pages_still_have_backlinks() {
        let groups = index().backlinks("Missing");
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].title, "2026/12/20");
        assert!(index().backlinks("nobody-links-here").is_empty());
    }
}
