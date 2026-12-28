//! What pages are about, as plain-text passages to embed (D-041): their
//! names, the sentences on them, and the sentences elsewhere that link to
//! them. No code, URLs, properties or Markdown syntax.

use std::collections::{BTreeMap, BTreeSet};

use pulldown_cmark::{Event, Options, Parser};
use unicode_segmentation::UnicodeSegmentation;

use crate::parse::{scan_refs, strip_code};
use crate::{Config, Index, PageKind};

/// Longer "sentences" are cut: they're data rather than prose, and the
/// embedding models have an input limit.
const MAX_CHARS: usize = 2000;

pub(crate) const MARKERS: [&str; 8] = [
    "TODO",
    "DOING",
    "DONE",
    "LATER",
    "NOW",
    "WAITING",
    "CANCELED",
    "CANCELLED",
];

/// The titles of the pages a passage belongs to.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Titles {
    /// Pages it's about. They may be only linked to and have no file yet, but
    /// are never journals.
    pub about: BTreeSet<String>,
    /// Pages and journals it's written on, or that it names.
    pub on: BTreeSet<String>,
}

/// Every passage, with its pages.
pub fn passages(index: &Index, config: &Config) -> BTreeMap<String, Titles> {
    // Links to a page without a file may differ in case: use the first.
    let mut unwritten = index.unwritten(config);
    let names: Vec<String> = unwritten.values().cloned().collect();
    let mut linked_title = |name: &str| match index.resolve(name) {
        Some(page) => (page.summary.kind == PageKind::Page).then(|| page.summary.title.clone()),
        None if config.parse_journal_title(name).is_some() => None,
        None => {
            let id = crate::index::normalize(name);
            Some(unwritten.entry(id).or_insert_with(|| name.into()).clone())
        }
    };

    let mut out: BTreeMap<String, Titles> = BTreeMap::new();
    let mut add = |text: &str, about: Option<&String>, on: Option<&String>| {
        if text.contains(char::is_alphabetic) {
            let titles = out.entry(text.to_owned()).or_default();
            titles.about.extend(about.cloned());
            titles.on.extend(on.cloned());
        }
    };
    // Also those only named in properties, which aren't prose otherwise.
    for name in names.iter().filter(|name| !name.contains("://")) {
        add(name, Some(name), None);
    }
    for page in index.pages() {
        let own = (page.summary.kind == PageKind::Page).then_some(&page.summary.title);
        if let Some(title) = own {
            add(title, own, own);
            for alias in &page.aliases {
                add(alias, own, own);
            }
        }
        for block in &page.parsed.blocks {
            for sentence in sentences(&block.text) {
                add(&sentence.text, own, Some(&page.summary.title));
                for name in &sentence.refs {
                    if let Some(title) = linked_title(name) {
                        add(&title, Some(&title), None);
                        add(&sentence.text, Some(&title), None);
                    }
                }
            }
        }
    }
    out
}

#[derive(Debug, PartialEq, Eq)]
struct Sentence {
    text: String,
    refs: Vec<String>,
}

/// The sentences of a block's Markdown text. A line break always ends one.
fn sentences(text: &str) -> Vec<Sentence> {
    let text = strip_code(text);
    let text = MARKERS
        .iter()
        .find_map(|m| text.strip_prefix(m)?.strip_prefix(' '))
        .unwrap_or(&text);
    let mut out = Vec::new();
    for line in text.lines() {
        // First of all, or a `?` in a URL would end the sentence.
        let line = remove_urls(line);
        let mut raw = String::new();
        let mut pieces = line.unicode_sentences().peekable();
        while let Some(piece) = pieces.next() {
            raw.push_str(piece);
            // Don't split inside a link such as `[[Dr. Who]]`.
            let inside_link = raw.matches("[[").count() > raw.matches("]]").count();
            if inside_link && pieces.peek().is_some() {
                continue;
            }
            let text = plain_text(raw.trim());
            if text.contains(char::is_alphabetic) {
                out.push(Sentence {
                    text,
                    refs: scan_refs(&raw),
                });
            }
            raw.clear();
        }
    }
    out
}

/// The prose of a block's Markdown text, as plain text.
pub fn prose(text: &str) -> String {
    let sentences: Vec<_> = sentences(text).into_iter().map(|s| s.text).collect();
    sentences.join(" ")
}

/// Whether a block with this Markdown text has a passage `sentence`.
pub(crate) fn says(text: &str, sentence: &str) -> bool {
    sentences(text).iter().any(|s| s.text == sentence)
}

/// `[text](https://...)` becomes `[text]()`, which is still a link.
fn remove_urls(line: &str) -> String {
    let mut out = String::new();
    let mut rest = line;
    while let Some((before, after)) = rest.split_once("://") {
        out.push_str(before.trim_end_matches(|c: char| c.is_ascii_alphanumeric()));
        let end = after.find(|c: char| c.is_whitespace() || ")>]}\"".contains(c));
        rest = &after[end.unwrap_or(after.len())..];
    }
    out + rest
}

/// The text a reader sees, without Markdown syntax, block references and macros.
fn plain_text(markdown: &str) -> String {
    let markdown = remove_between(markdown, "{{", "}}");
    let markdown = remove_between(&markdown, "((", "))");
    let markdown = markdown.replace("[[", "").replace("]]", "");
    let mut text = String::new();
    for event in Parser::new_ext(&markdown, Options::ENABLE_STRIKETHROUGH) {
        if let Event::Text(t) = event {
            text.push_str(&t);
        }
    }
    let words: Vec<_> = text
        .split_whitespace()
        .map(|word| word.strip_prefix('#').unwrap_or(word))
        .filter(|word| !matches!(*word, "" | "<>"))
        .collect();
    words.join(" ").chars().take(MAX_CHARS).collect()
}

fn remove_between(text: &str, open: &str, close: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once(open) {
        let Some((_, after)) = after.split_once(close) else {
            break;
        };
        out.push_str(before);
        rest = after;
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PageSummary;

    fn texts(block: &str) -> Vec<String> {
        sentences(block).into_iter().map(|s| s.text).collect()
    }

    #[test]
    fn splits_sentences_and_keeps_their_links() {
        let found = sentences("Met [[Dr. Who]] at 3.30 p.m. today. Bring #gifts!\nNext line");
        let expected = [
            ("Met Dr. Who at 3.30 p.m. today.", vec!["Dr. Who"]),
            ("Bring gifts!", vec!["gifts"]),
            ("Next line", vec![]),
        ];
        assert_eq!(found.len(), expected.len(), "{found:?}");
        for (sentence, (text, refs)) in found.iter().zip(expected) {
            assert_eq!(sentence.text, text);
            assert_eq!(sentence.refs, refs);
        }
        // Never closed: still text.
        assert_eq!(
            texts("An [[open link. And more"),
            ["An open link. And more"]
        );
    }

    #[test]
    fn leaves_out_what_is_not_prose() {
        assert_eq!(texts("LATER **Call** _mum_ ~~now~~"), ["Call mum now"]);
        assert_eq!(texts("LATERAL thinking"), ["LATERAL thinking"]);
        assert_eq!(texts("## A heading"), ["A heading"]);
        assert_eq!(
            texts("See [the site](https://x.org/?key=1) or https://y.org/a?b=C. <https://z.org>"),
            ["See the site or"]
        );
        assert_eq!(
            texts("Run `secret. Command` now\n```\nlet x = 1;\n```\nDone"),
            ["Run now", "Done"]
        );
        assert_eq!(
            texts("Video {{video https://v.org}} ((0a1b-2c)) here {{open"),
            ["Video here {{open"]
        );
        assert_eq!(texts("12.5 - 3\n---\n\n#"), [""; 0]);
        assert_eq!(texts(&"word ".repeat(1000))[0].chars().count(), MAX_CHARS);
    }

    #[test]
    fn passages_belong_to_their_page_and_the_pages_they_link_to() {
        let page = |title: &str, kind, content: &str| {
            let summary = PageSummary {
                id: title.to_lowercase(),
                title: title.into(),
                kind,
                path: format!("{title}.md"),
                journal_date: None,
                color: None,
                edited: None,
                mentioned: None,
            };
            (summary, content.to_owned())
        };
        let index = Index::build([
            page(
                "Christmas",
                PageKind::Page,
                "alias:: Xmas\ntags:: Holidays, https://x.org\n\n- Buy a tree. Ask [[Anna]].\n  owner:: [[Bob]], not me\n",
            ),
            page(
                "2026/12/24",
                PageKind::Journal,
                "- Wrapped presents for #xmas\n- Rested, see [[2026/12/25]] and [[2026/12/24]]\n- Saw #anna\n- 1984\n",
            ),
            page("1984", PageKind::Page, ""),
        ]);
        let found = passages(
            &index,
            &Config::from_edn(r#"{:journal/page-title-format "yyyy/MM/dd"}"#),
        );
        fn list(titles: &BTreeSet<String>) -> Vec<&str> {
            titles.iter().map(String::as_str).collect()
        }
        let found: Vec<(&str, Vec<&str>, Vec<&str>)> = found
            .iter()
            .map(|(text, titles)| (text.as_str(), list(&titles.about), list(&titles.on)))
            .collect();
        let journal = "2026/12/24";
        assert_eq!(
            found,
            [
                ("Anna", vec!["Anna"], vec![]),
                ("Ask Anna.", vec!["Anna", "Christmas"], vec!["Christmas"]),
                ("Bob", vec!["Bob"], vec![]),
                ("Buy a tree.", vec!["Christmas"], vec!["Christmas"]),
                ("Christmas", vec!["Christmas"], vec!["Christmas"]),
                ("Holidays", vec!["Holidays"], vec![]),
                (
                    "Rested, see 2026/12/25 and 2026/12/24",
                    vec![],
                    vec![journal]
                ),
                ("Saw anna", vec!["Anna"], vec![journal]),
                (
                    "Wrapped presents for xmas",
                    vec!["Christmas"],
                    vec![journal]
                ),
                ("Xmas", vec!["Christmas"], vec!["Christmas"]),
            ]
        );
    }
}
