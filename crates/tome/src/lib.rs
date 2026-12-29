//! Tome server: HTTP API + embedded web UI over a LogSeq-style graph.

pub mod ask;
mod assets;
pub mod cli;
pub mod commits;
pub mod config;
pub mod devices;
mod former;
pub mod fragments;
pub mod logs;
pub mod merge;
pub mod mount;
pub mod related;
mod rename;
pub mod search;
pub mod settings;
mod spelling;
mod store;
mod tidy;
pub mod write;

use std::collections::BTreeMap;
use std::future::Future;
use std::sync::{Arc, Mutex, RwLock};

use anyhow::Context;
use axum::{
    Json, Router,
    extract::{ConnectInfo, OriginalUri, Path, Query, Request, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post, put},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use settings::SettingsError;
use ts_rs::TS;

pub struct AppState {
    pub graph: graph::Graph,
    /// Built at startup and updated on every UI write.
    /// TODO(file watcher): refresh on external changes.
    pub index: RwLock<graph::Index>,
    pub repo: vcs::Repo,
    /// Fixed "today" for tests; otherwise the server's local date (D-009).
    pub today_override: Option<chrono::NaiveDate>,
    /// Approved devices, with `--approve-devices` (D-034); `None` answers everyone.
    pub devices: Option<devices::Devices>,
    /// What's set up in `.tome` (D-040); changes with it (D-058).
    services: RwLock<Arc<config::Services>>,
    services_changed: tokio::sync::Notify,
    /// Looks up an environment variable. Replaced in tests.
    pub env: fn(&str) -> Option<String>,
    /// Edits waiting to be committed.
    pub commits: commits::Commits,
    dictionaries: spelling::Dictionaries,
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
    /// There's no page of this name any more: it was renamed to this.
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub renamed_to: Option<String>,
}

/// Body of `PUT /api/pages/{name}`: the page's full new content.
#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct SaveRequest {
    pub content: String,
    /// The version the edited content is based on (from `PageData`).
    pub base_version: String,
    /// The text the edit started from, if it isn't the file at `base_version`:
    /// after a merge that the client hasn't shown yet, what it sent before.
    #[serde(default)]
    #[ts(optional)]
    pub base_content: Option<String>,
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
    /// The merge left something to look at: two versions of a block, one that
    /// was removed and is back, or conflict markers in `content`.
    pub conflict: bool,
    /// The task banner for `content` (`None` if the page isn't a task).
    pub task: Option<graph::TaskInfo>,
    /// The journal's day color for `content` (`None` for other pages).
    pub color: Option<String>,
    /// The page was renamed to this since `base_version`, and the edit is
    /// there. Later ones have to be sent there as well.
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub renamed_to: Option<String>,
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
            devices: None,
            services: RwLock::default(),
            services_changed: tokio::sync::Notify::new(),
            env: |name| std::env::var(name).ok(),
            commits: commits::Commits::default(),
            dictionaries: spelling::Dictionaries::default(),
            writes: Mutex::new(()),
        })
    }

    fn version(&self) -> anyhow::Result<String> {
        Ok(self.repo.current_version()?)
    }

    fn index(&self) -> std::sync::RwLockReadGuard<'_, graph::Index> {
        self.index.read().expect("index lock poisoned")
    }

    pub fn services(&self) -> Arc<config::Services> {
        self.services.read().expect("lock poisoned").clone()
    }

    /// Requests that are being answered go on with the services from before.
    pub fn set_services(&self, services: config::Services) {
        *self.services.write().expect("lock poisoned") = Arc::new(services);
        self.services_changed.notify_one();
    }

    /// Every change to the index goes through here.
    fn update_index(&self, update: impl FnOnce(&mut graph::Index)) {
        update(&mut self.index.write().expect("index lock poisoned"));
        if let Some(related) = &self.services().related {
            related.notes_changed();
        }
    }

    /// The page view for `name`, with the version it was read at. The repo
    /// is snapshotted *before* reading, so the content is at least as new
    /// as the version (a stale version only means a needless merge later).
    pub fn page_data(&self, name: &str) -> anyhow::Result<PageData> {
        let version = self.version()?;
        let page = self.graph.view(&self.index(), name, self.today())?;
        let renamed_to = match page.path {
            Some(_) => None,
            None => rename::Renamed::load(self.repo.root())?
                .get(name)
                .map(|r| r.to.clone()),
        };
        Ok(PageData {
            page,
            version,
            renamed_to,
        })
    }

    /// Saves an edit of page `name` made on top of `base_version`.
    ///
    /// If the file hasn't changed since then, the content is written as is.
    /// Otherwise it's merged with the current file: the client's changes
    /// are applied on top of what's there now, and where they overlap, both
    /// versions are kept (D-011, D-026, D-055).
    pub fn save(&self, name: &str, req: &SaveRequest) -> Result<SaveResult, SaveError> {
        let _guard = self.writes.lock().expect("write lock poisoned");
        let renamed = self.renamed_since(name, &req.base_version)?;
        let path = self
            .graph
            .file_for(&self.index(), renamed.as_ref().map_or(name, |r| &r.to))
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
        // A task marked done or reopened since then was in the other directory.
        let elsewhere = match path.split_once('/') {
            _ if renamed.is_some() => renamed.as_ref().map(|r| r.path.clone()),
            Some((graph::DONE_DIR, file)) => Some(format!("pages/{file}")),
            Some(("pages", file)) => Some(format!("{}/{file}", graph::DONE_DIR)),
            _ => None,
        };
        let base = match &req.base_content {
            Some(text) => Ok(Some(text.clone())),
            None => match (self.repo.file_at(&req.base_version, &path), elsewhere) {
                (Ok(None), Some(old)) => self.repo.file_at(&req.base_version, &old),
                (base, _) => base,
            },
        };
        let base = match base {
            Ok(base) => base,
            Err(vcs::Error::UnknownVersion(v)) => return Err(SaveError::UnknownVersion(v)),
            Err(e) => return Err(SaveError::Other(e.into())),
        };

        let (content, merged, conflict) = if current == base {
            (req.content.clone(), false, false)
        } else {
            let theirs = current.as_deref().unwrap_or("");
            let m = merge::merge(base.as_deref().unwrap_or(""), &req.content, theirs);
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
                renamed_to: None,
            });
        }
        if current.as_deref() != Some(content.as_str()) {
            write::atomic_write(self.graph.root(), &path, &content)
                .map_err(|e| anyhow::Error::from(e).context(format!("writing {path}")))?;
            if let Some(summary) = self.graph.summarize(&path) {
                self.update_index(|index| index.upsert(summary, &content));
            }
            self.commits.edited([path.as_str()]);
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
            renamed_to: renamed.map(|r| r.to),
        })
    }

    /// Marks the task `name` done: moves its file, unchanged, from `pages/`
    /// to `done/` and out of the index. Fine to repeat on a done task.
    pub fn mark_done(&self, name: &str) -> Result<PageData, MoveError> {
        let _guard = self.writes.lock().expect("write lock poisoned");
        let refuse = |why: String| Err(MoveError::Refused(why));
        let page = self
            .graph
            .view(&self.index(), name, self.today())
            .map_err(anyhow::Error::from)?;
        let title = page.title;
        let (Some(path), Some(task)) = (page.path, page.task) else {
            return refuse(format!("{title} isn't a task"));
        };
        if task.state != graph::task::TaskState::Done {
            let Some(file) = path.strip_prefix("pages/") else {
                return refuse(format!("{title} is a journal"));
            };
            let id = title.to_lowercase();
            let taken = self
                .graph
                .find_done(&title)
                .map_err(anyhow::Error::from)?
                .map(|(other, _)| other)
                // Out of the index, the title would open that page instead.
                .or_else(|| {
                    let index = self.index();
                    let mut others = index.pages().filter(|p| p.summary.path != path);
                    others
                        .find(|p| p.aliases.iter().any(|a| a.trim().to_lowercase() == id))
                        .map(|p| p.summary.title.clone())
                });
            if let Some(other) = taken {
                return refuse(format!("the page {other} already goes by that name"));
            }
            let to = format!("{}/{file}", graph::DONE_DIR);
            self.move_file(&path, &to)?;
            self.commits.edited([to.as_str()]);
            self.update_index(|index| index.remove(&path));
            tracing::info!(path, "marked done");
        }
        Ok(self.page_data(&title)?)
    }

    /// Reopens the done task `name`: the reverse of [`Self::mark_done`].
    /// Fine to repeat on an open task.
    pub fn reopen(&self, name: &str) -> Result<PageData, MoveError> {
        let _guard = self.writes.lock().expect("write lock poisoned");
        let refuse = |why: String| Err(MoveError::Refused(why));
        let page = self
            .graph
            .view(&self.index(), name, self.today())
            .map_err(anyhow::Error::from)?;
        let title = page.title;
        let (Some(path), Some(task)) = (page.path, page.task) else {
            return refuse(format!("{title} isn't a task"));
        };
        if task.state == graph::task::TaskState::Done {
            let file = path.rsplit('/').next().expect("split gives a part");
            let to = format!("pages/{file}");
            // Reached by an alias, while its title opens another page.
            let other = self
                .index()
                .resolve(&title)
                .map(|p| p.summary.title.clone());
            if let Some(other) = other {
                return refuse(format!("the page {other} already goes by that name"));
            }
            // Added by hand, so not indexed yet: never overwrite it.
            if self.graph.root().join(&to).exists() {
                return refuse(format!("{to} already exists"));
            }
            self.move_file(&path, &to)?;
            self.commits.edited([to.as_str()]);
            let summary = self.graph.summarize(&to).expect("a .md file in pages/");
            self.update_index(|index| index.upsert(summary, &page.content));
            tracing::info!(path, "reopened");
        }
        Ok(self.page_data(&title)?)
    }

    /// Moves a file within the graph, creating the target's directory.
    fn move_file(&self, from: &str, to: &str) -> anyhow::Result<()> {
        let (source, target) = (self.graph.root().join(from), self.graph.root().join(to));
        let dir = target.parent().expect("a file path has a parent");
        std::fs::create_dir_all(dir)
            .and_then(|()| std::fs::rename(source, &target))
            .with_context(|| format!("moving {from} to {to}"))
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
    former::move_old_names(state.repo.root())?;
    state.today_override = args.today;
    let config = config::Config::load(state.repo.root())?;
    state.set_services(config.connect(state.env, &state.services())?);
    if args.approve_devices {
        state.devices = Some(devices::Devices::open(state.repo.root())?);
    }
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

    let state = Arc::new(state);
    tokio::spawn(related::run(state.clone()));
    let committing = tokio::spawn(commits::run(state.clone()));
    let app = router(state.clone()).into_make_service_with_connect_info::<std::net::SocketAddr>();
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown)
        .await?;
    committing.abort();
    tokio::task::spawn_blocking(move || state.commit_edits()).await?;
    tracing::info!("shut down");
    Ok(())
}

pub fn router(state: Arc<AppState>) -> Router {
    // Everything but /health and /device is for approved devices only (D-034).
    let api = Router::new()
        .route("/pages", get(list_pages))
        .route("/pages/{*name}", get(view_page).put(save_page))
        .route("/done/{*name}", put(mark_done))
        .route("/open/{*name}", put(reopen))
        .route("/rename/{*name}", put(rename_page))
        .route("/journals/today", get(today_journal))
        .route("/today", get(today_date))
        .route("/tasks", get(list_tasks))
        .route("/todos", get(list_todos))
        .route("/task-names", get(list_task_names))
        .route("/unwritten", get(list_unwritten))
        .route("/related", get(related_pages))
        .route("/search", get(search_notes))
        .route("/similar", get(similar_pages))
        .route("/ai", get(ai_features))
        .route("/ask", post(ask_notes))
        .route("/fragments", post(find_fragments))
        .route("/ranking", post(rank_fragments))
        .route("/settings", get(get_settings).put(save_settings))
        .route("/status", get(get_status))
        .route("/spelling", post(check_spelling))
        .route("/words", put(add_word))
        .route(
            "/empty-bullets",
            get(count_empty_bullets).put(remove_empty_bullets),
        )
        .route("/logs", get(get_logs))
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            approved_devices,
        ))
        .route("/device", post(issue_device_token))
        .route("/health", get(health))
        .fallback(|| async { StatusCode::NOT_FOUND });

    Router::new()
        .fallback(assets::serve::<assets::WebDist>)
        .layer(middleware::from_fn_with_state(
            state.clone(),
            log_pages_without_token,
        ))
        .nest("/api", api)
        .with_state(state)
}

/// Lets only approved devices through, with `--approve-devices`. Every
/// answer sets the device cookie again, so it lives as long as it's used.
async fn approved_devices(
    State(state): State<Arc<AppState>>,
    req: Request,
    next: Next,
) -> Response {
    let Some(devices) = &state.devices else {
        return next.run(req).await;
    };
    let headers = req.headers();
    let Some(token) = device_token(headers) else {
        // The request's own URI lacks the /api it's nested under.
        let uri = req.extensions().get::<OriginalUri>();
        let path = uri.map_or(req.uri().path(), |u| u.0.path());
        log_no_token(headers, path, "API request without a token");
        let body = json!({ "error": "no device token" });
        return (StatusCode::UNAUTHORIZED, Json(body)).into_response();
    };
    let https = is_https(headers);
    let peer = req
        .extensions()
        .get::<ConnectInfo<std::net::SocketAddr>>()
        .map(|c| c.0.ip().to_string());
    // Behind a reverse proxy, the peer is the proxy.
    let client = header_str(headers, "x-forwarded-for")
        .and_then(|v| v.split(',').next())
        .map(|v| v.trim().to_owned())
        .or(peer)
        .unwrap_or_default();
    let agent = header_str(headers, "user-agent")
        .unwrap_or_default()
        .to_owned();
    let now = chrono::Utc::now().timestamp();
    let mut resp = match devices.check(&token, &client, &agent, now) {
        Ok(devices::Access::Allowed) => next.run(req).await,
        Ok(devices::Access::Denied { code }) => {
            tracing::info!(code, client, "device not approved");
            (
                StatusCode::FORBIDDEN,
                Json(json!({ "error": "device not allowed", "code": code })),
            )
                .into_response()
        }
        Err(e) => ApiError(e).into_response(),
    };
    resp.headers_mut()
        .append(header::SET_COOKIE, device_cookie(&token, https));
    resp
}

/// Hands a device its token, if it has none. Nothing else does (D-034):
/// browsers sometimes leave the cookie out, and a new token in the answer
/// would replace an approved one for good. The app asks once, when the API
/// answers that there's no token. Taking only JSON keeps out forms on other
/// sites, which are sent without the cookie too.
async fn issue_device_token(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(_): Json<serde_json::Value>,
) -> Response {
    let mut resp = StatusCode::NO_CONTENT.into_response();
    if state.devices.is_some() && device_token(&headers).is_none() {
        log_no_token(&headers, "/api/device", "new device token issued");
        resp.headers_mut().append(
            header::SET_COOKIE,
            device_cookie(&devices::new_token(), is_https(&headers)),
        );
    }
    resp
}

/// Logs page loads without a device token: a clue if a device loses its
/// approval. Not other files: browsers always fetch some without cookies.
async fn log_pages_without_token(
    State(state): State<Arc<AppState>>,
    req: Request,
    next: Next,
) -> Response {
    let headers = req.headers();
    if state.devices.is_some()
        && header_str(headers, "accept").is_some_and(|v| v.contains("text/html"))
        && device_token(headers).is_none()
    {
        log_no_token(headers, req.uri().path(), "page loaded without a token");
    }
    next.run(req).await
}

/// The query is left out by the callers: it can hold text from the notes.
fn log_no_token(headers: &HeaderMap, path: &str, what: &str) {
    let agent = devices::short_agent(header_str(headers, "user-agent").unwrap_or_default());
    let site = header_str(headers, "sec-fetch-site").unwrap_or("unknown");
    tracing::info!(path, site, agent, "{what}");
}

fn is_https(headers: &HeaderMap) -> bool {
    header_str(headers, "x-forwarded-proto") == Some("https")
}

fn header_str<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name).and_then(|v| v.to_str().ok())
}

/// The device token from the request's cookies, if it has a valid one.
fn device_token(headers: &HeaderMap) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|c| c.trim().split_once('='))
        .find(|(name, value)| *name == devices::COOKIE && devices::valid_token(value))
        .map(|(_, value)| value.to_owned())
}

/// Browsers cap cookies at 400 days; each API answer renews it.
const COOKIE_MAX_AGE: u32 = 400 * 24 * 3600;

fn device_cookie(token: &str, https: bool) -> HeaderValue {
    let secure = if https { "; Secure" } else { "" };
    let cookie = format!(
        "{}={token}; Path=/; Max-Age={COOKIE_MAX_AGE}; HttpOnly; SameSite=Lax{secure}",
        devices::COOKIE
    );
    HeaderValue::from_str(&cookie).expect("tokens are hex")
}

/// Runs a subcommand (`tome devices …`), writing its output to `out`.
pub fn command(cmd: cli::Command, out: &mut dyn std::io::Write) -> anyhow::Result<()> {
    let cli::Command::Devices { dir, action } = cmd;
    let repo = vcs::Repo::open(&dir)?;
    let root = repo.root();
    let now = chrono::Utc::now().timestamp();
    match action.unwrap_or(cli::DeviceAction::List) {
        cli::DeviceAction::List => devices::list(root, now, out),
        cli::DeviceAction::Allow { code, name } => {
            devices::allow(root, &code, &name, now)?;
            writeln!(
                out,
                "Approved {}. Reload the page on the device.",
                name.trim()
            )?;
            Ok(())
        }
        cli::DeviceAction::Revoke { name } => {
            devices::revoke(root, &name)?;
            writeln!(out, "Revoked {}.", name.trim())?;
            Ok(())
        }
    }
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

async fn mark_done(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
) -> Result<Json<PageData>, MoveError> {
    Ok(Json(state.mark_done(&name)?))
}

async fn reopen(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
) -> Result<Json<PageData>, MoveError> {
    Ok(Json(state.reopen(&name)?))
}

/// Body of `PUT /api/rename/{name}`.
#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct RenameRequest {
    pub title: String,
}

async fn rename_page(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
    Json(req): Json<RenameRequest>,
) -> Result<Json<PageData>, MoveError> {
    Ok(Json(state.rename(&name, &req.title)?))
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

/// Query string of `/api/todos`.
#[derive(Debug, Deserialize)]
struct TodoQuery {
    limit: usize,
}

/// The `limit` most recent open to-dos (`TODO`, `LATER`, ...) in the notes.
async fn list_todos(
    State(state): State<Arc<AppState>>,
    Query(TodoQuery { limit }): Query<TodoQuery>,
) -> Json<graph::TodoList> {
    let day_of = |secs| {
        let time = chrono::DateTime::from_timestamp(secs, 0)?;
        Some(time.with_timezone(&chrono::Local).date_naive())
    };
    Json(graph::TodoList::new(&state.index(), limit, day_of))
}

/// Lowercase names whose links open a task, and its kind, for the TASK and
/// SPARK badges on links.
async fn list_task_names(
    State(state): State<Arc<AppState>>,
) -> Json<BTreeMap<String, graph::TaskKind>> {
    Json(state.graph.task_names(&state.index()))
}

/// Names that are linked to but have no page yet, for autocomplete.
async fn list_unwritten(State(state): State<Arc<AppState>>) -> Json<Vec<String>> {
    Json(state.graph.unwritten(&state.index()))
}

/// Query string of `/api/related`, `/api/search` and `/api/similar`.
#[derive(Debug, Deserialize)]
struct TextQuery {
    q: String,
}

/// Titles of pages close in meaning to `q`, best first. Empty if embeddings
/// aren't set up, or if the provider fails: these are only suggestions.
async fn related_pages(
    State(state): State<Arc<AppState>>,
    Query(TextQuery { q }): Query<TextQuery>,
) -> Json<Vec<String>> {
    let Some(related) = &state.services().related else {
        return Json(Vec::new());
    };
    Json(related.search(&q).await.unwrap_or_else(|e| {
        tracing::warn!("finding related pages failed: {e:#}");
        Vec::new()
    }))
}

/// The first pages whose text contains `q` (D-044).
async fn search_notes(
    State(state): State<Arc<AppState>>,
    Query(TextQuery { q }): Query<TextQuery>,
) -> Result<Json<search::SearchResults>, ApiError> {
    Ok(Json(search::search(&state.graph, &q).await?))
}

/// The pages and journals with a sentence close in meaning to `q`, best first
/// (D-046). Empty if embeddings aren't set up.
async fn similar_pages(
    State(state): State<Arc<AppState>>,
    Query(TextQuery { q }): Query<TextQuery>,
) -> Result<Json<Vec<related::SimilarPage>>, ApiError> {
    Ok(Json(match &state.services().related {
        Some(related) => related.similar(&q).await?,
        None => Vec::new(),
    }))
}

/// Which AI features are set up in `.tome`, for the search page.
#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct AiFeatures {
    /// `/api/ask` answers questions.
    pub assistant: bool,
    /// `/api/similar` finds pages by meaning.
    pub embeddings: bool,
    /// `/api/fragments` finds what's related to a block.
    pub fragments: bool,
    /// `/api/ranking` picks the most helpful ones.
    pub ranking: bool,
}

async fn ai_features(State(state): State<Arc<AppState>>) -> Json<AiFeatures> {
    let services = state.services();
    Json(AiFeatures {
        assistant: services.assistant.is_some(),
        embeddings: services.related.is_some(),
        fragments: services.fragments,
        ranking: services.ranking.is_some(),
    })
}

/// Body of `POST /api/ask`.
#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct AskRequest {
    pub question: String,
}

/// Answers a question from all the notes (D-046). A POST with a JSON body, so
/// that other websites can't make a browser send it: each one costs money.
async fn ask_notes(
    State(state): State<Arc<AppState>>,
    Json(req): Json<AskRequest>,
) -> Result<Json<ask::NotesAnswer>, ApiError> {
    Ok(Json(ask::ask(&state, &req.question).await?))
}

/// Fragments of other notes related to the block being written (D-063).
async fn find_fragments(
    State(state): State<Arc<AppState>>,
    Json(req): Json<fragments::FragmentsRequest>,
) -> Result<Json<Vec<graph::index::BacklinkGroup>>, ApiError> {
    Ok(Json(fragments::find(&state, &req).await?))
}

/// The most helpful of them. Each request costs a little money.
async fn rank_fragments(
    State(state): State<Arc<AppState>>,
    Json(req): Json<fragments::RankingRequest>,
) -> Result<Json<Vec<usize>>, ApiError> {
    Ok(Json(fragments::rank(&state, &req).await?))
}

async fn get_settings(
    State(state): State<Arc<AppState>>,
) -> Result<Json<settings::Settings>, ApiError> {
    Ok(Json(state.settings()?))
}

async fn save_settings(
    State(state): State<Arc<AppState>>,
    Json(req): Json<settings::SettingsRequest>,
) -> Result<Json<settings::Settings>, SettingsError> {
    Ok(Json(state.save_settings(&req)?))
}

async fn get_status(
    State(state): State<Arc<AppState>>,
) -> Result<Json<settings::Status>, ApiError> {
    Ok(Json(state.status()?))
}

/// The misspelt words in a block (D-061); none if that's switched off.
async fn check_spelling(
    State(state): State<Arc<AppState>>,
    Json(req): Json<spelling::SpellingRequest>,
) -> Result<Json<Vec<spelling::Misspelling>>, ApiError> {
    // Reads dictionaries, and takes a while for a long text.
    let check = move || state.misspellings(&req.title, &req.text);
    Ok(Json(tokio::task::spawn_blocking(check).await?))
}

/// Body of `PUT /api/words`.
#[derive(Deserialize)]
struct AddWord {
    word: String,
}

async fn add_word(
    State(state): State<Arc<AppState>>,
    Json(AddWord { word }): Json<AddWord>,
) -> Result<Json<()>, SettingsError> {
    state.add_word(&word).map(Json)
}

async fn count_empty_bullets(
    State(state): State<Arc<AppState>>,
) -> Result<Json<tidy::EmptyBullets>, ApiError> {
    Ok(Json(state.empty_bullets()?))
}

/// Removes them. A PUT, so that other websites can't make a browser send it.
async fn remove_empty_bullets(
    State(state): State<Arc<AppState>>,
) -> Result<Json<tidy::EmptyBullets>, ApiError> {
    Ok(Json(state.remove_empty_bullets()?))
}

/// Query string of `/api/logs`: the id of the last line the client has.
#[derive(Debug, Deserialize)]
struct LogsQuery {
    #[serde(default)]
    after: i64,
}

async fn get_logs(Query(LogsQuery { after }): Query<LogsQuery>) -> Json<Vec<logs::LogLine>> {
    Json(logs::LOGS.after(after))
}

/// The Unix time of a moment around now.
fn unix_time(moment: tokio::time::Instant) -> i64 {
    let now = tokio::time::Instant::now();
    let ahead = moment.saturating_duration_since(now).as_secs_f64();
    let behind = now.saturating_duration_since(moment).as_secs_f64();
    chrono::Utc::now().timestamp() + (ahead - behind).round() as i64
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

#[derive(Debug, thiserror::Error)]
pub enum MoveError {
    /// Not something that can be marked done, reopened or renamed.
    #[error("{0}")]
    Refused(String),
    #[error(transparent)]
    Other(#[from] anyhow::Error),
}

impl IntoResponse for MoveError {
    fn into_response(self) -> Response {
        match self {
            Self::Refused(why) => {
                (StatusCode::CONFLICT, Json(json!({ "error": why }))).into_response()
            }
            Self::Other(e) => ApiError(e).into_response(),
        }
    }
}

impl IntoResponse for SettingsError {
    fn into_response(self) -> Response {
        let status = match self {
            Self::Invalid(_) => StatusCode::BAD_REQUEST,
            Self::Changed => StatusCode::CONFLICT,
            Self::Other(e) => return ApiError(e).into_response(),
        };
        (status, Json(json!({ "error": self.to_string() }))).into_response()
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
