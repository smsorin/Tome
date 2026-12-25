//! Open to-dos: blocks that start with a marker such as `TODO` or `LATER`,
//! on any indexed page, most recent first (D-051).

use std::cmp::Reverse;

use chrono::NaiveDate;
use serde::Serialize;
use ts_rs::TS;

use crate::index::{BacklinkGroup, Index, IndexedPage, group_of};
use crate::parse::Block;

/// Not `DONE`, `CANCELED` or `CANCELLED`.
const OPEN_MARKERS: [&str; 5] = ["TODO", "DOING", "LATER", "NOW", "WAITING"];

/// The most recent open to-dos, grouped by the page they're on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct TodoList {
    pub groups: Vec<BacklinkGroup>,
    /// How many there are, including those over the limit.
    #[ts(type = "number")]
    pub total: usize,
}

fn is_open(block: &Block) -> bool {
    let word = block.text.split([' ', '\n']).next().unwrap_or("");
    OPEN_MARKERS.contains(&word)
}

impl TodoList {
    /// The first `limit` to-dos. Blocks have no dates of their own, so a
    /// journal's are from its day, and a page's from the day the file was last
    /// edited (`day_of` turns Unix seconds into the local date). On a page
    /// they stay in the order they're written in.
    pub fn new(index: &Index, limit: usize, day_of: impl Fn(i64) -> Option<NaiveDate>) -> Self {
        let mut pages: Vec<(&IndexedPage, Vec<usize>)> = index
            .pages()
            .map(|page| {
                let blocks = page.parsed.blocks.iter().enumerate();
                let open = blocks.filter(|(_, b)| is_open(b)).map(|(i, _)| i);
                (page, open.collect())
            })
            .filter(|(_, open): &(_, Vec<usize>)| !open.is_empty())
            .collect();
        pages.sort_by_cached_key(|(page, _)| {
            let s = &page.summary;
            let edited = || Some(day_of(s.edited?)?.format("%Y-%m-%d").to_string());
            let day = s.journal_date.clone().or_else(edited);
            // Same day: the journal, then the latest edit.
            let journal = s.journal_date.is_some();
            (Reverse((day, journal, s.edited)), s.id.clone())
        });

        let total = pages.iter().map(|(_, open)| open.len()).sum();
        let mut left = limit;
        let mut groups = Vec::new();
        for (page, mut open) in pages {
            if left == 0 {
                break;
            }
            open.truncate(left);
            left -= open.len();
            groups.push(group_of(page, open.into_iter().map(Some)));
        }
        Self { groups, total }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{PageKind, PageSummary};

    fn page(title: &str, date: Option<&str>, edited: Option<i64>) -> PageSummary {
        PageSummary {
            id: title.to_lowercase(),
            title: title.into(),
            kind: match date {
                Some(_) => PageKind::Journal,
                None => PageKind::Page,
            },
            path: format!("{title}.md"),
            journal_date: date.map(Into::into),
            color: None,
            edited,
            mentioned: None,
        }
    }

    /// Titles with the texts under them. Days are counted from 2026-12-01.
    fn list(pages: Vec<(PageSummary, &str)>, limit: usize) -> (Vec<(String, Vec<String>)>, usize) {
        let index = Index::build(pages.into_iter().map(|(s, c)| (s, c.to_owned())));
        let list = TodoList::new(&index, limit, |t| {
            NaiveDate::from_ymd_opt(2026, 12, 1 + u32::try_from(t / 86_400).unwrap())
        });
        let texts = |g: BacklinkGroup| g.blocks.into_iter().map(|b| b.text).collect();
        let groups = list.groups.into_iter();
        (
            groups.map(|g| (g.title.clone(), texts(g))).collect(),
            list.total,
        )
    }

    const DAY: i64 = 86_400;

    #[test]
    fn lists_only_open_markers() {
        let content = "- TODO a\n- DOING b\n- LATER c\n- NOW d\n- WAITING e\n- TODO\n- TODO\n  two lines\n\
                       - DONE x\n- CANCELED x\n- CANCELLED x\n- TODOS x\n- todo x\n- a TODO x\n- x\n";
        let (groups, total) = list(vec![(page("P", None, None), content)], 100);
        assert_eq!(total, 7);
        assert_eq!(
            groups[0].1,
            [
                "TODO a",
                "DOING b",
                "LATER c",
                "NOW d",
                "WAITING e",
                "TODO",
                "TODO\ntwo lines"
            ]
        );
    }

    #[test]
    fn most_recent_first() {
        let todo = "- TODO x\n";
        let (groups, _) = list(
            vec![
                (page("Unknown", None, None), todo),
                (page("Same day, earlier", None, Some(9 * DAY + 1)), todo),
                (page("Same day, later", None, Some(9 * DAY + 2)), todo),
                (page("Newest", None, Some(20 * DAY)), todo),
                (page("Nothing open", None, Some(25 * DAY)), "- DONE x\n"),
                // A journal counts from its day, however late it was edited.
                (page("Tenth", Some("2026-12-10"), Some(28 * DAY)), todo),
                (page("Eleventh", Some("2026-12-11"), None), todo),
            ],
            100,
        );
        let titles: Vec<_> = groups.iter().map(|g| g.0.as_str()).collect();
        assert_eq!(
            titles,
            [
                "Newest",
                "Eleventh",
                "Tenth",
                "Same day, later",
                "Same day, earlier",
                "Unknown"
            ]
        );
    }

    #[test]
    fn stops_at_the_limit_but_counts_all() {
        let pages = || {
            vec![
                (page("B", Some("2026-12-02"), None), "- TODO 1\n- TODO 2\n"),
                (page("A", Some("2026-12-01"), None), "- TODO 3\n- TODO 4\n"),
            ]
        };
        let (groups, total) = list(pages(), 3);
        assert_eq!(total, 4);
        assert_eq!(groups[1], ("A".into(), vec!["TODO 3".into()]));
        let (groups, total) = list(pages(), 2);
        assert_eq!((groups.len(), total), (1, 4));
        assert_eq!(list(pages(), 0), (vec![], 4));
    }
}
