//! Tracker server: HTTP API + embedded web UI over a LogSeq-style graph.

mod assets;
pub mod cli;

use std::future::Future;
use std::sync::Arc;

use anyhow::Context;
use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::get,
};
use serde_json::json;

pub struct AppState {
    pub graph: graph::Graph,
    /// Built at startup. TODO(file watcher): refresh on external changes.
    pub index: graph::Index,
    pub repo: vcs::Repo,
    /// Fixed "today" for tests; otherwise the server's local date (D-009).
    pub today_override: Option<chrono::NaiveDate>,
}

impl AppState {
    /// Opens the jj repo at `dir`, its graph, and indexes all pages.
    pub fn open(dir: &std::path::Path) -> anyhow::Result<Self> {
        let repo = vcs::Repo::open(dir)?;
        let graph = graph::Graph::open(repo.root())?;
        let index = graph.build_index()?;
        Ok(Self {
            graph,
            index,
            repo,
            today_override: None,
        })
    }

    pub fn today(&self) -> chrono::NaiveDate {
        self.today_override
            .unwrap_or_else(|| chrono::Local::now().date_naive())
    }
}

/// Opens the graph, binds the listener and serves until `shutdown` resolves.
pub async fn run(
    args: cli::Args,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> anyhow::Result<()> {
    let mut state = AppState::open(&args.dir)?;
    state.today_override = args.today;
    tracing::info!(
        root = %state.repo.root().display(),
        pages = state.index.pages().count(),
        "opened graph"
    );

    let addr = args.addr();
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .with_context(|| format!("binding {addr}"))?;
    tracing::info!("listening on http://{}", listener.local_addr()?);

    axum::serve(listener, router(Arc::new(state)))
        .with_graceful_shutdown(shutdown)
        .await?;
    tracing::info!("shut down");
    Ok(())
}

pub fn router(state: Arc<AppState>) -> Router {
    let api = Router::new()
        .route("/health", get(health))
        .route("/pages", get(list_pages))
        .route("/pages/{*name}", get(view_page))
        .route("/tasks", get(list_tasks))
        .fallback(|| async { StatusCode::NOT_FOUND });

    Router::new()
        .nest("/api", api)
        .fallback(assets::serve::<assets::WebDist>)
        .with_state(state)
}

async fn health() -> Json<serde_json::Value> {
    Json(json!({ "status": "ok" }))
}

async fn list_pages(State(state): State<Arc<AppState>>) -> Json<Vec<graph::PageSummary>> {
    Json(state.index.pages().map(|p| p.summary.clone()).collect())
}

async fn view_page(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
) -> Result<Json<graph::PageView>, ApiError> {
    Ok(Json(state.graph.view(
        &state.index,
        &name,
        state.today(),
    )?))
}

async fn list_tasks(State(state): State<Arc<AppState>>) -> Json<graph::TaskList> {
    Json(state.index.tasks(state.today()))
}

struct ApiError(anyhow::Error);

impl<E: Into<anyhow::Error>> From<E> for ApiError {
    fn from(e: E) -> Self {
        Self(e.into())
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        tracing::error!("request failed: {:#}", self.0);
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": self.0.to_string() })),
        )
            .into_response()
    }
}
