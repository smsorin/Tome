//! Removes empty bullets (E8, D-053). The browser does the same when a page is
//! left (`tidy` in `web/src/lib/edit.ts`); both are tested against
//! `tests/fixtures/tidy.json`.

use std::collections::HashSet;

use crate::parse::parse_page;

/// `text` without its empty bullets, and how many there were. One with text
/// somewhere under it stays, and so does everything if there are conflict
/// markers. `None` if nothing is to be removed.
pub fn tidy(text: &str) -> Option<(String, usize)> {
    if has_conflict(text) {
        return None;
    }
    let blocks = parse_page(text).blocks;
    let mut keep: Vec<bool> = blocks
        .iter()
        .map(|b| b.preamble || !b.text.trim().is_empty() || !b.properties.is_empty())
        .collect();
    // Children come after their parent.
    for (i, block) in blocks.iter().enumerate().rev() {
        if keep[i]
            && let Some(parent) = block.parent
        {
            keep[parent] = true;
        }
    }
    let empty = blocks.iter().zip(&keep).filter(|(_, keep)| !**keep);
    let empty: HashSet<usize> = empty.map(|(b, _)| b.line).collect();
    if empty.is_empty() {
        return None;
    }
    let lines = text.split_inclusive('\n').zip(1..);
    let mut out: String = lines
        .filter(|(_, line)| !empty.contains(line))
        .map(|(text, _)| text)
        .collect();
    // Still without a line break at the end, if the last line was removed.
    if !text.ends_with('\n') && out.ends_with('\n') {
        out.pop();
        if out.ends_with('\r') {
            out.pop();
        }
    }
    Some((out, empty.len()))
}

/// Whether there are unresolved conflict markers (M6).
fn has_conflict(text: &str) -> bool {
    let has = |marker: &str| {
        text.lines().any(|line| {
            let rest = line.strip_prefix(marker);
            rest.is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
        })
    };
    has("<<<<<<<") && has(">>>>>>>")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(serde::Deserialize)]
    struct Case {
        name: String,
        before: String,
        after: String,
    }

    #[test]
    fn agrees_with_the_browser() {
        let cases = include_str!("../../../tests/fixtures/tidy.json");
        let cases: Vec<Case> = serde_json::from_str(cases).unwrap();
        for Case {
            name,
            before,
            after,
        } in cases
        {
            let tidied = tidy(&before);
            assert_eq!(tidied.is_none(), before == after, "{name}");
            assert_eq!(tidied.map_or(before, |(text, _)| text), after, "{name}");
        }
        assert_eq!(tidy("-\n- a\n-\r\n").unwrap(), ("- a\n".into(), 2));
        assert_eq!(tidy("- a\r\n-").unwrap(), ("- a".into(), 1));
    }
}
