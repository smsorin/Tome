//! Checking the spelling through the API, on real jj repos.

mod common;

use std::path::Path;
use std::sync::Arc;

use axum::body::Body;
use axum::http::Request;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use tracker::AppState;
use tracker::config::Config;

fn open(dir: &Path) -> Arc<AppState> {
    let state = AppState::open(dir).unwrap();
    let services = Config::load(dir).unwrap();
    let services = services.connect(|_| None, &state.services()).unwrap();
    state.set_services(services);
    Arc::new(state)
}

async fn send(state: &Arc<AppState>, method: &str, path: &str, body: Value) -> (u16, Value) {
    let request = Request::builder()
        .method(method)
        .uri(path)
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()));
    let app = tracker::router(state.clone());
    let response = app.oneshot(request.unwrap()).await.unwrap();
    let status = response.status().as_u16();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&body).unwrap())
}

/// The misspelt words, with `!` after the obvious ones, and the suggestions.
async fn check(state: &Arc<AppState>, text: &str) -> Vec<(String, Vec<String>)> {
    let body = json!({ "title": "Here", "text": text });
    let (status, found) = send(state, "POST", "/api/spelling", body).await;
    assert_eq!(status, 200, "{found}");
    let units: Vec<u16> = text.encode_utf16().collect();
    let at = |v: &Value| v.as_u64().unwrap() as usize;
    let found = found.as_array().unwrap().iter().map(|m| {
        let word = String::from_utf16(&units[at(&m["start"])..at(&m["end"])]).unwrap();
        let mark = if m["obvious"] == true { "!" } else { "" };
        let suggestions = serde_json::from_value(m["suggestions"].clone()).unwrap();
        (word + mark, suggestions)
    });
    found.collect()
}

async fn words(state: &Arc<AppState>, text: &str) -> Vec<String> {
    let found = check(state, text).await;
    found.into_iter().map(|(word, _)| word).collect()
}

#[tokio::test]
async fn finds_misspelt_words_but_not_names() {
    let dir = common::fixture_repo();
    let write = |path: &str, text: &str| std::fs::write(dir.path().join(path), text).unwrap();
    write("pages/Frobnix.md", "alias:: glorpy\n- a zindle\n");
    write("journals/2026_12_01.md", "- the zindle, teh quuxle\n");
    write("journals/2026_12_02.md", "- see teh zindle\n");
    let state = open(dir.path());

    // Positions count as in JavaScript, where the emoji is two.
    let found = check(&state, "🎉 I beleive the quuxle works").await;
    assert_eq!(
        (found[0].0.as_str(), found[0].1[0].as_str()),
        ("beleive!", "believe")
    );
    assert_eq!(found[1].0, "quuxle", "on one other page only");
    let names = "the frobnix and the glorpy zindle work";
    assert_eq!(words(&state, names).await, [""; 0]);
    // Common mistakes stay mistakes, however often they're made.
    assert_eq!(words(&state, "this is teh end").await, ["teh!"]);

    // Too little to be sure of the language, and a different one.
    assert_eq!(words(&state, "beleive").await, ["beleive"]);
    let german = "heute adresse geändert und Fahrrad repariert";
    assert_eq!(words(&state, german).await, [""; 0]);
}

#[tokio::test]
async fn words_can_be_added() {
    let dir = common::fixture_repo();
    let state = open(dir.path());
    let text = "this is teh end";
    assert_eq!(words(&state, text).await, ["teh!"]);
    for _ in 0..2 {
        let added = send(&state, "PUT", "/api/words", json!({ "word": "Teh" })).await;
        assert_eq!(added, (200, Value::Null));
    }
    assert_eq!(words(&state, text).await, [""; 0]);
    let file = dir.path().join(".tracker");
    let settings = "[spelling]\nwords = [\"Teh\"]\n";
    assert_eq!(std::fs::read_to_string(&file).unwrap(), settings);

    let (status, _) = send(&state, "PUT", "/api/words", json!({ "word": "two words" })).await;
    assert_eq!(status, 400);
    std::fs::write(&file, "[speling]").unwrap();
    let (status, body) = send(&state, "PUT", "/api/words", json!({ "word": "x" })).await;
    assert_eq!(status, 400);
    let error = body["error"].as_str().unwrap();
    assert!(error.starts_with(".tracker, line 1: "), "{error}");
}

#[tokio::test]
async fn dictionaries_in_the_notes_are_used() {
    let dir = common::fixture_repo();
    let state = open(dir.path());
    let text = "a fahrrad and TKPWHRAD here";
    assert_eq!(words(&state, text).await, ["fahrrad", "TKPWHRAD"]);

    let dictionaries = dir.path().join("dictionaries");
    std::fs::create_dir(&dictionaries).unwrap();
    let write = |name: &str, text: &str| std::fs::write(dictionaries.join(name), text).unwrap();
    write("de.aff", "SET UTF-8\n");
    write("de.dic", "1\nfahrrad\n");
    write("plover.json", r#"{"TKPWHRA*D": "glad"}"#);
    write("broken.json", "{");
    write("no-aff.dic", "1\nword\n");
    write("README.txt", "Not a dictionary.");
    let glad = ("TKPWHRAD".to_owned(), vec!["glad".to_owned()]);
    assert_eq!(check(&state, text).await, [glad]);
}

#[tokio::test]
async fn can_be_switched_off() {
    let dir = common::fixture_repo();
    std::fs::write(dir.path().join(".tracker"), "[spelling]\nenabled = false").unwrap();
    let state = open(dir.path());
    assert_eq!(words(&state, "this is teh end").await, [""; 0]);
}
