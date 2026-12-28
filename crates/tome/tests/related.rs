//! Related pages, end to end but for the provider: a fake one that knows
//! what a few words mean.

mod common;

use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ai::{Embedder, Purpose};
use axum::body::Body;
use axum::http::Request;
use http_body_util::BodyExt;
use tokio::task::JoinHandle;
use tome::AppState;
use tome::config::Services;
use tome::related::{self, EmbeddingsState, EmbeddingsStatus, Related};
use tower::ServiceExt;

/// Numbers in a vector that tell the texts about none of these apart. Real ones
/// differ too, and the index can lose track of the vectors around a large group
/// of identical ones.
const NOISE: usize = 16;

const TOPICS: [&[&str]; 3] = [
    &["zoo", "giraffe", "elephant"],
    &["bike", "tyre", "wheels"],
    &["xyzzy"],
];

/// What was sent to the provider, and whether it's down.
#[derive(Clone, Default)]
struct Provider {
    sent: Arc<Mutex<Vec<String>>>,
    down: Arc<AtomicBool>,
    /// Refuses every other request, like a quota that one request uses up.
    quota: Arc<AtomicBool>,
}

#[async_trait::async_trait]
impl Embedder for Provider {
    fn model(&self) -> &str {
        "fake"
    }
    fn dimensions(&self) -> usize {
        TOPICS.len() + 1 + NOISE
    }
    async fn embed(&self, texts: &[String], purpose: Purpose) -> ai::Result<Vec<Vec<f32>>> {
        let quota = self.quota.load(Ordering::SeqCst);
        let refused = if quota {
            self.down.fetch_xor(true, Ordering::SeqCst)
        } else {
            self.down.load(Ordering::SeqCst)
        };
        if refused {
            return Err(ai::Error::RateLimited {
                message: "down".into(),
                retry_after: Some(Duration::from_millis(1)),
            });
        }
        if purpose == Purpose::Document {
            self.sent.lock().unwrap().extend_from_slice(texts);
        }
        let vector = |text: &String| {
            let text = text.to_lowercase();
            let mut v: Vec<f32> = TOPICS
                .iter()
                .map(|words| words.iter().any(|w| text.contains(w)) as u8 as f32)
                .collect();
            let unrelated = !v.contains(&1.0);
            v.push(unrelated as u8 as f32);
            let mut hash = DefaultHasher::new();
            text.hash(&mut hash);
            let bits = if unrelated { hash.finish() } else { 0 };
            v.extend((0..NOISE).map(|i| (bits >> (4 * i) & 15) as f32 / 150.0));
            v
        };
        Ok(texts.iter().map(vector).collect())
    }
}

struct Server {
    app: axum::Router,
    state: Arc<AppState>,
    task: JoinHandle<()>,
}

fn start(dir: &std::path::Path, provider: &Provider, free_memory: fn() -> u64) -> Server {
    let mut related = Related::new(Box::new(provider.clone())).unwrap();
    related.quiet = Duration::from_millis(50);
    related.retry = Duration::from_millis(10);
    related.free_memory = free_memory;
    let related = Arc::new(related);
    let state = Arc::new(AppState::open(dir).unwrap());
    state.set_services(Services {
        related: Some(related),
        ..Default::default()
    });
    let task = tokio::spawn(related::run(state.clone()));
    Server {
        app: tome::router(state.clone()),
        state,
        task,
    }
}

const PLENTY: fn() -> u64 = || 1 << 30;

impl Server {
    async fn send(&self, request: Request<Body>) -> serde_json::Value {
        let response = self.app.clone().oneshot(request).await.unwrap();
        assert!(response.status().is_success(), "{}", response.status());
        let body = response.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&body).unwrap()
    }

    async fn related(&self, q: &str) -> Vec<String> {
        let request = Request::get(format!("/api/related?q={q}")).body(Body::empty());
        serde_json::from_value(self.send(request.unwrap()).await).unwrap()
    }

    /// Waits until `q` finds exactly `expected`.
    async fn wait_for(&self, q: &str, expected: &[&str]) {
        let mut found = Vec::new();
        for _ in 0..500 {
            found = self.related(q).await;
            if found == expected {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("{q}: found {found:?} instead of {expected:?}");
    }

    /// Waits until the embeddings are in this state.
    async fn wait_until(&self, expected: EmbeddingsState) -> EmbeddingsStatus {
        for _ in 0..1000 {
            let status = self.state.status().unwrap().embeddings.unwrap();
            if status.state == expected {
                return status;
            }
            tokio::time::sleep(Duration::from_millis(3)).await;
        }
        panic!("not {expected:?}");
    }

    async fn save(&self, title: &str, content: &str) {
        let uri = format!("/api/pages/{title}");
        let get = Request::get(&uri).body(Body::empty()).unwrap();
        let version = self.send(get).await["version"].clone();
        let body = serde_json::json!({"content": content, "base_version": version});
        let put = Request::put(&uri)
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()));
        self.send(put.unwrap()).await;
    }

    async fn stop(self) {
        self.task.abort();
        let _ = self.task.await;
    }
}

fn notes() -> tempfile::TempDir {
    let dir = common::fixture_repo();
    std::fs::write(dir.path().join("pages/Zoo.md"), "- `xyzzy`\n").unwrap();
    dir
}

#[tokio::test]
async fn finds_related_pages_and_follows_edits() {
    let dir = notes();
    let provider = Provider::default();
    let server = start(dir.path(), &provider, PLENTY);
    server.wait_for("giraffe", &["Zoo"]).await;
    server.wait_for("tyre", &["Fix bike"]).await;
    assert_eq!(server.related("").await, [""; 0]);
    assert_eq!(server.related("xyzzy").await, [""; 0], "code isn't sent");

    // By a sentence elsewhere that links to it.
    server.save("Notes", "- Bought elephants for #Anna\n").await;
    server.wait_for("giraffe", &["Anna", "Notes", "Zoo"]).await;
    server.save("Notes", "- Nothing\n").await;
    server.wait_for("giraffe", &["Zoo"]).await;

    // By its name alone, linked to in a property and without a page.
    server
        .save("Notes", "tags:: elephants\n\n- Nothing\n")
        .await;
    server.wait_for("giraffe", &["Zoo", "elephants"]).await;
    server.stop().await;
}

#[tokio::test]
async fn searches_by_meaning_in_pages_and_journals() {
    let dir = notes();
    std::fs::write(
        dir.path().join("journals/2026_12_01.md"),
        "- Fed an **elephant** for #Anna\n- Rested\n",
    )
    .unwrap();
    let provider = Provider::default();
    let server = start(dir.path(), &provider, PLENTY);
    server.wait_for("giraffe", &["Anna", "Zoo"]).await;
    let similar = async |q: &str| {
        let request = Request::get(format!("/api/similar?q={q}")).body(Body::empty());
        let request = request.unwrap();
        server.app.clone().oneshot(request).await.unwrap()
    };
    let json = async |response: axum::response::Response| -> serde_json::Value {
        let body = response.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&body).unwrap()
    };
    // Where it's written, not the pages it links to.
    let expected = serde_json::json!([
        {"title": "2026/12/01", "text": "Fed an elephant for Anna"},
        {"title": "Zoo", "text": "Zoo"},
    ]);
    assert_eq!(json(similar("giraffe").await).await, expected);
    // Also a page that's called just that.
    assert_eq!(json(similar("zoo").await).await, expected);

    // Unlike the suggestions, it says when it fails.
    provider.down.store(true, Ordering::SeqCst);
    let response = similar("giraffe").await;
    assert_eq!(response.status(), 500);
    let error = json(response).await["error"].to_string();
    assert!(error.contains("rate limit"), "{error}");
    server.stop().await;
}

/// Answers with what it's told to, and remembers the question.
#[derive(Clone, Default)]
struct Ranking {
    answer: String,
    asked: Arc<Mutex<Vec<ai::Question>>>,
}

#[async_trait::async_trait]
impl ai::Assistant for Ranking {
    async fn ask(&self, question: &ai::Question) -> ai::Result<ai::Answer> {
        self.asked.lock().unwrap().push(question.clone());
        Ok(ai::Answer {
            text: self.answer.clone(),
            truncated: false,
            model: "fake".into(),
            usage: ai::Usage::default(),
        })
    }
}

#[tokio::test]
async fn finds_and_ranks_fragments_of_other_pages() {
    let dir = notes();
    let journal = "- Trip\n\t- Fed an **elephant**. It was #fun\n";
    std::fs::write(dir.path().join("journals/2026_12_01.md"), journal).unwrap();
    std::fs::write(dir.path().join("pages/Here.md"), "- The giraffe\n").unwrap();
    let server = start(dir.path(), &Provider::default(), PLENTY);
    server.wait_for("giraffe", &["Here", "Zoo"]).await;
    let post = async |path: &str, body: serde_json::Value| {
        let request = Request::post(path)
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()));
        let response = server.app.clone().oneshot(request.unwrap()).await.unwrap();
        let status = response.status().as_u16();
        let body = response.into_body().collect().await.unwrap().to_bytes();
        (
            status,
            serde_json::from_slice::<serde_json::Value>(&body).unwrap(),
        )
    };
    let find = async |text: &str, parents: &[&str]| {
        let body = serde_json::json!({ "title": "Here", "text": text, "parents": parents });
        let (status, found) = post("/api/fragments", body).await;
        assert_eq!(status, 200, "{found}");
        found
    };
    // Not on yet: only the embeddings are set up.
    let text = "What do giraffes like to eat?";
    assert_eq!(find(text, &[]).await, serde_json::json!([]));

    let set = |ranking: Option<Ranking>| {
        let related = server.state.services().related.clone();
        server.state.set_services(Services {
            related,
            fragments: true,
            ranking: ranking.map(|r| Box::new(r) as Box<dyn ai::Assistant>),
            ..Default::default()
        });
    };
    set(None);
    let found = find(text, &[]).await;
    // Zoo has only code, but its name is about it.
    let titles: Vec<_> = found
        .as_array()
        .unwrap()
        .iter()
        .map(|g| &g["title"])
        .collect();
    assert_eq!(titles, ["2026/12/01", "Zoo"]);
    let block = &found[0]["blocks"][0];
    assert_eq!(block["text"], "Fed an **elephant**. It was #fun");
    assert_eq!(block["breadcrumbs"], serde_json::json!(["Trip"]));
    // Too short, unless the bullets above say more.
    assert_eq!(find("Ask him", &[]).await, serde_json::json!([]));
    assert_eq!(find("Ask him", &["About the giraffe"]).await, found);

    let body = serde_json::json!({ "text": text, "parents": [], "fragments": ["a", "b"] });
    let none = (200, serde_json::json!([]));
    assert_eq!(post("/api/ranking", body.clone()).await, none);
    let answering = |answer: &str| Ranking {
        answer: answer.into(),
        ..Default::default()
    };
    let ranking = answering("2, 1");
    set(Some(ranking.clone()));
    let ranked = (200, serde_json::json!([1, 0]));
    assert_eq!(post("/api/ranking", body.clone()).await, ranked);
    assert!(ranking.asked.lock().unwrap()[0].text.contains(text));
    set(Some(answering("The second one!")));
    let (status, error) = post("/api/ranking", body).await;
    assert_eq!(status, 500);
    assert_eq!(error["error"], "the AI didn't answer with numbers");
    server.stop().await;
}

#[tokio::test]
async fn embeds_each_sentence_only_once() {
    let dir = notes();
    let provider = Provider::default();
    let server = start(dir.path(), &provider, PLENTY);
    server.wait_for("giraffe", &["Zoo"]).await;
    server.stop().await;
    let mut sent = std::mem::take(&mut *provider.sent.lock().unwrap());
    let total = sent.len();
    sent.sort();
    sent.dedup();
    assert_eq!(sent.len(), total);

    let server = start(dir.path(), &provider, PLENTY);
    server.wait_for("giraffe", &["Zoo"]).await;
    server.stop().await;
    assert_eq!(*provider.sent.lock().unwrap(), [""; 0]);
}

#[tokio::test]
async fn recovers_when_the_provider_is_back() {
    let dir = notes();
    let provider = Provider::default();
    let server = start(dir.path(), &provider, PLENTY);
    server.wait_for("giraffe", &["Zoo"]).await;

    provider.down.store(true, Ordering::SeqCst);
    // No suggestions, but no error either.
    assert_eq!(server.related("giraffe").await, [""; 0]);
    server.save("Notes", "- Elephants\n").await;
    tokio::time::sleep(Duration::from_millis(150)).await;
    provider.down.store(false, Ordering::SeqCst);
    server.wait_for("giraffe", &["Notes", "Zoo"]).await;
    server.stop().await;
}

#[tokio::test]
async fn does_not_wait_longer_and_longer_while_it_gets_on() {
    let dir = notes();
    let sentences: String = (0..1200).map(|i| format!("- Sentence {i}\n")).collect();
    std::fs::write(dir.path().join("pages/Long.md"), sentences).unwrap();
    let provider = Provider::default();
    provider.quota.store(true, Ordering::SeqCst);
    let start_time = std::time::Instant::now();
    let server = start(dir.path(), &provider, PLENTY);
    // At least 12 requests, with a refusal between them. Doubling the wait of
    // 10 ms each time would take 20 s; without, it's 0.1 s and the work itself.
    while provider.sent.lock().unwrap().len() < 1200 {
        assert!(start_time.elapsed() < Duration::from_secs(5), "too slow");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    server.stop().await;
}

#[tokio::test]
async fn is_off_without_enough_memory_or_a_usable_file() {
    let dir = notes();
    let provider = Provider::default();
    let server = start(dir.path(), &provider, || 1000);
    let error = server.wait_until(EmbeddingsState::Off).await.error;
    assert!(error.unwrap().contains("MB of memory"));
    server.stop().await;
    assert_eq!(*provider.sent.lock().unwrap(), [""; 0]);

    let blocked = notes();
    std::fs::create_dir_all(blocked.path().join(".jj/tome/embeddings.redb")).unwrap();
    let server = start(blocked.path(), &provider, PLENTY);
    let status = server.wait_until(EmbeddingsState::Off).await;
    assert!(status.error.is_some());
    server.stop().await;
}

#[tokio::test]
async fn says_how_far_it_is_and_follows_the_settings() {
    let dir = notes();
    let provider = Provider::default();
    provider.down.store(true, Ordering::SeqCst);
    let server = start(dir.path(), &provider, PLENTY);
    let status = server.wait_until(EmbeddingsState::Waiting).await;
    assert_eq!((status.done, &*status.model), (0, "fake"));
    assert!(status.total > 5 && status.next_try.is_some(), "{status:?}");
    assert!(status.error.unwrap().contains("rate limit"));

    provider.down.store(false, Ordering::SeqCst);
    let ready = server.wait_until(EmbeddingsState::Ready).await;
    assert_eq!((ready.done, ready.total), (status.total, status.total));
    assert_eq!((ready.error, ready.next_try), (None, None));

    // Switched off, and on again: from the file, without sending anything.
    server.state.set_services(Services::default());
    assert_eq!(server.related("giraffe").await, [""; 0]);
    provider.sent.lock().unwrap().clear();
    server.state.set_services(Services {
        related: Some(Arc::new(Related::new(Box::new(provider.clone())).unwrap())),
        ..Default::default()
    });
    server.wait_for("giraffe", &["Zoo"]).await;
    assert_eq!(*provider.sent.lock().unwrap(), [""; 0]);
    server.stop().await;
}

#[tokio::test]
async fn is_off_by_default() {
    let dir = notes();
    let state = Arc::new(AppState::open(dir.path()).unwrap());
    assert_eq!(state.status().unwrap().embeddings, None);
    let server = Server {
        app: tome::router(state.clone()),
        state,
        task: tokio::spawn(async {}),
    };
    assert_eq!(server.related("giraffe").await, [""; 0]);
    let request = Request::get("/api/similar?q=giraffe").body(Body::empty());
    assert_eq!(server.send(request.unwrap()).await, serde_json::json!([]));
}
