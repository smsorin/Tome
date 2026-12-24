//! Tracker server: HTTP API + embedded web UI over a LogSeq-style graph.

mod assets;
pub mod cli;
pub mod mount;
pub mod write;

use std::future::Future;
use std::sync::{Arc, Mutex, RwLock};

use anyhow::Context;
use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::get,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use ts_rs::TS;

pub struct AppState {
    pub graph: graph::Graph,
    /// Built at startup and updated on every UI write.
    /// TODO(file watcher): refresh on external changes.
    pub index: RwLock<graph::Index>,
    pub repo: vcs::Repo,
    /// Fixed "today" for tests; otherwise the server's local date (D-009).
    pub today_override: Option<chrono::NaiveDate>,
    /// Serializes writes, so each save sees the result of the previous one.
    writes: Mutex<()>,
}

/// A page plus the repo version (jj commit id) its content was read at.
#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct PageData {
    #[serde(flatten)]
    #[ts(flatten)]
    pub page: graph::PageView,
    /// Send back as `base_version` when saving an edit of this content.
    pub version: String,
}

/// Body of `PUT /api/pages/{name}`: the page's full new content.
#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct SaveRequest {
    pub content: String,
    /// The version the edited content is based on (from `PageData`).
    pub base_version: String,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct SaveResult {
    /// The repo version after the write.
    pub version: String,
    /// The file as written. Differs from the request when it was merged
    /// with changes made since `base_version`.
    pub content: String,
    /// The file is (now) in `done/`, `journals/` or `pages/`. `None` if
    /// nothing was written for a page that doesn't exist (empty content).
    pub path: Option<String>,
    /// The edit was merged with changes made elsewhere.
    pub merged: bool,
    /// The merge conflicted: `content` holds conflict markers.
    pub conflict: bool,
    /// The task banner for `content` (`None` if the page isn't a task).
    pub task: Option<graph::TaskInfo>,
    /// The journal's day color for `content` (`None` for other pages).
    pub color: Option<String>,
}

impl AppState {
    /// Opens the jj repo at `dir`, its graph, and indexes all pages.
    pub fn open(dir: &std::path::Path) -> anyhow::Result<Self> {
        let repo = vcs::Repo::open(dir)?;
        let graph = graph::Graph::open(repo.root())?;
        let index = graph.build_index()?;
        Ok(Self {
            graph,
            index: RwLock::new(index),
            repo,
            today_override: None,
            writes: Mutex::new(()),
        })
    }

    fn version(&self) -> anyhow::Result<String> {
        Ok(self.repo.current_version()?)
    }

    fn index(&self) -> std::sync::RwLockReadGuard<'_, graph::Index> {
        self.index.read().expect("index lock poisoned")
    }

    /// The page view for `name`, with the version it was read at. The repo
    /// is snapshotted *before* reading, so the content is at least as new
    /// as the version (a stale version only means a needless merge later).
    pub fn page_data(&self, name: &str) -> anyhow::Result<PageData> {
        let version = self.version()?;
        let page = self.graph.view(&self.index(), name, self.today())?;
        Ok(PageData { page, version })
    }

    /// Saves an edit of page `name` made on top of `base_version`.
    ///
    /// If the file hasn't changed since then, the content is written as is.
    /// Otherwise it's merged with the current file: the client's changes
    /// are applied on top of what's there now, and overlapping changes
    /// leave conflict markers (D-011, D-026).
    pub fn save(&self, name: &str, req: &SaveRequest) -> Result<SaveResult, SaveError> {
        let _guard = self.writes.lock().expect("write lock poisoned");
        let path = self
            .graph
            .file_for(&self.index(), name)
            .map_err(anyhow::Error::from)?;
        let current = match std::fs::read_to_string(self.graph.root().join(&path)) {
            Ok(text) => Some(text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => {
                return Err(anyhow::Error::from(e)
                    .context(format!("reading {path}"))
                    .into());
            }
        };
        let base = match self.repo.file_at(&req.base_version, &path) {
            Ok(base) => base,
            Err(vcs::Error::UnknownVersion(v)) => return Err(SaveError::UnknownVersion(v)),
            Err(e) => return Err(SaveError::Other(e.into())),
        };

        let (content, merged, conflict) = if current == base {
            (req.content.clone(), false, false)
        } else {
            let theirs = current.as_deref().unwrap_or("");
            let m = write::merge(base.as_deref().unwrap_or(""), &req.content, theirs);
            (m.content, true, m.conflict)
        };

        if current.is_none() && content.trim().is_empty() {
            // Nothing to create: don't make empty files for visited pages.
            let version = self.version()?;
            return Ok(SaveResult {
                version,
                content,
                path: None,
                merged,
                conflict,
                task: None,
                color: None,
            });
        }
        if current.as_deref() != Some(content.as_str()) {
            write::atomic_write(self.graph.root(), &path, &content)
                .map_err(|e| anyhow::Error::from(e).context(format!("writing {path}")))?;
            if let Some(summary) = self.graph.summarize(&path) {
                self.index
                    .write()
                    .expect("index lock poisoned")
                    .upsert(summary, &content);
            }
            tracing::info!(path, merged, conflict, "saved");
        }
        let version = self.version()?;
        Ok(SaveResult {
            version,
            task: graph::task_info(&path, &content, self.today()),
            color: graph::journal_color(&path, &content),
            content,
            path: Some(path),
            merged,
            conflict,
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
    if args.require_mount {
        mount::require_mount(&args.dir)?;
    }
    let mut state = AppState::open(&args.dir)?;
    mount::require_writable(state.repo.root())?;
    state.today_override = args.today;
    tracing::info!(
        root = %state.repo.root().display(),
        pages = state.index().pages().count(),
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
        .route("/pages/{*name}", get(view_page).put(save_page))
        .route("/journals/today", get(today_journal))
        .route("/today", get(today_date))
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
    Json(state.index().pages().map(|p| p.summary.clone()).collect())
}

async fn view_page(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
) -> Result<Json<PageData>, ApiError> {
    Ok(Json(state.page_data(&name)?))
}

async fn save_page(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
    Json(req): Json<SaveRequest>,
) -> Result<Json<SaveResult>, SaveError> {
    Ok(Json(state.save(&name, &req)?))
}

/// Today's journal (server date, D-009), whether or not its file exists.
async fn today_journal(State(state): State<Arc<AppState>>) -> Result<Json<PageData>, ApiError> {
    let title = state.graph.config().journal_title(state.today());
    Ok(Json(state.page_data(&title)?))
}

/// Today's date (server date, D-009), for the calendar, plus what the client
/// needs to open today's journal while offline (D-031).
#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct Today {
    /// ISO date (`YYYY-MM-DD`).
    pub date: String,
    /// The server's IANA time zone (e.g. `Europe/Zurich`), if known. Offline,
    /// the client computes today's date in it.
    pub timezone: Option<String>,
    /// The repo version now: the base for a journal first written offline.
    pub version: String,
    /// Journal titles from yesterday to a month ahead, so the client knows
    /// the title of an offline day's journal without the title format.
    pub journals: Vec<JournalDay>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct JournalDay {
    /// ISO date (`YYYY-MM-DD`).
    pub date: String,
    pub title: String,
}

/// Days after today covered by `Today::journals`.
const JOURNAL_DAYS_AHEAD: i64 = 31;

async fn today_date(State(state): State<Arc<AppState>>) -> Result<Json<Today>, ApiError> {
    let today = state.today();
    let config = state.graph.config();
    let journals = (-1..=JOURNAL_DAYS_AHEAD)
        .map(|d| today + chrono::Duration::days(d))
        .map(|day| JournalDay {
            date: day.format("%Y-%m-%d").to_string(),
            title: config.journal_title(day),
        })
        .collect();
    Ok(Json(Today {
        date: today.format("%Y-%m-%d").to_string(),
        timezone: timezone(std::env::var("TZ").ok(), || {
            iana_time_zone::get_timezone().ok()
        }),
        version: state.repo.current_version()?,
        journals,
    }))
}

/// The time zone `chrono::Local` uses: `$TZ` if it names one, else the
/// system's. `$TZ` values like `:/etc/localtime` defer to the system.
fn timezone(tz_env: Option<String>, system: impl FnOnce() -> Option<String>) -> Option<String> {
    match tz_env {
        Some(tz) if !tz.is_empty() && !tz.starts_with(':') => Some(tz),
        _ => system(),
    }
}

async fn list_tasks(State(state): State<Arc<AppState>>) -> Json<graph::TaskList> {
    Json(state.index().tasks(state.today()))
}

#[derive(Debug, thiserror::Error)]
pub enum SaveError {
    /// The base version can't be found (e.g. garbage-collected).
    #[error("unknown base version {0}; reload the page")]
    UnknownVersion(String),
    #[error(transparent)]
    Other(#[from] anyhow::Error),
}

impl IntoResponse for SaveError {
    fn into_response(self) -> Response {
        match self {
            Self::UnknownVersion(_) => (
                StatusCode::CONFLICT,
                Json(json!({ "error": self.to_string() })),
            )
                .into_response(),
            Self::Other(e) => ApiError(e).into_response(),
        }
    }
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

#[cfg(test)]
mod tests {
    use super::timezone;

    #[test]
    fn timezone_prefers_tz_naming_a_zone() {
        let system = || Some("Europe/Zurich".to_owned());
        assert_eq!(
            timezone(Some("Asia/Tokyo".into()), system).as_deref(),
            Some("Asia/Tokyo")
        );
        assert_eq!(
            timezone(Some(":/etc/localtime".into()), system).as_deref(),
            Some("Europe/Zurich")
        );
        assert_eq!(
            timezone(Some(String::new()), system).as_deref(),
            Some("Europe/Zurich")
        );
        assert_eq!(timezone(None, || None), None);
    }
}
