//! Changes the references to a page that gets another title (R8, D-059).
//! Everything else in the text stays byte for byte as it is.

use std::ops::Range;

use crate::parse::{
    Form, Property, bullet, parse_property, property_refs, scan_line, scan_refs, split_names,
    strip_leading_ws, update_fence,
};
use crate::{page_file_stem, page_title_from_file_stem};

/// Longest file name on common file systems, less what goes around the title.
const MAX_FILE_STEM: usize = 240;

/// Why no page can have this title; `None` if one can.
pub fn title_problem(title: &str) -> Option<&'static str> {
    let stem = page_file_stem(title);
    if title.is_empty() {
        Some("the title is empty")
    } else if stem.len() > MAX_FILE_STEM {
        Some("the title is too long")
    } else if title.contains(char::is_control)
        || scan_refs(&format!("[[{title}]]")) != [title]
        || page_title_from_file_stem(&stem) != title
    {
        Some("a title can't have [[ or ]], ___ or line breaks in it")
    } else {
        None
    }
}

/// `text` with every reference for which `rename` has a new name changed to it.
/// `None` if there are none.
///
/// What counts as a reference is the same as for [`crate::parse::parse_page`].
/// Names in `alias::` stay: they say what this page is called.
pub fn rename_refs(text: &str, rename: impl Fn(&str) -> Option<String>) -> Option<String> {
    let mut changes: Vec<(Range<usize>, String)> = Vec::new();
    // As in `parse_page`: properties before the first bullet, then text.
    let mut header = true;
    let mut preamble = false;
    let mut indent_chars = 0;
    let mut fence = None;

    let mut start = 0;
    for full in text.split_inclusive('\n') {
        let line = full.strip_suffix('\n').unwrap_or(full);
        let line = line.strip_suffix('\r').unwrap_or(line);
        let mut rest = line;
        if fence.is_none()
            && let Some((indent, after)) = bullet(line)
        {
            (header, preamble) = (false, false);
            indent_chars = indent.chars().count();
            rest = after;
        } else if header {
            // The first line that is neither a property nor empty ends it.
            if parse_property(line).is_none() && !line.trim().is_empty() {
                (header, preamble) = (false, true);
            }
        } else if !preamble {
            rest = strip_leading_ws(line, indent_chars + 2);
        }
        let in_fence = fence.is_some();
        fence = update_fence(fence, rest);
        if !in_fence && fence.is_none() {
            // `rest` is the end of the line.
            let at = start + line.len() - rest.len();
            let property = if preamble { None } else { parse_property(rest) };
            line_changes(rest, property, &rename, |range, new| {
                changes.push((at + range.start..at + range.end, new));
            });
        }
        start += full.len();
    }
    if changes.is_empty() {
        return None;
    }
    let mut out = String::with_capacity(text.len());
    let mut kept = 0;
    for (range, new) in changes {
        out.push_str(&text[kept..range.start]);
        out.push_str(&new);
        kept = range.end;
    }
    out.push_str(&text[kept..]);
    Some(out)
}

fn line_changes(
    line: &str,
    property: Option<Property>,
    rename: &impl Fn(&str) -> Option<String>,
    mut change: impl FnMut(Range<usize>, String),
) {
    let key = property.map(|p| p.0.to_ascii_lowercase());
    match key.as_deref() {
        Some("alias") => {}
        Some("tags") => {
            let at = "tags::".len();
            for part in split_names(&line[at..]) {
                let text = &line[at..][part.clone()];
                let trimmed = text.trim();
                let names = property_refs(&Property("tags".into(), trimmed.into()));
                let Some(new) = names.first().and_then(|name| rename(name)) else {
                    continue;
                };
                let form = match trimmed.strip_prefix('#') {
                    Some(rest) if rest.starts_with("[[") => Form::TagLink,
                    Some(_) => Form::Tag,
                    None if trimmed.starts_with("[[") => Form::Link,
                    // A plain name, if it's still read as that one.
                    None if property_refs(&Property("tags".into(), new.clone())) == [&*new] => {
                        let start = at + part.start + text.len() - text.trim_start().len();
                        change(start..start + trimmed.len(), new);
                        continue;
                    }
                    None => Form::Link,
                };
                let start = at + part.start + text.len() - text.trim_start().len();
                change(start..start + trimmed.len(), written(&new, form));
            }
        }
        _ => {
            for r in scan_line(line) {
                if let Some(new) = rename(&r.name) {
                    change(r.range, written(&new, r.form));
                }
            }
        }
    }
}

/// A reference to `name`, as `form` if possible.
fn written(name: &str, form: Form) -> String {
    let tag = format!("#{name}");
    match form {
        Form::Tag if scan_refs(&tag) == [name] => tag,
        Form::Tag | Form::Link => format!("[[{name}]]"),
        Form::TagLink => format!("#[[{name}]]"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::parse_page;

    fn rename(text: &str, new: &str) -> Option<String> {
        rename_refs(text, |name| {
            (name.to_lowercase() == "old").then(|| new.to_owned())
        })
    }

    #[test]
    fn changes_each_kind_of_reference() {
        let text = "tags:: a, old ,#Old, [[Old]],#[[old]]\r\nx:: see [[Old]]\n\n- [[Old]] #old, (#Old.) #[[ Old ]] #older old\n  tags:: Old\n\t- `#old` \\#old \\[[Old]] é[[OLD]]";
        assert_eq!(
            rename(text, "New").unwrap(),
            "tags:: a, New ,#New, [[New]],#[[New]]\r\nx:: see [[New]]\n\n- [[New]] #New, (#New.) #[[New]] #older old\n  tags:: New\n\t- `#old` \\#old \\[[Old]] é[[New]]"
        );
        assert_eq!(
            rename(text, "New one, too").unwrap(),
            "tags:: a, [[New one, too]] ,[[New one, too]], [[New one, too]],#[[New one, too]]\r\nx:: see [[New one, too]]\n\n- [[New one, too]] [[New one, too]], ([[New one, too]].) #[[New one, too]] #older old\n  tags:: [[New one, too]]\n\t- `#old` \\#old \\[[Old]] é[[New one, too]]"
        );
        assert_eq!(
            rename("tags:: old", "Two words").unwrap(),
            "tags:: Two words"
        );
    }

    #[test]
    fn leaves_everything_else() {
        for text in [
            "",
            "alias:: Old\n\n- old\n",
            "```\n[[Old]]\n```\n",
            "- ```\n  [[Old]]\n  - #old\n",
            "- [[Older]] [[outer [[Old]] ]]\n",
        ] {
            assert_eq!(rename(text, "New"), None, "{text}");
        }
        // Text before the first bullet has no properties.
        let text = "Hello\ntags:: old #old\n- x";
        assert_eq!(rename(text, "New").unwrap(), "Hello\ntags:: old #New\n- x");
    }

    /// Renaming each reference in the parser's fixtures gives what the parser
    /// reads then, and changes nothing else that it reads.
    #[test]
    fn agrees_with_the_parser() {
        let dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/parse");
        let mut checked = 0;
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|e| e != "md") || path.ends_with("README.md") {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            let before = parse_page(&text);
            let properties = before.blocks.iter().flat_map(|b| &b.properties);
            let properties: Vec<_> = properties.chain(&before.page_properties).cloned().collect();
            let aliases = crate::parse::aliases(&properties);
            let all = before.blocks.iter().flat_map(|b| &b.refs);
            for old in all.chain(&before.page_refs) {
                if aliases.contains(old) {
                    continue;
                }
                for new in ["Zz", "Zz, new: name"] {
                    let same = |name: &str| name.to_lowercase() == old.to_lowercase();
                    let after = rename_refs(&text, |name| same(name).then(|| new.to_owned()));
                    let after = after.unwrap_or_else(|| text.clone());
                    let after = parse_page(&after);
                    let renamed = |refs: &[String]| -> Vec<String> {
                        let new = |r: &String| if same(r) { new.to_owned() } else { r.clone() };
                        refs.iter().map(new).collect()
                    };
                    assert_eq!(after.blocks.len(), before.blocks.len());
                    for (a, b) in after.blocks.iter().zip(&before.blocks) {
                        assert_eq!(a.refs, renamed(&b.refs), "{old} in {}", path.display());
                        assert_eq!((a.line, a.depth), (b.line, b.depth));
                    }
                    assert_eq!(after.page_refs, renamed(&before.page_refs));
                    checked += 1;
                }
            }
        }
        assert!(checked > 50, "{checked}");
    }

    #[test]
    fn some_titles_are_impossible() {
        for title in [
            "Plain", "a/b", "Q&A 100%", "été", "a [b] c", "x, y #z", "v1.2.",
        ] {
            assert_eq!(title_problem(title), None, "{title}");
        }
        let long = "x".repeat(300);
        for title in ["", "a]]b", "[[a", "a]", "a___b", "two\nlines", &long] {
            assert!(title_problem(title).is_some(), "{title}");
        }
    }
}
