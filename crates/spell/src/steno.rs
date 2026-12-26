//! Raw steno: strokes that Plover doesn't know come out as they are, such as
//! `TKPWHRAD`. With a Plover dictionary, the entries with nearly the same
//! strokes give the words that were probably meant.

use std::collections::BTreeMap;

/// The keys, in the order they're written in. `-` stands before those of the
/// right hand if nothing in the middle was pressed.
const KEYS: &str = "#STKPWHRAO*-EUFRPBLGTSDZ";

/// Whether `word` can only be strokes. Short ones without a `*` or `-` may be
/// abbreviations.
pub fn is_raw(word: &str) -> bool {
    let letters = word.chars().filter(char::is_ascii_uppercase).count();
    let least = if word.contains(['*', '-']) { 2 } else { 4 };
    letters >= least && word.split('/').all(is_stroke)
}

fn is_stroke(stroke: &str) -> bool {
    let mut keys = KEYS.chars();
    !stroke.is_empty() && stroke.chars().all(|c| keys.any(|key| key == c))
}

#[derive(Default)]
pub struct Steno {
    /// Strokes to what they write.
    outlines: BTreeMap<String, String>,
}

impl Steno {
    pub fn add(&mut self, json: &str) -> Result<(), serde_json::Error> {
        let entries: BTreeMap<String, String> = serde_json::from_str(json)?;
        // Without commands, prefixes and suffixes, which are in braces.
        let words = entries.into_iter().filter(|(_, text)| !text.contains('{'));
        self.outlines.extend(words);
        Ok(())
    }

    /// What the strokes write, or else those with one key more, less or other.
    pub fn suggest(&self, raw: &str, max: usize) -> Vec<String> {
        if let Some(text) = self.outlines.get(raw) {
            return vec![text.clone()];
        }
        let mut out: Vec<String> = Vec::new();
        for (strokes, text) in &self.outlines {
            if out.len() < max && one_key_apart(strokes, raw) && !out.contains(text) {
                out.push(text.clone());
            }
        }
        out
    }
}

fn one_key_apart(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let same = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let (a, b) = (&a[same..], &b[same..]);
    a.get(1..) == Some(b) || b.get(1..) == Some(a) || (!a.is_empty() && a.get(1..) == b.get(1..))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_strokes() {
        for raw in ["TKPWHRAD", "H-L", "KA*T", "STROEBG/-S", "TPHO*T"] {
            assert!(is_raw(raw), "{raw}");
        }
        for other in [
            "", "/", "HTTP", "A/B", "A-", "KAT", "Hello", "TPHO/x", "ZEBRA",
        ] {
            assert!(!is_raw(other), "{other}");
        }
    }

    #[test]
    fn finds_the_nearest_strokes() {
        for (a, b, near) in [
            ("KAT", "KAT", false),
            ("KAT", "KAUT", true),
            ("KAUT", "KAT", true),
            ("KAT", "KOT", true),
            ("KAT", "KA", true),
            ("KAT", "KOTS", false),
            ("KAT", "TKAUT", false),
        ] {
            assert_eq!(one_key_apart(a, b), near, "{a} {b}");
        }
        let mut steno = Steno::default();
        let json = r#"{"KAT": "cat", "KAUT": "caught", "KAEGT": "{^ing}"}"#;
        steno.add(json).unwrap();
        assert_eq!(steno.suggest("KAT", 5), ["cat"]);
        assert_eq!(steno.suggest("KAET", 5), ["cat", "caught"]);
        assert_eq!(steno.suggest("KAET", 1), ["cat"]);
    }
}
