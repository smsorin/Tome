//! Finds misspelt words in what was just written (D-061). The browser asks
//! when a block is left, corrects the obvious ones and marks the others.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use anyhow::Context;
use serde::{Deserialize, Serialize};
use spell::Speller;
use ts_rs::TS;

use crate::AppState;

/// The directory in the notes with more dictionaries: `X.dic` with `X.aff`
/// (Hunspell), and `X.json` (Plover).
const DIR: &str = "dictionaries";
/// The most words reported for a block. Each takes a few milliseconds.
const MAX_WORDS: usize = 50;
/// A word on this many other pages isn't a mistake.
const USED_ELSEWHERE: usize = 2;
/// From this many words on, one can tell that a text is in another language.
const MIN_WORDS: usize = 4;

/// Body of `POST /api/spelling`: a block, as it's edited.
#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct SpellingRequest {
    /// The page it's on.
    pub title: String,
    pub text: String,
}

/// A word that's probably misspelt.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct Misspelling {
    /// Where it is in the text, in UTF-16 units like positions in JavaScript.
    pub start: usize,
    pub end: usize,
    /// Best first; can be empty.
    pub suggestions: Vec<String>,
    /// It can be replaced by the first suggestion without asking.
    pub obvious: bool,
}

/// The built-in dictionaries, and those in the notes. Read when they're first
/// needed, and again when their files change.
#[derive(Default)]
pub struct Dictionaries(Mutex<Option<(Files, Arc<Speller>)>>);

/// The files, and when they were changed.
type Files = Vec<(PathBuf, Option<SystemTime>)>;

impl Dictionaries {
    fn get(&self, root: &Path) -> Arc<Speller> {
        let files = files(&root.join(DIR));
        let mut current = self.0.lock().expect("lock poisoned");
        match &*current {
            Some((read, speller)) if *read == files => speller.clone(),
            _ => {
                let speller = Arc::new(load(&files));
                *current = Some((files, speller.clone()));
                speller
            }
        }
    }
}

fn files(dir: &Path) -> Files {
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    let changed = |e: &std::fs::DirEntry| e.metadata().and_then(|m| m.modified()).ok();
    let mut files: Files = entries.map(|e| (e.path(), changed(&e))).collect();
    files.sort();
    files
}

/// One that can't be read is left out, and logged.
fn load(files: &Files) -> Speller {
    let mut speller = Speller::default();
    for (path, _) in files {
        let read = |path: &Path| {
            std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))
        };
        let added = match path.extension().and_then(|e| e.to_str()) {
            Some("dic") => read(&path.with_extension("aff"))
                .and_then(|aff| Ok(speller.add_hunspell(&aff, &read(path)?)?)),
            Some("json") => read(path).and_then(|json| Ok(speller.add_plover(&json)?)),
            _ => continue,
        };
        match added {
            Ok(()) => tracing::info!(path = %path.display(), "dictionary added"),
            Err(e) => tracing::warn!(path = %path.display(), "dictionary not used: {e:#}"),
        }
    }
    speller
}

impl AppState {
    /// The words in `text` that are probably misspelt; none if the spelling
    /// isn't checked.
    pub fn misspellings(&self, title: &str, text: &str) -> Vec<Misspelling> {
        let services = self.services();
        let Some(own) = &services.words else {
            return Vec::new();
        };
        let speller = self.dictionaries.get(self.graph.root());
        let words = graph::prose::words(text);
        let count = words.len();
        let mut found: Vec<_> = words
            .into_iter()
            .filter(|w| !own.contains(&text[w.range.clone()].to_lowercase()))
            .filter_map(|w| Some((speller.check(&text[w.range.clone()], w.starts)?, w.range)))
            .take(MAX_WORDS)
            .collect();
        // Mostly unknown words: another language, or too few to be sure.
        let foreign = found.len() * 2 > count;
        if found.is_empty() || (foreign && count >= MIN_WORDS) {
            return Vec::new();
        }

        let index = self.index();
        let names: HashSet<String> = index
            .pages()
            .flat_map(|p| std::iter::once(&p.summary.title).chain(&p.aliases))
            .flat_map(|name| words_in(name))
            .collect();
        let mut elsewhere: HashMap<String, usize> = found
            .iter()
            .map(|(_, range)| (text[range.clone()].to_lowercase(), 0))
            .collect();
        for page in index.pages().filter(|p| p.summary.title != title) {
            let texts = page.parsed.blocks.iter().map(|b| b.text.as_str());
            let on_page: HashSet<String> = texts.flat_map(words_in).collect();
            for (word, pages) in &mut elsewhere {
                *pages += usize::from(on_page.contains(word));
            }
        }
        found.retain(|(misspelt, range)| {
            let word = text[range.clone()].to_lowercase();
            !names.contains(&word) && (misspelt.obvious || elsewhere[&word] < USED_ELSEWHERE)
        });

        let position = |at: usize| text[..at].encode_utf16().count();
        let report = |(misspelt, range): (spell::Misspelt, std::ops::Range<usize>)| Misspelling {
            start: position(range.start),
            end: position(range.end),
            suggestions: misspelt.suggestions,
            obvious: misspelt.obvious && !foreign,
        };
        found.into_iter().map(report).collect()
    }
}

/// The words in `text`, in lowercase; in links and code too.
fn words_in(text: &str) -> impl Iterator<Item = String> {
    let words = text.split(|c: char| !(c.is_alphabetic() || c == '\'' || c == '’'));
    words.filter(|w| !w.is_empty()).map(str::to_lowercase)
}
