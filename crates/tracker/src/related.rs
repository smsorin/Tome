//! Pages related to what's being typed, by meaning (D-041): `#gifts` finds
//! [[Christmas]].
//!
//! Every passage of the notes (see [`graph::passages`]) is embedded once, in
//! the background, by the provider set in `.tracker`. The vectors are kept in
//! `.jj/tracker/embeddings.redb` and searched in memory.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::{Arc, RwLock};
use std::time::Duration;

use ai::{Embedder, Purpose};
use anyhow::Context;
use sha2::{Digest, Sha256};
use tokio::sync::Notify;
use usearch::{Index, IndexOptions, MetricKind, ScalarKind};

use crate::AppState;
use crate::store::{Key, Store};

/// The most pages suggested.
const MAX_PAGES: usize = 5;
/// How many passages to look at to find them: many can be about one page.
const MAX_PASSAGES: usize = 100;
/// Pages less similar than this aren't suggested (cosine similarity), unless
/// `.tracker` says otherwise.
/// TODO: a guess, to be tuned with `cargo run -p ai --example similarity`.
pub const MIN_SIMILARITY: f32 = 0.5;
/// Nobody waits longer than this for suggestions.
const QUERY_TIMEOUT: Duration = Duration::from_secs(3);
/// Texts per request, so that progress is stored regularly.
const EMBED_BATCH: usize = 100;
const LOAD_BATCH: usize = 500;
/// Rough memory for a passage on top of its vector: links between vectors
/// (about 900 bytes, measured), keys and page titles.
const OVERHEAD: u64 = 1200;
const MAX_RETRY: Duration = Duration::from_secs(3600);

pub struct Related {
    embedder: Box<dyn Embedder>,
    live: RwLock<Live>,
    changed: Notify,
    /// After an edit, wait until there was none for this long, so that
    /// half-typed sentences aren't embedded.
    pub quiet: Duration,
    /// Wait after a failure; doubled each time it fails again.
    pub retry: Duration,
    /// Pages less similar than this aren't suggested.
    pub min_similarity: f32,
    /// Bytes of memory that can still be used.
    pub free_memory: fn() -> u64,
}

/// The vectors in memory.
struct Live {
    vectors: Index,
    ids: HashMap<Key, u64>,
    pages: HashMap<u64, BTreeSet<String>>,
    next_id: u64,
}

/// A passage to have in memory.
struct Wanted {
    text: String,
    pages: BTreeSet<String>,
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
            pages: HashMap::new(),
            next_id: 0,
        })
    }

    fn add(&mut self, key: Key, vector: &[i8], pages: BTreeSet<String>) -> anyhow::Result<()> {
        if self.vectors.size() == self.vectors.capacity() {
            self.vectors
                .reserve((self.vectors.capacity() * 2).max(1024))?;
        }
        let id = self.next_id;
        self.vectors.add(id, vector)?;
        self.next_id += 1;
        self.ids.insert(key, id);
        self.pages.insert(id, pages);
        Ok(())
    }

    /// Drops the passages that are gone, and updates what the others are about.
    fn sync(&mut self, wanted: &HashMap<Key, Wanted>) -> anyhow::Result<()> {
        let gone: Vec<_> = self
            .ids
            .extract_if(|key, _| !wanted.contains_key(key))
            .collect();
        for (_, id) in gone {
            self.vectors.remove(id)?;
            self.pages.remove(&id);
        }
        for (key, id) in &self.ids {
            self.pages.insert(*id, wanted[key].pages.clone());
        }
        Ok(())
    }

    /// The most similar pages, best first. A page is as similar as its most
    /// similar passage.
    fn search(&self, query: &str, vector: &[i8], min: f32) -> anyhow::Result<Vec<(String, f32)>> {
        let mut found: Vec<(String, f32)> = Vec::new();
        if self.pages.is_empty() {
            return Ok(found);
        }
        let matches = self.vectors.search(vector, MAX_PASSAGES)?;
        for (id, distance) in matches.keys.iter().zip(&matches.distances) {
            let similarity = 1.0 - distance;
            if similarity < min {
                break;
            }
            for page in &self.pages[id] {
                let known = found.iter().any(|(p, _)| p == page);
                if !known && page.to_lowercase() != query.to_lowercase() {
                    found.push((page.clone(), similarity));
                }
            }
        }
        // In a fixed order also when equally similar.
        found.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        found.truncate(MAX_PAGES);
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
        })
    }

    /// Tells the background task that notes have changed.
    pub fn notes_changed(&self) {
        self.changed.notify_one();
    }

    /// Titles of the pages closest in meaning to `query`, best first.
    pub async fn search(&self, query: &str) -> anyhow::Result<Vec<String>> {
        let query = query.trim();
        // Not worth a request while there's nothing to find.
        let empty = self.live.read().expect("lock poisoned").pages.is_empty();
        if query.is_empty() || empty {
            return Ok(Vec::new());
        }
        let texts = [query.to_owned()];
        let request = self.embedder.embed(&texts, Purpose::Query);
        let vectors = tokio::time::timeout(QUERY_TIMEOUT, request)
            .await
            .context("the AI provider is too slow")??;
        let vector = quantize(vectors.first().context("no vector")?);
        let live = self.live.read().expect("lock poisoned");
        let found = live.search(query, &vector, self.min_similarity)?;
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
    /// notes. What was done before an error is kept.
    async fn refresh(
        self: &Arc<Self>,
        state: &AppState,
        store: &Arc<Store>,
    ) -> Result<(), RefreshError> {
        let wanted: HashMap<Key, Wanted> =
            graph::passages::passages(&state.index(), state.graph.config())
                .into_iter()
                .map(|(text, pages)| (self.key(&text), Wanted { text, pages }))
                .collect();
        let wanted = Arc::new(wanted);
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
                        Some(vector) => live.add(key, &vector, wanted[&key].pages.clone())?,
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
                    live.add(key, &vector, wanted[&key].pages.clone())?;
                }
                Ok(())
            })
            .await?;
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

/// Keeps the vectors up to date for as long as the server runs. Trouble only
/// means fewer suggestions, so it's logged and nothing more.
pub async fn run(state: Arc<AppState>, related: Arc<Related>) {
    let root = state.repo.root().to_owned();
    let store = match blocking(move || Store::open(&root)).await {
        Ok(store) => Arc::new(store),
        Err(e) => return tracing::warn!("suggesting related pages is off: {e:#}"),
    };
    let mut retry = related.retry;
    loop {
        match related.refresh(&state, &store).await {
            Ok(()) => {
                retry = related.retry;
                related.next_change().await;
            }
            // TODO: search the vectors on disk instead (usearch can `view` a
            // file without loading it).
            Err(e @ RefreshError::Memory { .. }) => {
                if let Ok(empty) = Live::new(related.embedder.dimensions()) {
                    *related.live.write().expect("lock poisoned") = empty;
                }
                return tracing::warn!("suggesting related pages is off: {e}");
            }
            Err(e) => {
                let wait = match &e {
                    RefreshError::Ai(ai::Error::RateLimited {
                        retry_after: Some(t),
                        ..
                    }) => retry.max(*t),
                    _ => retry,
                };
                tracing::warn!("embedding notes failed, next try in {wait:?}: {e:#}");
                tokio::time::sleep(wait).await;
                retry = (retry * 2).min(MAX_RETRY);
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
    fn quantizing_keeps_the_direction() {
        assert_eq!(quantize(&[0.02, -0.04, 0.0]), [64, -127, 0]);
        assert_eq!(quantize(&[0.0, 0.0]), [0, 0]);
    }

    #[test]
    fn knows_the_free_memory() {
        assert!(free_memory() > 0);
    }

    #[test]
    fn finds_pages_by_their_best_passage() {
        let mut live = Live::new(2).unwrap();
        assert_eq!(live.search("q", &[127, 0], 0.5).unwrap(), []);
        let pages = |titles: &[&str]| titles.iter().map(|t| t.to_string()).collect();
        live.add([1; 32], &[127, 0], pages(&["Best", "Query"]))
            .unwrap();
        live.add([2; 32], &[127, 60], pages(&["Best", "Good"]))
            .unwrap();
        live.add([3; 32], &[0, 127], pages(&["Unrelated"])).unwrap();
        let titles = |live: &Live, min: f32| -> Vec<String> {
            let found = live.search("query", &[127, 0], min).unwrap();
            found.into_iter().map(|(title, _)| title).collect()
        };
        // Not the page that's being typed itself.
        assert_eq!(titles(&live, 0.5), ["Best", "Good"]);
        assert_eq!(titles(&live, 0.95), ["Best"]);
        assert_eq!(titles(&live, 0.0), ["Best", "Good", "Unrelated"]);

        let text = String::new();
        let renamed = Wanted {
            text,
            pages: pages(&["Renamed"]),
        };
        live.sync(&HashMap::from([([2; 32], renamed)])).unwrap();
        assert_eq!(titles(&live, 0.5), ["Renamed"]);
        assert_eq!(live.vectors.size(), 1);
    }

    #[test]
    fn grows_and_limits_the_suggestions() {
        let mut live = Live::new(2).unwrap();
        for i in 0..1500_u32 {
            let mut key = [0; 32];
            key[..4].copy_from_slice(&i.to_le_bytes());
            let page = BTreeSet::from([format!("Page {}", i % 50)]);
            live.add(key, &[127, (i % 100) as i8], page).unwrap();
        }
        assert_eq!(live.search("q", &[127, 0], 0.5).unwrap().len(), MAX_PAGES);
    }
}
