//! API integration tests against a temp jj repo built from tests/fixtures/graph.

use std::path::Path;
use std::process::Command;
use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use tower::ServiceExt;

fn copy_dir(src: &Path, dst: &Path) {
    std::fs::create_dir_all(dst).unwrap();
    for entry in std::fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let target = dst.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// A throwaway jj repo containing a copy of the fixture graph.
fn fixture_repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/graph");
    copy_dir(&fixture, dir.path());
    let status = Command::new("jj")
        .args(["git", "init", "--colocate", "--quiet"])
        .current_dir(dir.path())
        .status()
        .unwrap();
    assert!(status.success());
    dir
}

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
    let dir = fixture_repo();
    let (status, body) = get(app(dir.path()), "/api/health").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, br#"{"status":"ok"}"#);
}

#[tokio::test]
async fn lists_pages() {
    let dir = fixture_repo();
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
    let dir = fixture_repo();
    let (status, _) = get(app(dir.path()), "/api/nope").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}
