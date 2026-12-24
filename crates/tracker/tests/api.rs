//! API integration tests against a temp jj repo built from tests/fixtures/graph.

mod common;

use std::path::Path;
use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use tower::ServiceExt;

fn app(dir: &Path) -> axum::Router {
    let repo = vcs::Repo::open(dir).unwrap();
    let graph = graph::Graph::open(repo.root()).unwrap();
    tracker::router(Arc::new(tracker::AppState { graph, repo }))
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
            "2026-12-20",
            "2026-12-24"
        ]
    );
}

#[tokio::test]
async fn unknown_api_route_is_404() {
    let dir = common::fixture_repo();
    let (status, _) = get(app(dir.path()), "/api/nope").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[cfg(unix)]
#[tokio::test]
async fn graph_read_errors_become_500_json() {
    use std::os::unix::fs::PermissionsExt;
    let dir = common::fixture_repo();
    let app = app(dir.path());
    let pages = dir.path().join("pages");
    std::fs::set_permissions(&pages, std::fs::Permissions::from_mode(0o000)).unwrap();
    let (status, body) = get(app, "/api/pages").await;
    std::fs::set_permissions(&pages, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert!(
        body["error"]
            .as_str()
            .unwrap()
            .contains("failed to scan graph")
    );
}
