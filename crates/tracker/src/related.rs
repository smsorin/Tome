//! Finds pages by meaning: those related to what's being typed (D-041), where
//! `#gifts` finds [[Christmas]], and those with a sentence close to a search
//! (D-046).
//!
//! Every passage of the notes (see [`graph::passages`]) is embedded once, in
//! the background, by the provider set in `.tracker`. The vectors are kept in
//! `.jj/tracker/embeddings.redb` and searched in memory.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use ai::{Embedder, Purpose};
use anyhow::Context;
use graph::passages::Titles;
use serde::Serialize;
use sha2::{Digest, Sha256};
use tokio::sync::Notify;
use tokio::time::Instant;
use ts_rs::TS;
use usearch::{Index, IndexOptions, MetricKind, ScalarKind};

use crate::AppState;
use crate::store::{Key, Store};

/// The most pages suggested while typing.
const MAX_PAGES: usize = 5;
/// The most pages found by a search.
const MAX_SIMILAR: usize = 10;
/// The most fragments shown while writing.
const MAX_FRAGMENTS: usize = 12;
/// How many passages to look at to find them: many can be about one page.
const MAX_PASSAGES: usize = 100;
/// Pages less similar than this aren't suggested (cosine similarity), unless
/// `.tracker` says otherwise.
/// TODO: a guess, to be tuned with `cargo run -p ai --example similarity`.
pub const MIN_SIMILARITY: f32 = 0.5;
/// Nobody waits longer than this for suggestions.
const QUERY_TIMEOUT: Duration = Duration::from_secs(3);
/// The same for a search, which has nothing else to show.
const SEARCH_TIMEOUT: Duration = Duration::from_secs(15);
/// Texts per request, so that progress is stored regularly.
const EMBED_BATCH: usize = 100;
const LOAD_BATCH: usize = 500;
/// Rough memory for a passage on top of its vector: links between vectors
/// (about 900 bytes, measured), keys, page titles and its text.
const OVERHEAD: u64 = 1400;
/// Quotas are usually per minute, so there's no point in waiting much longer.
const MAX_RETRY: Duration = Duration::from_secs(600);

pub struct Related {
    embedder: Box<dyn Embedder>,
    live: RwLock<Live>,
    changed: Notify,
    /// After an edit, wait until there was none for this long, so that
    /// half-typed sentences aren't embedded.
    pub quiet: Duration,
    /// Wait after a failure; doubled each time it fails again without getting
    /// anything done.
    pub retry: Duration,
    /// Pages less similar than this aren't suggested.
    pub min_similarity: f32,
    /// Bytes of memory that can still be used.
    pub free_memory: fn() -> u64,
    progress: Mutex<Progress>,
}

/// How far [`run`] is.
struct Progress {
    total: usize,
    state: EmbeddingsState,
    error: Option<String>,
    next_try: Option<Instant>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum EmbeddingsState {
    /// Embedding what's missing.
    Working,
    /// It failed, and is tried again later.
    Waiting,
    /// Everything is embedded.
    Ready,
    /// It can't work.
    Off,
}

/// For the settings page.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct EmbeddingsStatus {
    pub model: String,
    pub state: EmbeddingsState,
    /// Sentences that are embedded, out of `total`.
    pub done: usize,
    pub total: usize,
    pub error: Option<String>,
    /// Unix time.
    #[ts(type = "number | null")]
    pub next_try: Option<i64>,
}

/// The vectors in memory.
struct Live {
    vectors: Index,
    ids: HashMap<Key, u64>,
    passages: HashMap<u64, Passage>,
    next_id: u64,
}

#[derive(Debug, Clone)]
struct Passage {
    text: String,
    titles: Titles,
}

/// A page with a sentence close in meaning to a search.
#[derive(Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct SimilarPage {
    pub title: String,
    /// The closest sentence, as plain text. Can also be the page's name or alias.
    pub text: String,
}

#[derive(Debug, thiserror::Error)]
enum RefreshError {
    #[error("embeddings need {needed} MB of memory, and only {free} MB are free")]
    Memory { needed: u64, free: u64 },
    #[error(transparent)]
    Ai(#[from] ai::Error),
    #[error(transparent)]
    Other(#[from] anyhow::Error),
}

impl Live {
    fn new(dimensions: usize) -> anyhow::Result<Self> {
        let vectors = Index::new(&IndexOptions {
            dimensions,
            metric: MetricKind::Cos,
            quantization: ScalarKind::I8,
            // Half the default: loads faster, and still finds 99% of what
            // comparing with every vector would.
            expansion_add: 64,
            ..Default::default()
        })?;
        Ok(Self {
            vectors,
            ids: HashMap::new(),
            passages: HashMap::new(),
            next_id: 0,
        })
    }

    fn add(&mut self, key: Key, vector: &[i8], passage: Passage) -> anyhow::Result<()> {
        if self.vectors.size() == self.vectors.capacity() {
            self.vectors
                .reserve((self.vectors.capacity() * 2).max(1024))?;
        }
        let id = self.next_id;
        self.vectors.add(id, vector)?;
        self.next_id += 1;
        self.ids.insert(key, id);
        self.passages.insert(id, passage);
        Ok(())
    }

    /// Drops the passages that are gone, and updates what the others are about.
    fn sync(&mut self, wanted: &HashMap<Key, Passage>) -> anyhow::Result<()> {
        let gone: Vec<_> = self
            .ids
            .extract_if(|key, _| !wanted.contains_key(key))
            .collect();
        for (_, id) in gone {
            self.vectors.remove(id)?;
            self.passages.remove(&id);
        }
        for (key, id) in &self.ids {
            self.passages.insert(*id, wanted[key].clone());
        }
        Ok(())
    }

    /// The most similar pages, best first, each with its most similar passage.
    /// `titles` picks the pages that a passage counts for. Not the page `except`.
    fn search(
        &self,
        vector: &[i8],
        min: f32,
        titles: fn(&Titles) -> &BTreeSet<String>,
        except: &str,
    ) -> anyhow::Result<Vec<(SimilarPage, f32)>> {
        let mut found: Vec<(SimilarPage, f32)> = Vec::new();
        if self.passages.is_empty() {
            return Ok(found);
        }
        let counts = |id| {
            let passage = self.passages.get(&id);
            passage.is_some_and(|p| titles(&p.titles).iter().any(|t| t != except))
        };
        let matches = self.vectors.filtered_search(vector, MAX_PASSAGES, counts)?;
        for (id, distance) in matches.keys.iter().zip(&matches.distances) {
            let similarity = 1.0 - distance;
            if similarity < min {
                break;
            }
            let passage = &self.passages[id];
            for title in titles(&passage.titles) {
                if title != except && !found.iter().any(|(page, _)| page.title == *title) {
                    let (title, text) = (title.clone(), passage.text.clone());
                    found.push((SimilarPage { title, text }, similarity));
                }
            }
        }
        // In a fixed order also when equally similar.
        found.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.title.cmp(&b.0.title)));
        Ok(found)
    }
}

impl Related {
    pub fn new(embedder: Box<dyn Embedder>) -> anyhow::Result<Self> {
        let live = RwLock::new(Live::new(embedder.dimensions())?);
        Ok(Self {
            embedder,
            live,
            changed: Notify::new(),
            quiet: Duration::from_secs(60),
            retry: Duration::from_secs(60),
            min_similarity: MIN_SIMILARITY,
            free_memory,
            progress: Mutex::new(Progress {
                total: 0,
                state: EmbeddingsState::Working,
                error: None,
                next_try: None,
            }),
        })
    }

    pub fn status(&self) -> EmbeddingsStatus {
        let done = self.live.read().expect("lock poisoned").passages.len();
        let progress = self.progress.lock().expect("lock poisoned");
        EmbeddingsStatus {
            model: self.embedder.model().to_owned(),
            state: progress.state,
            done,
            total: progress.total,
            error: progress.error.clone(),
            next_try: progress.next_try.map(crate::unix_time),
        }
    }

    fn now(&self, state: EmbeddingsState, error: Option<String>, next_try: Option<Instant>) {
        let mut progress = self.progress.lock().expect("lock poisoned");
        progress.state = state;
        progress.error = error;
        progress.next_try = next_try;
    }

    /// Tells the background task that notes have changed.
    pub fn notes_changed(&self) {
        self.changed.notify_one();
    }

    /// Titles of the pages closest in meaning to `query`, best first, but not
    /// of the page called that. No journals.
    pub async fn search(&self, query: &str) -> anyhow::Result<Vec<String>> {
        let found = self.closest(query, QUERY_TIMEOUT, |t| &t.about, "").await?;
        let typed = query.trim().to_lowercase();
        let titles = found.into_iter().map(|page| page.title);
        Ok(titles
            .filter(|title| title.to_lowercase() != typed)
            .take(MAX_PAGES)
            .collect())
    }

    /// The pages and journals with the sentences closest in meaning to
    /// `query`, best first.
    pub async fn similar(&self, query: &str) -> anyhow::Result<Vec<SimilarPage>> {
        let mut found = self.closest(query, SEARCH_TIMEOUT, |t| &t.on, "").await?;
        found.truncate(MAX_SIMILAR);
        Ok(found)
    }

    /// The same for what's being written on page `except`, from other pages.
    pub async fn fragments(&self, text: &str, except: &str) -> anyhow::Result<Vec<SimilarPage>> {
        let found = self.closest(text, SEARCH_TIMEOUT, |t| &t.on, except);
        let mut found = found.await?;
        found.truncate(MAX_FRAGMENTS);
        Ok(found)
    }

    async fn closest(
        &self,
        query: &str,
        timeout: Duration,
        titles: fn(&Titles) -> &BTreeSet<String>,
        except: &str,
    ) -> anyhow::Result<Vec<SimilarPage>> {
        let query = query.trim();
        // Not worth a request while there's nothing to find.
        let empty = self.live.read().expect("lock poisoned").passages.is_empty();
        if query.is_empty() || empty {
            return Ok(Vec::new());
        }
        let texts = [query.to_owned()];
        let request = self.embedder.embed(&texts, Purpose::Query);
        let vectors = tokio::time::timeout(timeout, request)
            .await
            .context("the AI provider is too slow")??;
        let vector = quantize(vectors.first().context("no vector")?);
        let live = self.live.read().expect("lock poisoned");
        let found = live.search(&vector, self.min_similarity, titles, except)?;
        tracing::debug!(query, ?found, "related pages");
        Ok(found.into_iter().map(|(page, _)| page).collect())
    }

    /// Identifies a passage's vector. Another model makes another vector.
    fn key(&self, text: &str) -> Key {
        let model = self.embedder.model();
        let dimensions = self.embedder.dimensions();
        Sha256::digest(format!("{model}\0{dimensions}\0{text}")).into()
    }

    /// Brings the vectors in memory and in the store up to date with the
    /// notes. What was done before an error is kept, and sets `progress`.
    async fn refresh(
        self: &Arc<Self>,
        state: &AppState,
        store: &Arc<Store>,
        progress: &mut bool,
    ) -> Result<(), RefreshError> {
        let wanted: HashMap<Key, Passage> =
            graph::passages::passages(&state.index(), state.graph.config())
                .into_iter()
                .map(|(text, titles)| (self.key(&text), Passage { text, titles }))
                .collect();
        let wanted = Arc::new(wanted);
        self.progress.lock().expect("lock poisoned").total = wanted.len();
        let new: Vec<Key> = {
            let mut live = self.live.write().expect("lock poisoned");
            live.sync(&wanted)?;
            let new = wanted.keys().filter(|key| !live.ids.contains_key(*key));
            new.copied().collect()
        };

        let needed = new.len() as u64 * (self.embedder.dimensions() as u64 + OVERHEAD);
        let free = (self.free_memory)();
        // Leave as much again for everything else.
        if needed > free / 2 {
            let [needed, free] = [needed, free].map(|bytes| bytes >> 20);
            return Err(RefreshError::Memory { needed, free });
        }

        let mut missing = Vec::new();
        for keys in new.chunks(LOAD_BATCH) {
            let (this, store) = (self.clone(), store.clone());
            let (keys, wanted) = (keys.to_vec(), wanted.clone());
            let not_stored = blocking(move || {
                let stored = store.get(&keys, this.embedder.dimensions())?;
                let mut live = this.live.write().expect("lock poisoned");
                let mut not_stored = Vec::new();
                for (key, vector) in keys.into_iter().zip(stored) {
                    match vector {
                        Some(vector) => live.add(key, &vector, wanted[&key].clone())?,
                        None => not_stored.push(key),
                    }
                }
                Ok(not_stored)
            });
            missing.extend(not_stored.await?);
        }

        for keys in missing.chunks(EMBED_BATCH) {
            let texts: Vec<_> = keys.iter().map(|key| wanted[key].text.clone()).collect();
            let vectors = self.embedder.embed(&texts, Purpose::Document).await?;
            let vectors = vectors.iter().map(|v| quantize(v));
            let entries: Vec<_> = keys.iter().copied().zip(vectors).collect();
            let (this, store, wanted) = (self.clone(), store.clone(), wanted.clone());
            blocking(move || {
                store.put(&entries)?;
                let mut live = this.live.write().expect("lock poisoned");
                for (key, vector) in entries {
                    live.add(key, &vector, wanted[&key].clone())?;
                }
                Ok(())
            })
            .await?;
            *progress = true;
        }

        let store = store.clone();
        let keep: HashSet<Key> = wanted.keys().copied().collect();
        blocking(move || store.retain(&keep)).await?;
        tracing::info!(
            passages = wanted.len(),
            embedded = missing.len(),
            "related pages are up to date"
        );
        Ok(())
    }

    /// Returns once notes have changed and then been left alone for a while.
    async fn next_change(&self) {
        self.changed.notified().await;
        while tokio::time::timeout(self.quiet, self.changed.notified())
            .await
            .is_ok()
        {}
    }
}

/// How long to wait before trying again: twice as long after each failure in a
/// row, up to [`MAX_RETRY`].
struct Backoff(Duration);

impl Backoff {
    fn new(first: Duration) -> Self {
        Self(first)
    }

    /// `asked`: how long the provider wants us to wait, also if that's longer
    /// than [`MAX_RETRY`]: it would only refuse again before.
    fn next(&mut self, asked: Option<Duration>) -> Duration {
        let wait = self.0;
        self.0 = (wait * 2).min(MAX_RETRY);
        wait.max(asked.unwrap_or_default())
    }
}

/// Keeps the vectors up to date for as long as the server runs, also when
/// other settings replace what they're made with.
pub async fn run(state: Arc<AppState>) {
    // Opened once, as it can't be while an earlier task still has it open.
    let mut store = None;
    loop {
        let related = state.services().related.clone();
        if let (Some(related), None) = (&related, &store) {
            let root = state.repo.root().to_owned();
            match blocking(move || Store::open(&root)).await {
                Ok(opened) => store = Some(Arc::new(opened)),
                Err(e) => {
                    tracing::warn!("suggesting related pages is off: {e:#}");
                    related.now(EmbeddingsState::Off, Some(format!("{e:#}")), None);
                }
            }
        }
        let keep_up = async {
            if let (Some(related), Some(store)) = (&related, &store) {
                related.keep_up(&state, store).await;
            }
            std::future::pending::<()>().await;
        };
        tokio::select! {
            () = keep_up => {}
            () = state.services_changed.notified() => {}
        }
    }
}

impl Related {
    /// Trouble only means fewer suggestions, so it's logged, and shown on the
    /// settings page. Returns if it can't work.
    async fn keep_up(self: &Arc<Self>, state: &AppState, store: &Arc<Store>) {
        let mut backoff = Backoff::new(self.retry);
        loop {
            self.now(EmbeddingsState::Working, None, None);
            let mut progress = false;
            let result = self.refresh(state, store, &mut progress).await;
            if progress || result.is_ok() {
                backoff = Backoff::new(self.retry);
            }
            match result {
                Ok(()) => {
                    self.now(EmbeddingsState::Ready, None, None);
                    self.next_change().await;
                }
                // TODO: search the vectors on disk instead (usearch can `view` a
                // file without loading it).
                Err(e @ RefreshError::Memory { .. }) => {
                    if let Ok(empty) = Live::new(self.embedder.dimensions()) {
                        *self.live.write().expect("lock poisoned") = empty;
                    }
                    self.now(EmbeddingsState::Off, Some(e.to_string()), None);
                    return tracing::warn!("suggesting related pages is off: {e}");
                }
                Err(e) => {
                    let asked = match &e {
                        RefreshError::Ai(ai::Error::RateLimited { retry_after, .. }) => {
                            *retry_after
                        }
                        _ => None,
                    };
                    let wait = backoff.next(asked);
                    let next_try = Some(Instant::now() + wait);
                    self.now(EmbeddingsState::Waiting, Some(format!("{e:#}")), next_try);
                    tracing::warn!("embedding notes failed, next try in {wait:?}: {e:#}");
                    tokio::time::sleep(wait).await;
                }
            }
        }
    }
}

/// Runs disk or CPU work without holding up requests.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> anyhow::Result<T> + Send + 'static,
) -> anyhow::Result<T> {
    tokio::task::spawn_blocking(work).await?
}

/// One byte per number. The largest becomes ±127: only the direction of a
/// vector matters, not its length, and this keeps the most precision.
fn quantize(vector: &[f32]) -> Vec<i8> {
    let max = vector.iter().fold(f32::MIN_POSITIVE, |m, x| m.max(x.abs()));
    vector
        .iter()
        .map(|x| (x / max * 127.0).round() as i8)
        .collect()
}

/// What the system, or the container, has left. Assumes plenty where that
/// can't be found out.
fn free_memory() -> u64 {
    sysinfo::System::new().map_or(u64::MAX, |mut system| {
        system.refresh_memory();
        let container = system.cgroup_limits().map_or(u64::MAX, |c| c.free_memory);
        system.available_memory().min(container)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_longer_after_each_failure_up_to_ten_minutes() {
        let mut backoff = Backoff::new(Duration::from_secs(60));
        let waits = [(); 7].map(|()| backoff.next(None).as_secs());
        assert_eq!(waits, [60, 120, 240, 480, 600, 600, 600]);
        // What the provider asks for counts if it's longer.
        let mut backoff = Backoff::new(Duration::from_secs(60));
        let asked = |s| Some(Duration::from_secs(s));
        assert_eq!(backoff.next(asked(51)).as_secs(), 60);
        assert_eq!(backoff.next(asked(3000)).as_secs(), 3000);
        assert_eq!(backoff.next(None).as_secs(), 240);
    }

    #[test]
    fn quantizing_keeps_the_direction() {
        assert_eq!(quantize(&[0.02, -0.04, 0.0]), [64, -127, 0]);
        assert_eq!(quantize(&[0.0, 0.0]), [0, 0]);
    }

    #[test]
    fn knows_the_free_memory() {
        assert!(free_memory() > 0);
    }

    fn passage(text: &str, about: &[&str], on: &[&str]) -> Passage {
        let set = |titles: &[&str]| titles.iter().map(|t| t.to_string()).collect();
        let titles = Titles {
            about: set(about),
            on: set(on),
        };
        let text = text.into();
        Passage { text, titles }
    }

    #[test]
    fn finds_pages_by_their_best_passage() {
        let mut live = Live::new(2).unwrap();
        assert_eq!(live.search(&[127, 0], 0.5, |t| &t.about, "").unwrap(), []);
        live.add([1; 32], &[127, 0], passage("a", &["Best"], &["Journal"]))
            .unwrap();
        live.add([2; 32], &[127, 60], passage("b", &["Best", "Good"], &[]))
            .unwrap();
        live.add([3; 32], &[0, 127], passage("c", &["Unrelated"], &["Best"]))
            .unwrap();
        let find = |live: &Live, min, titles: fn(&Titles) -> &BTreeSet<String>| -> Vec<String> {
            let found = live.search(&[127, 0], min, titles, "").unwrap();
            let pages = found.into_iter().map(|(page, _)| page);
            pages.map(|p| format!("{}: {}", p.title, p.text)).collect()
        };
        assert_eq!(find(&live, 0.5, |t| &t.about), ["Best: a", "Good: b"]);
        assert_eq!(find(&live, 0.95, |t| &t.about), ["Best: a"]);
        assert_eq!(
            find(&live, 0.0, |t| &t.about),
            ["Best: a", "Good: b", "Unrelated: c"]
        );
        assert_eq!(find(&live, 0.0, |t| &t.on), ["Journal: a", "Best: c"]);

        let renamed = passage("b", &["Renamed"], &[]);
        live.sync(&HashMap::from([([2; 32], renamed)])).unwrap();
        assert_eq!(find(&live, 0.5, |t| &t.about), ["Renamed: b"]);
        assert_eq!(live.vectors.size(), 1);
    }

    #[test]
    fn grows_and_is_not_crowded_out_by_journals() {
        const SIZE: usize = 32;
        let mut live = Live::new(SIZE).unwrap();
        let mut random = 1_u32;
        let mut noise = |max: u32| {
            random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            ((random >> 16) % (2 * max + 1)) as i8 - max as i8
        };
        for i in 0..1500_u32 {
            let mut key = [0; 32];
            key[..4].copy_from_slice(&i.to_le_bytes());
            // The closest are all on journals only.
            let page = format!("Page {i}");
            let (about, spread): (&[&str], u32) = if i % 15 > 0 {
                (&[], 20)
            } else {
                (&[&page], 40)
            };
            let vector: Vec<i8> = (0..SIZE).map(|_| 60 + noise(spread)).collect();
            live.add(key, &vector, passage("x", about, &["Journal"]))
                .unwrap();
        }
        let query = [60; SIZE];
        let journals = live.search(&query, 0.5, |t| &t.on, "").unwrap();
        assert_eq!(journals.len(), 1);
        let found = live.search(&query, 0.5, |t| &t.about, "").unwrap();
        assert!(found.len() > 90, "{} of 100", found.len());
    }
}
