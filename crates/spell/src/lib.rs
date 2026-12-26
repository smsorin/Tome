//! Finds misspelt words, and which can be corrected without asking (D-061).
//! Pure: no files and no network. It knows words, not notes: what is prose,
//! and which names are known, is up to the caller.
//!
//! Dictionaries are Hunspell's, which exist for most languages. American
//! English is built in (`dictionaries/`, from SCOWL), and so is a list of
//! common English misspellings (`typos-dict`).

mod steno;

use std::sync::LazyLock;

use spellbook::Dictionary;
use unicase::UniCase;

/// The most suggestions for a word.
const MAX_SUGGESTIONS: usize = 5;

static ENGLISH: LazyLock<Dictionary> = LazyLock::new(|| {
    let aff = include_str!("../dictionaries/en_US.aff");
    let dic = include_str!("../dictionaries/en_US.dic");
    Dictionary::new(aff, dic).expect("tested")
});

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("not a Hunspell dictionary: {0}")]
    Hunspell(String),
    #[error("not a Plover dictionary: {0}")]
    Plover(#[from] serde_json::Error),
}

/// Knows American English, and what's added.
#[derive(Default)]
pub struct Speller {
    more: Vec<Dictionary>,
    steno: steno::Steno,
}

/// What to do about a word that's in no dictionary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Misspelt {
    /// Best first; can be empty.
    pub suggestions: Vec<String>,
    /// A common mistake for the first suggestion and nothing else, so it can
    /// be corrected without asking.
    pub obvious: bool,
}

impl Speller {
    /// Adds a Hunspell dictionary: the texts of its two files.
    pub fn add_hunspell(&mut self, aff: &str, dic: &str) -> Result<(), Error> {
        let dictionary = Dictionary::new(aff, dic).map_err(|e| Error::Hunspell(e.to_string()))?;
        self.more.push(dictionary);
        Ok(())
    }

    /// Adds a Plover dictionary (JSON, strokes to words), for suggestions for
    /// strokes that came out as they are.
    pub fn add_plover(&mut self, json: &str) -> Result<(), Error> {
        Ok(self.steno.add(json)?)
    }

    fn dictionaries(&self) -> impl Iterator<Item = &Dictionary> {
        std::iter::once(&*ENGLISH).chain(&self.more)
    }

    fn knows(&self, word: &str) -> bool {
        self.dictionaries().any(|d| d.check(word))
    }

    /// `february` as `February`.
    fn with_capital(&self, word: &str) -> String {
        let capital = capitalized(word);
        if !self.knows(word) && self.knows(&capital) {
            capital
        } else {
            word.to_owned()
        }
    }

    /// `None` if `word` is right, or looks like a name: it has a capital that
    /// isn't there because it `starts` a sentence. A first word is only
    /// reported if it's a common mistake.
    pub fn check(&self, word: &str, starts: bool) -> Option<Misspelt> {
        let plain = word.replace('’', "'");
        if self.knows(&plain) {
            return None;
        }
        if steno::is_raw(word) {
            return Some(Misspelt {
                suggestions: self.steno.suggest(word, MAX_SUGGESTIONS),
                obvious: false,
            });
        }
        let capital = plain.starts_with(char::is_uppercase);
        let capitals = plain.chars().filter(|c| c.is_uppercase()).count();
        if capitals > usize::from(capital && starts) || plain.chars().count() < 3 {
            return None;
        }
        let lower = plain.to_lowercase();
        let mut found: Vec<String> = match typos_dict::WORD.find(&UniCase::new(&lower)) {
            Some(words) => words.iter().map(|w| self.with_capital(w)).collect(),
            None => Vec::new(),
        };
        let obvious = found.len() == 1;
        if capital && !obvious {
            return None;
        }
        for dictionary in self.dictionaries() {
            let mut more = Vec::new();
            dictionary.suggest(&lower, &mut more);
            // `back-end` along with `back end` says the same twice.
            found.extend(more.into_iter().filter(|s| !s.contains('-')));
        }
        let mut suggestions = Vec::new();
        for suggestion in found {
            let suggestion = like(word, &suggestion);
            if !suggestions.contains(&suggestion) && suggestions.len() < MAX_SUGGESTIONS {
                suggestions.push(suggestion);
            }
        }
        Some(Misspelt {
            suggestions,
            obvious,
        })
    }
}

/// `suggestion` with the capital and the kind of apostrophe that `word` has.
fn like(word: &str, suggestion: &str) -> String {
    let suggestion = if word.starts_with(char::is_uppercase) {
        capitalized(suggestion)
    } else {
        suggestion.to_owned()
    };
    if word.contains('’') {
        suggestion.replace('\'', "’")
    } else {
        suggestion
    }
}

fn capitalized(word: &str) -> String {
    let mut chars = word.chars();
    let first = chars.next().into_iter().flat_map(char::to_uppercase);
    first.chain(chars).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(word: &str, starts: bool) -> Option<(Vec<String>, bool)> {
        let misspelt = Speller::default().check(word, starts)?;
        Some((misspelt.suggestions, misspelt.obvious))
    }

    #[test]
    fn corrects_common_mistakes_only() {
        for (word, fix) in [
            ("teh", "the"),
            ("definately", "definitely"),
            ("tommorow", "tomorrow"),
            ("adress", "address"),
            ("feburary", "February"),
        ] {
            let (suggestions, obvious) = check(word, false).unwrap();
            assert_eq!((suggestions[0].as_str(), obvious), (fix, true), "{word}");
            assert!(suggestions.len() <= MAX_SUGGESTIONS);
        }
        // Names of projects, and other words that mean what they say.
        for word in ["kubernetes", "traefik", "homelab", "backend", "postgres"] {
            assert!(!check(word, false).unwrap().1, "{word}");
        }
        let (suggestions, _) = check("colour", false).unwrap();
        assert_eq!(suggestions[0], "color", "American English");
        let (suggestions, _) = check("backend", false).unwrap();
        assert!(!suggestions.contains(&"back-end".into()));
    }

    #[test]
    fn leaves_right_words_and_names() {
        for word in ["the", "Tomorrow", "don't", "don’t", "NASA", "ok", "zz"] {
            assert_eq!(check(word, false), None, "{word}");
        }
        for word in ["Teh", "Traefik", "PostGres", "TRFK"] {
            assert_eq!(check(word, false), None, "{word}");
        }
        assert_eq!(check("Traefik", true), None, "may be a name");
        let (suggestions, obvious) = check("Teh", true).unwrap();
        assert_eq!((suggestions[0].as_str(), obvious), ("The", true));
    }

    #[test]
    fn keeps_the_kind_of_apostrophe() {
        assert_eq!(like("does’nt", "doesn't"), "doesn’t");
        assert_eq!(like("Doesnt", "doesn't"), "Doesn't");
    }

    #[test]
    fn dictionaries_can_be_added() {
        let mut speller = Speller::default();
        assert!(speller.check("fahrrad", false).is_some());
        speller.add_hunspell("SET UTF-8\n", "1\nfahrrad\n").unwrap();
        assert_eq!(speller.check("fahrrad", false), None);
        assert!(speller.add_hunspell("SET UTF-8\n", "words\n").is_err());
    }

    #[test]
    fn suggests_words_for_raw_steno() {
        let mut speller = Speller::default();
        let raw = |speller: &Speller| speller.check("TKPWHRAD", false).unwrap();
        assert_eq!(raw(&speller).suggestions, [""; 0]);
        let json = r#"{"TKPWHRAED": "glade", "TKPWHRA*D": "glad", "KAT": "cat"}"#;
        speller.add_plover(json).unwrap();
        assert_eq!(raw(&speller).suggestions, ["glad", "glade"]);
        assert!(!raw(&speller).obvious);
        let err = speller.add_plover("[]").unwrap_err().to_string();
        assert!(err.starts_with("not a Plover dictionary: "), "{err}");
    }
}
