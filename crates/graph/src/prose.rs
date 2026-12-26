//! The words of a text that are prose (D-061): not code, links, references,
//! addresses, properties or file names.

use std::ops::Range;

use pulldown_cmark::{Event, Parser, Tag, TagEnd};

use crate::parse::{parse_property, scan_line, update_fence};
use crate::passages::MARKERS;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Word {
    /// Where it is, in bytes.
    pub range: Range<usize>,
    /// It's the first one of a sentence.
    pub starts: bool,
}

/// The words in `text`, a block as it's edited: without its bullet, but with
/// its properties.
pub fn words(text: &str) -> Vec<Word> {
    let kept = kept(text);
    let mut found = Vec::new();
    for chunk in kept.split_whitespace() {
        // Steno that Plover didn't know (`KA*T/-S`) stays in one piece.
        let steno = chunk.trim_matches(|c: char| !c.is_alphanumeric() && !is_steno(c));
        let whole = steno.contains(['*', '/', '-']) && steno.contains(char::is_uppercase);
        if whole && steno.chars().all(is_steno) {
            found.push(steno);
            continue;
        }
        let chunk = chunk.trim_matches(|c: char| !c.is_alphanumeric());
        if chunk.contains(|c: char| !is_part(c) && !"-—–,;()\"…".contains(c)) {
            continue; // `file.txt`, `a/b`, `x86`, `me@host`, `key=value`
        }
        let words = chunk.split(|c| !is_part(c));
        found.extend(words.map(|w| w.trim_matches(['\'', '’'])));
    }
    found.retain(|word| !word.is_empty());
    let place = |word: &str| {
        let start = word.as_ptr() as usize - kept.as_ptr() as usize;
        Word {
            range: start..start + word.len(),
            starts: starts_sentence(&text[..start]),
        }
    };
    found.into_iter().map(place).collect()
}

fn is_part(c: char) -> bool {
    c.is_alphabetic() || c == '\'' || c == '’'
}

fn is_steno(c: char) -> bool {
    c.is_ascii_uppercase() || "#*/-".contains(c)
}

fn starts_sentence(before: &str) -> bool {
    let line = before.rsplit('\n').next().expect("split gives a part");
    let line = line.trim_end_matches(|c: char| c.is_whitespace() || "*_~(\"'[>#".contains(c));
    line.is_empty() || line.ends_with(['.', '!', '?', ':']) || MARKERS.contains(&line)
}

/// `text`, with spaces over everything that isn't prose.
fn kept(text: &str) -> String {
    let mut bytes = text.as_bytes().to_vec();
    let mut fence = None;
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let content = line.trim_end_matches(['\r', '\n']);
        if fence.is_none() && parse_property(content).is_some() {
            bytes[at..at + content.len()].fill(b' ');
        }
        fence = update_fence(fence, content);
        for reference in scan_line(content) {
            bytes[at + reference.range.start..at + reference.range.end].fill(b' ');
        }
        at += line.len();
    }
    let text = String::from_utf8(bytes).expect("whole characters were replaced");

    let mut out = vec![b' '; text.len()];
    let mut code = false;
    for (event, range) in Parser::new(&text).into_offset_iter() {
        match event {
            Event::Start(Tag::CodeBlock(_)) => code = true,
            Event::End(TagEnd::CodeBlock) => code = false,
            // Not the same: `&amp;` and the like.
            Event::Text(t) if !code && *t == text[range.clone()] => {
                out[range].copy_from_slice(t.as_bytes());
            }
            _ => {}
        }
    }
    String::from_utf8(out).expect("whole characters were copied")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(text: &str) -> Vec<&str> {
        words(text).into_iter().map(|w| &text[w.range]).collect()
    }

    #[test]
    fn only_prose() {
        let cases: &[(&str, &[&str])] = &[
            ("Hello, big (small) one!", &["Hello", "big", "small", "one"]),
            (
                "don't it’s 'quoted' dogs'",
                &["don't", "it’s", "quoted", "dogs"],
            ),
            (
                "well-known, été\u{a0}naïve",
                &["well", "known", "été", "naïve"],
            ),
            (
                "a **bold** and _soft_ word",
                &["a", "bold", "and", "soft", "word"],
            ),
            ("see [[Some Page]], #tag and #[[Other]]", &["see", "and"]),
            ("run `teh code` now", &["run", "now"]),
            ("```\nteh code\n```\nafter", &["after"]),
            (
                "[text](https://example.com/teh) https://example.com",
                &["text"],
            ),
            ("file.txt a/b x86 me@host k=v end - 12", &["end"]),
            ("text\r\nowner:: Bobb\r\nmore", &["text", "more"]),
            ("a <b>tag</b> &amp; x", &["a", "tag", "x"]),
            ("", &[]),
        ];
        for (text, expected) in cases {
            assert_eq!(&found(text), expected, "{text}");
        }
    }

    #[test]
    fn raw_steno_stays_whole() {
        let text = "the KA*T/-S sat, TKPWHRAD.";
        assert_eq!(found(text), ["the", "KA*T/-S", "sat", "TKPWHRAD"]);
        assert_eq!(found("**BOLD** (-FPLT)"), ["BOLD", "-FPLT"]);
    }

    #[test]
    fn knows_where_sentences_start() {
        let starts = |text: &str| -> Vec<String> {
            let first = words(text).into_iter().filter(|w| w.starts);
            first.map(|w| text[w.range].to_owned()).collect()
        };
        let text = "One two. Three? **Four** five\nSix";
        assert_eq!(starts(text), ["One", "Three", "Four", "Six"]);
        assert_eq!(starts("TODO Call Bob"), ["TODO", "Call"]);
    }
}
