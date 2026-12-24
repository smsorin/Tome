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
pub struct WebDist;

pub async fn serve<E: Embed>(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };

    if let Some(resp) = file::<E>(path) {
        return resp;
    }
    // SPA routing: unknown non-asset paths get index.html.
    if !path.contains('.')
        && let Some(resp) = file::<E>("index.html")
    {
        return resp;
    }
    if E::get("index.html").is_none() {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            "Web UI not built. Run `make web` (or use `make dev-web`).",
        )
            .into_response();
    }
    StatusCode::NOT_FOUND.into_response()
}

fn file<E: Embed>(path: &str) -> Option<Response> {
    let content = E::get(path)?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use http_body_util::BodyExt;

    #[derive(Embed)]
    #[folder = "tests/fixtures/dist/"]
    struct Built;

    #[derive(Embed)]
    #[folder = "tests/fixtures/does-not-exist/"]
    #[allow_missing = true]
    struct NotBuilt;

    async fn get<E: Embed>(path: &str) -> (StatusCode, String, String, String) {
        let resp = serve::<E>(path.parse().unwrap()).await;
        let header = |name| {
            resp.headers()
                .get(name)
                .map(|v| v.to_str().unwrap().to_owned())
                .unwrap_or_default()
        };
        let (ct, cc) = (header(header::CONTENT_TYPE), header(header::CACHE_CONTROL));
        let status = resp.status();
        let body = resp.into_body().collect().await.unwrap().to_bytes();
        (status, ct, cc, String::from_utf8_lossy(&body).into_owned())
    }

    #[tokio::test]
    async fn root_serves_index() {
        let (status, ct, cc, body) = get::<Built>("/").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(ct, "text/html");
        assert_eq!(cc, "no-cache");
        assert!(body.contains("fixture index"));
    }

    #[tokio::test]
    async fn hashed_assets_are_immutable() {
        let (status, ct, cc, _) = get::<Built>("/assets/app-abc123.js").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(ct, "text/javascript");
        assert!(cc.contains("immutable"));
    }

    #[tokio::test]
    async fn service_worker_and_manifest_always_revalidate() {
        // An HTTP-cached sw.js would hold back app updates.
        let (status, ct, cc, _) = get::<Built>("/sw.js").await;
        assert_eq!(
            (status, ct.as_str(), cc.as_str()),
            (StatusCode::OK, "text/javascript", "no-cache")
        );
        let (status, ct, cc, _) = get::<Built>("/manifest.webmanifest").await;
        assert_eq!(
            (status, ct.as_str(), cc.as_str()),
            (StatusCode::OK, "application/manifest+json", "no-cache")
        );
    }

    #[tokio::test]
    async fn spa_routes_fall_back_to_index() {
        let (status, _, _, body) = get::<Built>("/page/Some%20Page").await;
        assert_eq!(status, StatusCode::OK);
        assert!(body.contains("fixture index"));
    }

    #[tokio::test]
    async fn missing_asset_is_404() {
        let (status, ..) = get::<Built>("/assets/missing.js").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn unbuilt_ui_explains_itself() {
        let (status, _, _, body) = get::<NotBuilt>("/").await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert!(body.contains("make web"));
    }
}
