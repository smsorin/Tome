//! The settings page's API, on real jj repos.

mod common;

use std::path::Path;
use std::sync::Arc;

use axum::body::Body;
use axum::http::Request;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use tracker::AppState;

fn open(dir: &Path) -> Arc<AppState> {
    let mut state = AppState::open(dir).unwrap();
    state.env = |name| (name == "GEMINI_API_KEY").then(|| "secret-key".into());
    Arc::new(state)
}

async fn send(state: &Arc<AppState>, request: Request<Body>) -> (u16, Value) {
    let app = tracker::router(state.clone());
    let response = app.oneshot(request).await.unwrap();
    let status = response.status().as_u16();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&body).unwrap())
}

async fn get(state: &Arc<AppState>, path: &str) -> Value {
    let request = Request::get(path).body(Body::empty()).unwrap();
    let (status, body) = send(state, request).await;
    assert_eq!(status, 200, "{body}");
    body
}

async fn put(state: &Arc<AppState>, base: &str, change: Value) -> (u16, Value) {
    let body = json!({ "base": base, "change": change }).to_string();
    let request = Request::put("/api/settings")
        .header("content-type", "application/json")
        .body(Body::from(body));
    send(state, request.unwrap()).await
}

#[tokio::test]
async fn changes_take_effect_at_once() {
    let dir = common::fixture_repo();
    let state = open(dir.path());
    let mut settings = get(&state, "/api/settings").await;
    assert_eq!(settings["text"], "");
    assert_eq!(settings["providers"][0]["has_key"], false);
    assert_eq!(settings["providers"][1]["has_key"], true);
    assert_eq!(settings["providers"][1]["key_variable"], "GEMINI_API_KEY");
    assert!(!settings.to_string().contains("secret-key"));

    let mut form = settings["form"].take();
    form["embeddings"]["on"] = true.into();
    let (status, settings) = put(&state, "", json!({ "form": form })).await;
    assert_eq!(status, 200, "{settings}");
    let text = "[ai.embeddings]\nprovider = \"gemini\"\n";
    assert_eq!(settings["text"], text);
    assert_eq!(settings["form"], form);
    let file = dir.path().join(".tracker");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
    let features =
        json!({"assistant": false, "embeddings": true, "fragments": true, "ranking": false});
    assert_eq!(get(&state, "/api/ai").await, features);

    // It's versioned with the notes, so it's committed like them.
    let status = get(&state, "/api/status").await;
    assert_eq!(status["commits"]["waiting"], 1);
    assert!(status["commits"]["due"].is_i64());
    assert_eq!(status["commits"]["last"], Value::Null);
    assert_eq!(status["embeddings"]["model"], "gemini-embedding-2");
    state.commit_edits();
    let status = get(&state, "/api/status").await;
    assert_eq!(status["commits"]["waiting"], 0);
    assert!(status["commits"]["last"].is_i64());

    let (status, settings) = put(&state, text, json!({ "text": "# Off\n" })).await;
    assert_eq!((status, &settings["text"]), (200, &json!("# Off\n")));
    let features =
        json!({"assistant": false, "embeddings": false, "fragments": false, "ranking": false});
    assert_eq!(get(&state, "/api/ai").await, features);
}

#[tokio::test]
async fn mistakes_are_refused_with_the_reason() {
    let dir = common::fixture_repo();
    let state = open(dir.path());
    let (status, body) = put(&state, "", json!({ "text": "[ai]\nx = 1" })).await;
    assert_eq!(status, 400);
    let error = body["error"].as_str().unwrap();
    assert!(error.contains("line 2: unknown field, expected"), "{error}");
    assert!(!dir.path().join(".tracker").exists());

    // Changed by something else meanwhile, and with a mistake.
    std::fs::write(dir.path().join(".tracker"), "[oops]\n").unwrap();
    let (status, body) = put(&state, "", json!({ "text": "# mine" })).await;
    assert_eq!(status, 409);
    assert!(
        body["error"]
            .as_str()
            .unwrap()
            .contains("changed elsewhere")
    );
    let settings = get(&state, "/api/settings").await;
    assert_eq!(settings["text"], "[oops]\n");
    assert_eq!(settings["form"], Value::Null);
    assert!(settings["error"].as_str().unwrap().contains("line 1"));

    // It can be fixed as text.
    let (status, _) = put(&state, "[oops]\n", json!({ "text": "" })).await;
    assert_eq!(status, 200);

    // Something that isn't about the text.
    std::fs::remove_file(dir.path().join(".tracker")).unwrap();
    std::fs::create_dir(dir.path().join(".tracker")).unwrap();
    let (status, body) = put(&state, "", json!({ "text": "" })).await;
    assert_eq!(status, 500, "{body}");
}

#[tokio::test]
async fn a_failing_commit_is_shown() {
    let dir = common::fixture_repo();
    let state = open(dir.path());
    // A bookmark `main` on another branch can't be moved forwards.
    for args in [
        &["new", "root()", "-m", "aside"][..],
        &["bookmark", "set", "main", "-r", "@"],
        &["new", "root()"],
    ] {
        let mut jj = std::process::Command::new("jj");
        let done = jj.arg("--quiet").args(args).current_dir(dir.path());
        assert!(done.status().unwrap().success());
    }
    assert_eq!(put(&state, "", json!({ "text": "# x\n" })).await.0, 200);
    state.commit_edits();
    let status = get(&state, "/api/status").await;
    let error = status["commits"]["error"].as_str().unwrap();
    assert!(error.contains("bookmark main can't be moved"), "{error}");
}

#[tokio::test]
async fn logs_come_in_parts() {
    let dir = common::fixture_repo();
    let state = open(dir.path());
    tracker::logs::LOGS.add("INFO", "one".into());
    tracker::logs::LOGS.add("WARN", "two".into());
    let lines = get(&state, "/api/logs").await;
    assert_eq!(lines[0]["text"], "one");
    let after = format!("/api/logs?after={}", lines[0]["id"]);
    let lines = get(&state, &after).await;
    assert_eq!(lines.as_array().unwrap().len(), 1);
    assert_eq!(lines[0]["level"], "WARN");
}

#[tokio::test]
async fn removes_empty_bullets_in_all_notes() {
    let dir = common::fixture_repo();
    let write = |path: &str, text: &str| std::fs::write(dir.path().join(path), text).unwrap();
    let read = |path: &str| std::fs::read_to_string(dir.path().join(path)).unwrap();
    let state = open(dir.path());
    let before = get(&state, "/api/empty-bullets").await;
    assert_eq!(before, json!({ "bullets": 0, "pages": 0 }));
    write("pages/A.md", "-\n- a\n\t-\n");
    write("journals/2026_12_01.md", "- [[A]]\n-\n");
    write("done/B.md", "- b\n-\n");
    let found = json!({ "bullets": 4, "pages": 3 });
    assert_eq!(get(&state, "/api/empty-bullets").await, found);
    assert_eq!(read("pages/A.md"), "-\n- a\n\t-\n", "only counted");

    let put = || Request::put("/api/empty-bullets").body(Body::empty());
    assert_eq!(send(&state, put().unwrap()).await, (200, found));
    assert_eq!(read("pages/A.md"), "- a\n");
    assert_eq!(read("journals/2026_12_01.md"), "- [[A]]\n");
    assert_eq!(read("done/B.md"), "- b\n");
    let none = json!({ "bullets": 0, "pages": 0 });
    assert_eq!(send(&state, put().unwrap()).await, (200, none));

    let log = std::process::Command::new("jj")
        .args(["log", "--no-graph", "-r", "::main ~ root()"])
        .args(["-T", "description.first_line() ++ '\n'"])
        .current_dir(dir.path())
        .output();
    let expected = "tracker: remove empty bullets\ntracker: changes made elsewhere\n";
    assert_eq!(String::from_utf8_lossy(&log.unwrap().stdout), expected);
}
