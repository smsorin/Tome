//! Serves the built web UI (`web/dist`), embedded into the binary.
//!
//! In debug builds rust-embed reads the files from disk at runtime, so a
//! `npm run build` is picked up without recompiling. For development with
//! hot reload, use the Vite dev server instead (it proxies `/api` here).

use axum::{
    body::Body,
    http::{StatusCode, Uri, header},
    response::{IntoResponse, Response},
};
use rust_embed::Embed;

#[derive(Embed)]
#[folder = "../../web/dist/"]
#[allow_missing = true]
struct WebDist;

pub async fn serve(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };

    if let Some(resp) = file(path) {
        return resp;
    }
    // SPA routing: unknown non-asset paths get index.html.
    if !path.contains('.')
        && let Some(resp) = file("index.html")
    {
        return resp;
    }
    if WebDist::get("index.html").is_none() {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            "Web UI not built. Run `make web` (or use `make dev-web`).",
        )
            .into_response();
    }
    StatusCode::NOT_FOUND.into_response()
}

fn file(path: &str) -> Option<Response> {
    let content = WebDist::get(path)?;
    let mime = mime_guess::from_path(path).first_or_octet_stream();
    // Vite emits content-hashed names under assets/; everything else must revalidate.
    let cache = if path.starts_with("assets/") {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    Some(
        Response::builder()
            .header(header::CONTENT_TYPE, mime.as_ref())
            .header(header::CACHE_CONTROL, cache)
            .body(Body::from(content.data))
            .expect("valid response"),
    )
}
