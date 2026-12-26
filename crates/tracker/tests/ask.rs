//! Questions about the notes, end to end but for the provider.

mod common;

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use ai::{Answer, Assistant, Question, Usage};
use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use tracker::config::Services;

/// Remembers the questions; answers all but "fail".
#[derive(Clone, Default)]
struct Provider(Arc<Mutex<Vec<Question>>>);

#[async_trait::async_trait]
impl Assistant for Provider {
    async fn ask(&self, question: &Question) -> ai::Result<Answer> {
        self.0.lock().unwrap().push(question.clone());
        if question.text.ends_with("fail") {
            return Err(ai::Error::Unavailable("down".into()));
        }
        Ok(Answer {
            text: "See [[Fix bike]].".into(),
            truncated: false,
            model: "fake".into(),
            usage: Usage::default(),
        })
    }
}

fn app(dir: &Path, provider: Option<&Provider>) -> axum::Router {
    let mut state = tracker::AppState::open(dir).unwrap();
    state.today_override = chrono::NaiveDate::from_ymd_opt(2026, 12, 24);
    if let Some(provider) = provider {
        state.set_services(Services {
            assistant: Some(Box::new(provider.clone())),
            ..Default::default()
        });
    }
    tracker::router(Arc::new(state))
}

async fn send(app: &axum::Router, request: Request<Body>) -> (StatusCode, Value) {
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
}

async fn ask(app: &axum::Router, question: &str) -> (StatusCode, Value) {
    let request = Request::post("/api/ask")
        .header("content-type", "application/json")
        .body(Body::from(json!({ "question": question }).to_string()));
    send(app, request.unwrap()).await
}

/// Sets when a file was last changed, in seconds after some moment.
fn touch(dir: &Path, path: &str, seconds: u64) {
    let time = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000 + seconds);
    let file = std::fs::File::options().write(true).open(dir.join(path));
    file.unwrap().set_modified(time).unwrap();
}

/// A repo with only these notes, changed in this order.
fn notes(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = common::fixture_repo();
    for sub in ["pages", "journals", "done"] {
        std::fs::remove_dir_all(dir.path().join(sub)).unwrap();
    }
    for (i, (path, content)) in files.iter().enumerate() {
        let file = dir.path().join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, content).unwrap();
        touch(dir.path(), path, i as u64);
    }
    dir
}

#[tokio::test]
async fn sends_all_notes_from_oldest_to_newest_and_then_the_question() {
    let dir = notes(&[
        ("pages/Zoo.md", "- Giraffes\n"),
        ("journals/2026_12_20.md", "- Saw a \"giraffe\"\n"),
        ("done/Old.md", "- Done\n"),
        ("pages/Empty.md", "\n"),
        ("pages/notes.txt", "not a page"),
        ("pages/A___B.md", "- Last\n"),
    ]);
    let provider = Provider::default();
    let app = app(dir.path(), Some(&provider));
    let (status, answer) = ask(&app, " Where are giraffes? ").await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(
        answer,
        json!({"text": "See [[Fix bike]].", "truncated": false, "model": "fake"})
    );
    let zoo = "<note title=\"Zoo\" file=\"pages/Zoo.md\">\n- Giraffes\n</note>";
    let journal =
        "<note title=\"2026/12/20\" file=\"journals/2026_12_20.md\">\n- Saw a \"giraffe\"\n</note>";
    let old = "<note title=\"Old\" file=\"done/Old.md\">\n- Done\n</note>";
    let last = "<note title=\"A/B\" file=\"pages/A___B.md\">\n- Last\n</note>";
    let first = provider.0.lock().unwrap().remove(0);
    assert_eq!(first.context, [zoo, journal, old, last]);
    assert_eq!(
        first.text,
        "Today is Thursday, 2026-12-24. The question:\n\nWhere are giraffes?"
    );

    // An edited note moves to the end, and all before it stays the same.
    touch(dir.path(), "journals/2026_12_20.md", 100);
    ask(&app, "And now?").await;
    let second = provider.0.lock().unwrap().remove(0);
    assert_eq!(second.context, [zoo, old, last, journal]);
    assert_eq!(second.instructions, first.instructions);
}

#[tokio::test]
async fn notes_changed_at_the_same_time_keep_their_order() {
    let dir = notes(&[("pages/B.md", "b"), ("done/C.md", "c"), ("pages/A.md", "a")]);
    for path in ["pages/B.md", "done/C.md", "pages/A.md"] {
        touch(dir.path(), path, 0);
    }
    let provider = Provider::default();
    ask(&app(dir.path(), Some(&provider)), "?").await;
    let context = &provider.0.lock().unwrap()[0].context;
    let files: Vec<_> = context.iter().map(|n| n.split('"').nth(3)).collect();
    assert_eq!(
        files,
        [Some("done/C.md"), Some("pages/A.md"), Some("pages/B.md")]
    );
}

#[tokio::test]
async fn failures_say_why() {
    let dir = notes(&[("pages/A.md", "a")]);
    let provider = Provider::default();
    let with_ai = app(dir.path(), Some(&provider));
    let (status, body) = ask(&with_ai, "fail").await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(body["error"], "the AI provider is unavailable: down");

    let (status, body) = ask(&app(dir.path(), None), "?").await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(body["error"], "no AI is set up");

    // Nothing is sent if a part of the notes is missing.
    provider.0.lock().unwrap().clear();
    std::fs::create_dir(dir.path().join("pages/Dir.md")).unwrap();
    let (_, body) = ask(&with_ai, "?").await;
    assert_eq!(body["error"], "reading pages/Dir.md");
    std::fs::remove_dir_all(dir.path().join("pages")).unwrap();
    std::fs::write(dir.path().join("pages"), "").unwrap();
    let (_, body) = ask(&with_ai, "?").await;
    assert_eq!(body["error"], "reading pages/");
    assert_eq!(*provider.0.lock().unwrap(), []);
}

#[tokio::test]
async fn other_websites_cannot_ask() {
    let dir = notes(&[("pages/A.md", "a")]);
    let provider = Provider::default();
    let app = app(dir.path(), Some(&provider));
    // What a browser sends across sites without asking the server first.
    let get = Request::get("/api/ask?question=x").body(Body::empty());
    let form = Request::post("/api/ask")
        .header("content-type", "text/plain")
        .body(Body::from(r#"{"question": "x"}"#));
    for request in [get, form] {
        let (status, _) = send(&app, request.unwrap()).await;
        assert!(status.is_client_error(), "{status}");
    }
    assert_eq!(*provider.0.lock().unwrap(), []);
}

#[tokio::test]
async fn tells_which_features_are_set_up() {
    let dir = notes(&[]);
    let features = async |app| {
        let request = Request::get("/api/ai").body(Body::empty()).unwrap();
        send(&app, request).await.1
    };
    assert_eq!(
        features(app(dir.path(), None)).await,
        json!({"assistant": false, "embeddings": false, "fragments": false, "ranking": false})
    );
    assert_eq!(
        features(app(dir.path(), Some(&Provider::default()))).await,
        json!({"assistant": true, "embeddings": false, "fragments": false, "ranking": false})
    );
}
