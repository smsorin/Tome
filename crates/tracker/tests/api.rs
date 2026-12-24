//! API integration tests against a temp jj repo built from tests/fixtures/graph.

mod common;

use std::path::Path;
use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use tower::ServiceExt;

fn app(dir: &Path) -> axum::Router {
    tracker::router(Arc::new(tracker::AppState::open(dir).unwrap()))
}

async fn get(app: axum::Router, uri: &str) -> (StatusCode, Vec<u8>) {
    let resp = app
        .oneshot(Request::get(uri).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = resp.status();
    (
        status,
        resp.into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
}

#[tokio::test]
async fn health() {
    let dir = common::fixture_repo();
    let (status, body) = get(app(dir.path()), "/api/health").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, br#"{"status":"ok"}"#);
}

#[tokio::test]
async fn lists_pages() {
    let dir = common::fixture_repo();
    let (status, body) = get(app(dir.path()), "/api/pages").await;
    assert_eq!(status, StatusCode::OK);
    let pages: serde_json::Value = serde_json::from_slice(&body).unwrap();
    let titles: Vec<&str> = pages
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["title"].as_str().unwrap())
        .collect();
    assert_eq!(
        titles,
        [
            "Books/Fiction",
            "Project Alpha",
            "Q&A",
            "2026/12/20",
            "2026/12/24"
        ]
    );
}

#[tokio::test]
async fn unknown_api_route_is_404() {
    let dir = common::fixture_repo();
    let (status, _) = get(app(dir.path()), "/api/nope").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn views_a_page_with_backlinks() {
    let dir = common::fixture_repo();
    let (status, body) = get(app(dir.path()), "/api/pages/project%20alpha").await;
    assert_eq!(status, StatusCode::OK);
    let page: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(page["title"], "Project Alpha");
    assert_eq!(page["path"], "pages/Project Alpha.md");
    assert_eq!(page["aliases"], serde_json::json!(["Alpha"]));
    assert!(page["content"].as_str().unwrap().contains("- Goals"));
    let sources: Vec<&str> = page["backlinks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g["title"].as_str().unwrap())
        .collect();
    assert_eq!(sources, ["2026/12/24", "2026/12/20"]);
}

#[tokio::test]
async fn namespaced_and_journal_names_in_the_path() {
    let dir = common::fixture_repo();
    let (status, body) = get(app(dir.path()), "/api/pages/Books%2FFiction").await;
    assert_eq!(status, StatusCode::OK);
    let page: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(page["title"], "Books/Fiction");

    // A raw slash works too (wildcard route).
    let (_, body) = get(app(dir.path()), "/api/pages/2026/12/20").await;
    let page: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(page["kind"], "journal");
    assert_eq!(page["backlinks"][0]["title"], "Books/Fiction");
}

#[tokio::test]
async fn missing_page_has_backlinks_but_no_file() {
    let dir = common::fixture_repo();
    let (status, body) = get(app(dir.path()), "/api/pages/Deep%20Work").await;
    assert_eq!(status, StatusCode::OK);
    let page: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(page["path"], serde_json::Value::Null);
    assert_eq!(page["content"], "");
    assert_eq!(page["backlinks"][0]["title"], "2026/12/24");
}

#[tokio::test]
async fn file_read_errors_become_500_json() {
    let dir = common::fixture_repo();
    let app = app(dir.path());
    std::fs::remove_file(dir.path().join("pages/Q%26A.md")).unwrap();
    let (status, body) = get(app, "/api/pages/Q%26A").await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert!(
        body["error"]
            .as_str()
            .unwrap()
            .starts_with("failed to read pages/Q%26A.md")
    );
}
