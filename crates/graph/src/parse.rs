//! Outline + reference parsing for LogSeq-style Markdown pages.
//!
//! The rules are specified by the conformance fixtures in
//! `tests/fixtures/parse/` (shared with the TypeScript parser in `web/`).
//! In short:
//! - Leading `key:: value` lines are page properties. So is a first block
//!   made only of properties and without children.
//! - Lines before the first bullet (other than page properties) form a
//!   "preamble" block (non-outline files are a single preamble block).
//! - A bullet is `- ` (or a lone `-`) after optional indentation. Nesting is
//!   by indentation width; continuation lines are dedented by the bullet's
//!   indentation plus two.
//! - Inside ``` / ~~~ fences nothing is a bullet, property or reference.
//! - References: `[[Page]]`, `#[[Page]]`, `#tag`, plus `tags::`/`alias::` values.

use std::ops::Range;

use serde::Serialize;
use ts_rs::TS;

/// A `key:: value` property.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct Property(pub String, pub String);

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Block {
    pub depth: usize,
    pub parent: Option<usize>,
    /// Text before the first bullet (not part of the outline; no bullet).
    pub preamble: bool,
    /// 1-based line of the block's first line.
    pub line: usize,
    /// Block text without bullet, indentation and property lines.
    pub text: String,
    pub properties: Vec<Property>,
    /// Referenced page names (original casing), deduplicated case-insensitively.
    pub refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Default)]
pub struct ParsedPage {
    pub page_properties: Vec<Property>,
    pub page_refs: Vec<String>,
    pub blocks: Vec<Block>,
}

struct RawBlock {
    width: usize,
    indent_chars: usize,
    line: usize,
    text: Vec<String>,
    properties: Vec<Property>,
    fence: Option<&'static str>,
    preamble: bool,
}

impl RawBlock {
    fn new(line: usize, indent: &str, preamble: bool) -> Self {
        Self {
            width: indent.chars().map(|c| if c == '\t' { 4 } else { 1 }).sum(),
            indent_chars: indent.chars().count(),
            line,
            text: Vec::new(),
            properties: Vec::new(),
            fence: None,
            preamble,
        }
    }

    /// Adds an (already dedented) line, classifying it as property or text.
    fn push(&mut self, line: &str) {
        let in_fence = self.fence.is_some();
        self.fence = update_fence(self.fence, line);
        if !in_fence
            && !self.preamble
            && let Some(prop) = parse_property(line)
        {
            self.properties.push(prop);
            return;
        }
        self.text.push(line.to_owned());
    }

    fn finish(mut self) -> (usize, Block) {
        while self.text.last().is_some_and(|l| l.trim().is_empty()) {
            self.text.pop();
        }
        let text = self.text.join("\n");
        let mut refs = scan_refs(&text);
        for p in &self.properties {
            refs.extend(property_refs(p));
        }
        let block = Block {
            depth: 0,
            parent: None,
            preamble: self.preamble,
            line: self.line,
            text,
            properties: self.properties,
            refs: dedup(refs),
        };
        (self.width, block)
    }
}

pub fn parse_page(content: &str) -> ParsedPage {
    let mut page_properties = Vec::new();
    let mut raw: Vec<RawBlock> = Vec::new();
    let mut in_header = true;

    for (idx, line) in content.lines().enumerate() {
        let line_no = idx + 1;
        let current_in_fence = raw.last().is_some_and(|b| b.fence.is_some());

        if !current_in_fence && let Some((indent, rest)) = bullet(line) {
            in_header = false;
            let mut block = RawBlock::new(line_no, indent, false);
            block.push(rest);
            raw.push(block);
            continue;
        }
        if in_header {
            if let Some(prop) = parse_property(line) {
                page_properties.push(prop);
                continue;
            }
            if line.trim().is_empty() {
                continue;
            }
            in_header = false;
            raw.push(RawBlock::new(line_no, "", true));
        }
        let block = raw.last_mut().expect("a block is open after the header");
        let dedented = if block.preamble {
            line
        } else {
            strip_leading_ws(line, block.indent_chars + 2)
        };
        block.push(dedented);
    }

    let mut finished: Vec<(usize, Block)> = raw.into_iter().map(RawBlock::finish).collect();

    // A first block made only of properties (and without children) holds page properties.
    if page_properties.is_empty()
        && let Some((width, first)) = finished.first()
        && !first.preamble
        && first.text.is_empty()
        && !first.properties.is_empty()
        && finished.get(1).is_none_or(|(w, _)| w <= width)
    {
        let (_, first) = finished.remove(0);
        page_properties = first.properties;
    }

    // Assign depth/parent by indentation width.
    let mut stack: Vec<(usize, usize)> = Vec::new(); // (width, block index)
    let mut blocks = Vec::with_capacity(finished.len());
    for (idx, (width, mut block)) in finished.into_iter().enumerate() {
        if !block.preamble {
            while stack.last().is_some_and(|&(w, _)| w >= width) {
                stack.pop();
            }
            block.parent = stack.last().map(|&(_, i)| i);
            block.depth = stack.len();
            stack.push((width, idx));
        }
        blocks.push(block);
    }

    let page_refs = dedup(page_properties.iter().flat_map(property_refs).collect());
    ParsedPage {
        page_properties,
        page_refs,
        blocks,
    }
}

/// The 0-based lines on which a block's bullet is. What's before the first one
/// is the page's header.
pub fn block_lines(content: &str) -> Vec<usize> {
    let mut starts = Vec::new();
    let mut fence = None;
    for (i, line) in content.lines().enumerate() {
        let text = match bullet(line) {
            Some((_, rest)) if fence.is_none() => {
                starts.push(i);
                rest
            }
            _ => line,
        };
        fence = update_fence(fence, text);
    }
    starts
}

/// Splits a bullet line into (indentation, content after `- `).
pub(crate) fn bullet(line: &str) -> Option<(&str, &str)> {
    let rest = line.trim_start_matches([' ', '\t']);
    let indent = &line[..line.len() - rest.len()];
    if let Some(content) = rest.strip_prefix("- ") {
        Some((indent, content))
    } else if rest == "-" {
        Some((indent, ""))
    } else {
        None
    }
}

pub(crate) fn strip_leading_ws(line: &str, max_chars: usize) -> &str {
    let mut start = 0;
    for (n, (i, c)) in line.char_indices().enumerate() {
        if n == max_chars || !(c == ' ' || c == '\t') {
            return &line[i..];
        }
        start = i + c.len_utf8();
    }
    &line[start..]
}

pub(crate) fn update_fence(fence: Option<&'static str>, line: &str) -> Option<&'static str> {
    let trimmed = line.trim_start();
    match fence {
        Some(marker) if trimmed.starts_with(marker) => None,
        Some(marker) => Some(marker),
        None if trimmed.starts_with("```") => Some("```"),
        None if trimmed.starts_with("~~~") => Some("~~~"),
        None => None,
    }
}

/// Parses `key:: value` (key: ASCII letters, digits, `_`, `-`).
pub fn parse_property(line: &str) -> Option<Property> {
    let (key, value) = line.split_once("::")?;
    if key.is_empty()
        || !key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return None;
    }
    if !(value.is_empty() || value.starts_with(' ')) {
        return None;
    }
    Some(Property(key.to_owned(), value.trim().to_owned()))
}

/// The names in a page's `alias::` properties.
pub fn aliases(page_properties: &[Property]) -> Vec<String> {
    page_properties
        .iter()
        .filter(|p| p.0.eq_ignore_ascii_case("alias"))
        .flat_map(property_refs)
        .collect()
}

/// References contained in a property value.
pub fn property_refs(Property(key, value): &Property) -> Vec<String> {
    match key.to_ascii_lowercase().as_str() {
        "tags" | "alias" => split_names(value)
            .into_iter()
            .map(|range| {
                let v = value[range].trim();
                let v = v.strip_prefix('#').unwrap_or(v);
                v.strip_prefix("[[")
                    .and_then(|v| v.strip_suffix("]]"))
                    .unwrap_or(v)
                    .trim()
                    .to_owned()
            })
            .filter(|v| !v.is_empty())
            .collect(),
        _ => scan_refs(value),
    }
}

/// The parts of a `tags::` or `alias::` value: separated by commas, except for
/// those inside `[[...]]`.
pub(crate) fn split_names(value: &str) -> Vec<Range<usize>> {
    let b = value.as_bytes();
    let (mut out, mut start, mut i) = (Vec::new(), 0, 0);
    while i < b.len() {
        if b[i..].starts_with(b"[[")
            && let Some((_, end)) = bracket(value, i)
        {
            i = end;
            continue;
        }
        if b[i] == b',' {
            out.push(start..i);
            start = i + 1;
        }
        i += 1;
    }
    out.push(start..b.len());
    out
}

fn dedup(refs: Vec<String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    refs.into_iter()
        .filter(|r| seen.insert(r.to_lowercase()))
        .collect()
}

/// Finds page references in Markdown text, skipping fenced code, inline code
/// and backslash escapes.
pub fn scan_refs(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut fence = None;
    for line in text.lines() {
        let was_in_fence = fence.is_some();
        fence = update_fence(fence, line);
        if !was_in_fence && fence.is_none() {
            out.extend(scan_line(line).into_iter().map(|r| r.name));
        }
    }
    out
}

/// `text` without fenced code blocks and inline code.
pub(crate) fn strip_code(text: &str) -> String {
    let mut out = String::new();
    let mut fence = None;
    for line in text.lines() {
        let was_in_fence = fence.is_some();
        fence = update_fence(fence, line);
        if was_in_fence || fence.is_some() {
            continue;
        }
        let b = line.as_bytes();
        let (mut kept, mut i) = (0, 0);
        while i < b.len() {
            match b[i] {
                b'`' => {
                    let run = b[i..].iter().take_while(|&&c| c == b'`').count();
                    let start = i;
                    i += run;
                    if let Some(end) = closing_backticks(b, i, run) {
                        out.push_str(&line[kept..start]);
                        (kept, i) = (end, end);
                    }
                }
                b'\\' if b.get(i + 1).is_some_and(u8::is_ascii_punctuation) => i += 2,
                _ => i += 1,
            }
        }
        out.push_str(&line[kept..]);
        out.push('\n');
    }
    out
}

const TAG_STOP: &[u8] = b",;!?\"'()[]{}*~`<>";

/// How a reference is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Form {
    /// `[[Page]]`
    Link,
    /// `#tag`
    Tag,
    /// `#[[Page]]`
    TagLink,
}

/// A reference in a line of text.
pub(crate) struct Ref {
    pub name: String,
    pub form: Form,
    /// All of it, with brackets and `#`.
    pub range: Range<usize>,
}

/// The references in one line that isn't in a code fence.
pub(crate) fn scan_line(line: &str) -> Vec<Ref> {
    let mut out = Vec::new();
    let b = line.as_bytes();
    let n = b.len();
    let mut i = 0;
    while i < n {
        match b[i] {
            b'`' => {
                let run = b[i..].iter().take_while(|&&c| c == b'`').count();
                i = match closing_backticks(b, i + run, run) {
                    Some(end) => end,
                    None => i + run,
                };
            }
            b'\\' => {
                i += if b.get(i + 1).is_some_and(u8::is_ascii_punctuation) {
                    2
                } else {
                    1
                };
            }
            b'[' if b[i..].starts_with(b"[[") => match bracket(line, i) {
                Some((name, end)) => {
                    let (form, range) = (Form::Link, i..end);
                    out.push(Ref { name, form, range });
                    i = end;
                }
                None => i += 2,
            },
            b'#' if i == 0 || matches!(b[i - 1], b' ' | b'\t' | b'(' | b'|') => {
                if b[i + 1..].starts_with(b"[[") {
                    match bracket(line, i + 1) {
                        Some((name, end)) => {
                            let (form, range) = (Form::TagLink, i..end);
                            out.push(Ref { name, form, range });
                            i = end;
                        }
                        None => i += 3,
                    }
                    continue;
                }
                match tag_end(b, i + 1) {
                    Some(end) => {
                        let name = line[i + 1..end].to_owned();
                        let (form, range) = (Form::Tag, i..end);
                        out.push(Ref { name, form, range });
                        i = end;
                    }
                    None => i += 1,
                }
            }
            _ => i += 1,
        }
    }
    out
}

/// End (exclusive) of a `#tag` whose name starts at `start`, if it is one.
pub(crate) fn tag_end(b: &[u8], start: usize) -> Option<usize> {
    let mut end = start;
    while end < b.len() && !b[end].is_ascii_whitespace() && !TAG_STOP.contains(&b[end]) {
        end += 1;
    }
    while end > start && matches!(b[end - 1], b'.' | b':') {
        end -= 1;
    }
    (end > start && b[start] != b'#').then_some(end)
}

fn closing_backticks(b: &[u8], from: usize, run: usize) -> Option<usize> {
    let mut j = from;
    while j < b.len() {
        if b[j] == b'`' {
            let len = b[j..].iter().take_while(|&&c| c == b'`').count();
            if len == run {
                return Some(j + len);
            }
            j += len;
        } else {
            j += 1;
        }
    }
    None
}

/// Parses `[[...]]` (with nesting) starting at `start`; returns the trimmed
/// inner text and the end index. Empty or unclosed brackets are not references.
fn bracket(line: &str, start: usize) -> Option<(String, usize)> {
    let b = line.as_bytes();
    let mut depth = 0usize;
    let mut j = start;
    while j + 1 < b.len() {
        if b[j] == b'[' && b[j + 1] == b'[' {
            depth += 1;
            j += 2;
        } else if b[j] == b']' && b[j + 1] == b']' {
            depth -= 1;
            j += 2;
            if depth == 0 {
                let inner = line[start + 2..j - 2].trim();
                return (!inner.is_empty()).then(|| (inner.to_owned(), j));
            }
        } else {
            j += 1;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_lines_of_blocks() {
        let page = "a:: b\n\n- x\n  more\n  ```\n  - code\n  ```\n\t-\n- ~~~\n- code\n";
        assert_eq!(block_lines(page), [2, 7, 8]);
        assert_eq!(block_lines("Text\n"), [0; 0]);
    }
    use std::path::Path;

    #[test]
    fn conformance_fixtures() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/parse");
        let mut count = 0;
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|e| e != "md") || path.ends_with("README.md") {
                continue;
            }
            let content = std::fs::read_to_string(&path).unwrap();
            let expected: serde_json::Value = serde_json::from_str(
                &std::fs::read_to_string(path.with_extension("json")).unwrap(),
            )
            .unwrap();
            let actual = serde_json::to_value(parse_page(&content)).unwrap();
            assert_eq!(actual, expected, "fixture {}", path.display());
            count += 1;
        }
        assert!(count >= 8, "expected the fixture set, found {count}");
    }

    #[test]
    fn properties() {
        assert_eq!(
            parse_property("key:: value"),
            Some(Property("key".into(), "value".into()))
        );
        assert_eq!(
            parse_property("empty::"),
            Some(Property("empty".into(), "".into()))
        );
        assert_eq!(parse_property("no space::x"), None);
        assert_eq!(parse_property("key::x"), None);
        assert_eq!(parse_property(":: value"), None);
        assert_eq!(parse_property("plain text"), None);
    }

    #[test]
    fn property_refs_by_key() {
        let p = |k: &str, v: &str| property_refs(&Property(k.into(), v.into()));
        assert_eq!(
            p("Tags", "a, #b, [[C d]], , #[[e]]"),
            ["a", "b", "C d", "e"]
        );
        assert_eq!(p("note", "see [[X]] and #y"), ["X", "y"]);
        assert!(p("id", "6766a1b2-0000").is_empty());
    }

    #[test]
    fn unterminated_inline_code_is_literal() {
        assert_eq!(scan_refs("``open #tag"), ["tag"]);
        assert_eq!(scan_refs("`a`` #x"), ["x"]);
        assert_eq!(scan_refs("`` a ` b `` #y"), ["y"]);
    }

    #[test]
    fn hash_bracket_edge_cases() {
        assert_eq!(scan_refs("#[[]] #[[x"), Vec::<String>::new());
        assert_eq!(scan_refs("trailing #"), Vec::<String>::new());
        assert_eq!(scan_refs("\\a #b"), ["b"]);
    }

    #[test]
    fn crlf_and_unicode() {
        let page = parse_page("- été #café\r\n\t- 子 [[ページ]]\r\n");
        assert_eq!(page.blocks[0].refs, ["café"]);
        assert_eq!(page.blocks[1].refs, ["ページ"]);
        assert_eq!(page.blocks[1].parent, Some(0));
    }

    #[test]
    fn empty_page() {
        assert_eq!(parse_page(""), ParsedPage::default());
        assert_eq!(parse_page("\n\n"), ParsedPage::default());
    }

    #[test]
    fn first_property_block_with_children_stays_a_block() {
        let page = parse_page("- tags:: x\n\t- child\n");
        assert!(page.page_properties.is_empty());
        assert_eq!(page.blocks.len(), 2);
        assert_eq!(page.blocks[0].refs, ["x"]);
    }

    #[test]
    fn strip_leading_ws_limits() {
        assert_eq!(strip_leading_ws("    x", 2), "  x");
        assert_eq!(strip_leading_ws("   ", 5), "");
        assert_eq!(strip_leading_ws("\t  x", 3), "x");
    }
}
