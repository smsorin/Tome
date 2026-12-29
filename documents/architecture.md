# Architecture

## Overview

```
┌──────────────────────────── Browser / PWA ────────────────────────────┐
│  SPA (Svelte + TS)                                                    │
│   ├─ Markdown renderer (markdown-it + LogSeq plugins: [[ ]], #tag)    │
│   ├─ Block editor: rendered blocks + CodeMirror 6 on the focused block│
│   ├─ IndexedDB cache (pages, journals, page list) + outbox of saves   │
│   └─ Service worker (app shell, background sync; vite-plugin-pwa)     │
└───────────────────────────────▲───────────────────────────────────────┘
                                │ HTTP JSON API (+ SSE/WebSocket for change events)
┌───────────────────────────────┴─────────── tome (Rust binary) ─────┐
│  axum HTTP server  ── embedded static assets (rust-embed)             │
│  Graph service:                                                       │
│   ├─ Scanner / parser (pulldown-cmark or comrak + custom LogSeq lexer)│
│   ├─ Index: pages, aliases, references/backlinks, (later) full-text   │
│   ├─ File watcher (notify crate) → incremental re-index               │
│   └─ Writer: atomic writes, version check                             │
│  VCS service: wraps `jj` CLI (snapshot, batched commits, merge        │
│               workspace, conflict detection)                          │
│  AI providers (crates/ai): Claude, Gemini                             │
│  Related pages: embeddings in .jj/tome/, searched in memory        │
└───────────────────────────────┬───────────────────────────────────────┘
                                │
                         LogSeq graph dir (md files) + .jj
```

## Tech stack (proposed; see decisions.md)

### Backend (Rust)
- **HTTP:** `axum` on `tokio`.
- **Static assets:** `rust-embed` (or `include_dir`) to bake the built frontend into the binary.
- **Markdown parsing (indexing):** `pulldown-cmark` for structure, plus a small custom pass for LogSeq specifics (outline blocks, `key:: value` properties, `[[ ]]`, `#tag`, `#[[ ]]`). Rendering is client-side, so the server only needs to *parse*, not render.
- **File watching:** `notify` (+ debouncer).
- **Search:** `grep` for now (D-044). Later: `tantivy` for full-text search, or a plain in-memory index.
- **jj integration:** shell out to the `jj` CLI first, since it's simple and stable for our needs. Using `jj-lib` directly is an option later, but its API is less stable.
- **CLI:** `clap`. **Logging:** `tracing`.

### Frontend
- **Svelte 5 + TypeScript + Vite**, built as a static SPA.
- **PWA:** `vite-plugin-pwa` (Workbox) for the manifest and service worker.
- **Local storage:** IndexedDB via `idb-keyval` (`web/src/lib/offline.ts`, D-030).
- **Markdown:** `markdown-it` + custom plugins for LogSeq syntax. It has to run client-side so that offline viewing works.
- **Editor:** CodeMirror 6 (Markdown mode, autocomplete for `[[` / `#`). See "Editing model" below.

Why not a Rust/WASM frontend (Leptos/Dioxus/Yew)? It's possible and would keep the project single-language, but PWA and offline tooling (service workers, IndexedDB, Workbox), editor components and mobile polish are more mature in the JS ecosystem. Since the frontend has to do real work offline (rendering, caching, queueing), we want the most mature tooling there. Recorded as D-002 and open to revisiting.

## Editing model ("current block raw, the rest rendered")
We use ready-made pieces rather than writing our own Markdown engine or editor:
- The page is split into **blocks** (bullets) by a small outline splitter. This is the only LogSeq-specific parsing we write ourselves, and it's mostly line/indent logic.
- Each block is rendered with **markdown-it** plus small plugins for `[[ ]]`/`#tag` (existing plugins can be adapted, e.g. wikilink plugins).
- The **focused block** is replaced by a **CodeMirror 6** instance showing its raw text. CodeMirror gives us undo, IME/mobile input, key bindings and autocomplete. On blur or on moving to another block, the block is re-rendered.
- Saving = splicing that block's text back into the file, so the rest of the file stays byte-for-byte. The client sends the full file (`PUT /api/pages/{name}`); splicing happens in `web/src/lib/edit.ts`. Keys and UI details are in D-027.
- The full raw-page view is one CodeMirror instance over the whole file.
- Large pages (~220 KB exists today): render blocks lazily or virtualised, since only one CodeMirror instance exists at a time.

Alternatives rejected:
- WYSIWYG editors (Milkdown, Tiptap/ProseMirror, Toast UI) re-serialize Markdown and would rewrite untouched content.
- A whole-document CodeMirror "live preview" (Obsidian-style decorations) is possible but much more custom work.

## Privacy
All frontend dependencies are bundled. There are no CDN links, web fonts from third parties or analytics. Dependencies are reviewed for network calls. The service worker only caches same-origin requests.

## Parsing consistency
Both the server (Rust, for indexing) and the client (TS, for rendering) parse references. To keep them consistent:
- Define the reference grammar in `logseq-format.md`.
- Maintain a shared set of fixture files (`tests/fixtures/*.md` + expected references JSON) that both test suites run against.
- Optionally, the server returns a pre-computed reference list with each page, so the client only does presentation.

## Settings
An optional TOML file `.tome` in the graph root, read at startup by `crates/tome/src/config.rs` (D-040), and changed from the settings page by `settings.rs` (D-058). What it sets up (`Services`) is replaced as a whole then. Secrets come from environment variables.

## Data model (server index)
Current state: the index (`crates/graph/src/index.rs`) is built at startup and updated for every page the UI writes (`Index::upsert`). Page content is always read fresh from disk, but **backlinks don't yet reflect external file changes until a restart**. The file watcher (S4) will fix that.

- **Page:** `id` (normalized lowercase name), `title` (original casing), `kind` (page | journal), `path`, `aliases`, `properties`, `version` (content hash plus mtime), `journal_date?`.
- **Block:** `page_id`, `position/path in outline`, `text range`, `properties`, `markers` (TODO…).
- **Reference:** `from_page`, `from_block`, `to_page_id`, `kind` (link | tag | property).
- Backlinks = references where `to_page_id` = this page.

## API sketch (v0)
| Method | Path | Purpose |
|---|---|---|
| GET | `/api/pages` | Page list (id, title, kind, path, journal date, journal day `color`, `edited` file mtime in Unix seconds, `mentioned` date of the latest journal mentioning it). Also feeds autocomplete and the sidebar calendar. **Implemented.** |
| GET | `/api/pages/{name}` | `PageData`: title, kind, path (null if the page has no file yet), aliases, raw content, **backlinks** grouped by source page (journals newest first, then pages), and `version` (jj commit id read at). Resolves aliases and journal titles case-insensitively. `{name}` may contain `/`. **Implemented.** |
| PUT | `/api/pages/{name}` | `SaveRequest {content, base_version, base_content?}` → `SaveResult {version, content, path, merged, conflict, task, color}`. Creates the file on first non-empty save (journal titles → `journals/`, others → `pages/`). Stale bases are merged (D-026). 409 for an unknown base version. **Implemented.** |
| POST | `/api/pages/{name}/append` | Append a block (used by quick-add / offline outbox); idempotency key |
| GET | `/api/tasks` | `TaskList`: open tasks split into `attention`, `waiting`, `blocked` and `sparks`, each with kind, next step, blocker, deadline, `days_left`, reasons and how many others it `blocks`, as of the server's date. `PageView` also carries `task` for task pages, and `blocks`. **Implemented.** |
| GET | `/api/todos?limit=N` | `TodoList`: the N most recent blocks with an open marker (`TODO`, `DOING`, `LATER`, `NOW`, `WAITING`), grouped by page like backlinks, and the `total` (D-051). **Implemented.** |
| PUT | `/api/done/{name}` | Marks a task done: moves its file from `pages/` to `done/` and returns its `PageData`. Repeating it is harmless. 409 if it isn't a task or the name is taken. **Implemented.** |
| PUT | `/api/open/{name}` | Reopens a done task: moves its file from `done/` back to `pages/`. Same answers as `/api/done/{name}`. **Implemented.** |
| PUT | `/api/rename/{name}` | `{title}`: renames a page, the pages below it and the references to them, and returns its `PageData`. 409 with the reason if it can't be. Saves and views of the old name answer with `renamed_to` (D-059). **Implemented.** |
| GET | `/api/task-names` | Lowercase names whose links open a task, mapped to its kind (`task` or `spark`): titles and aliases of open and done tasks. For the TASK and SPARK badges on links (D-036, D-045). **Implemented.** |
| GET | `/api/unwritten` | Names that are linked to but have no page yet, as first written, sorted. Without journal days, day colors and done tasks. For autocomplete (D-068). **Implemented.** |
| GET | `/api/related?q=` | Titles of up to 5 pages close in meaning to `q`, best first; empty if embeddings are off or fail (D-041). **Implemented.** |
| GET | `/api/journals?before=YYYY-MM-DD&limit=N` | Paged journal feed |
| GET | `/api/config` | Server timezone (IANA), journal filename/title formats, current repo version |
| GET | `/api/journals/today` | Today's journal per **server** date, as `PageData` (path null if it doesn't exist yet). **Implemented.** |
| GET | `/api/today` | `Today {date, timezone, version, journals}`: the **server** date for the calendar, plus its time zone, the repo version and journal titles from yesterday to a month ahead, so today's journal can be started offline (D-031). **Implemented.** |
| GET | `/api/search?q=` | `SearchResults`: the first 10 pages whose text contains `q`, each with up to 3 matching lines, and whether there are `more` (D-044). **Implemented.** |
| GET | `/api/similar?q=` | `SimilarPage[] {title, text}`: up to 10 pages and journals, best first, each with its sentence closest in meaning to `q`; empty if embeddings are off, 500 if they fail (D-046). **Implemented.** |
| GET, PUT | `/api/settings` | `.tome` as text and as a form, and the providers. PUT `{base, change: {text} or {form}}` → the same; 400 with the mistake, 409 if the file isn't `base` any more (D-058). **Implemented.** |
| GET | `/api/status` | `Status {embeddings, commits}`: how the work in the background is going. **Implemented.** |
| POST | `/api/spelling` | `{title, text}` of a block to `[{start, end, suggestions, obvious}]`: its misspelt words (D-061). **Implemented.** |
| PUT | `/api/words` | `{word}`: adds it to the words that are right, in `.tome`. **Implemented.** |
| GET, PUT | `/api/empty-bullets` | `{bullets, pages}`: how many empty bullets all notes have. PUT removes them (D-060). **Implemented.** |
| GET | `/api/logs?after=` | Log lines after the one with that id, at most 1,000. **Implemented.** |
| GET | `/api/ai` | `AiFeatures {assistant, embeddings, fragments, ranking}`: what's set up in `.tome` (D-046, D-063). **Implemented.** |
| POST | `/api/ask` | `AskRequest {question}` → `NotesAnswer {text, truncated, model}`: the assistant's answer from all the notes; 500 with the reason if there's none (D-046). **Implemented.** |
| POST | `/api/fragments` | `FragmentsRequest {title, text, parents}` → `BacklinkGroup[]`: up to 12 blocks on pages other than `title`, one per page, closest in meaning first; empty if switched off or the text is too short, 500 if embedding fails (D-063). **Implemented.** |
| POST | `/api/ranking` | `RankingRequest {text, parents, fragments}` → positions of up to 5 of the fragments, most helpful first; empty if switched off, 500 if there's no usable answer (D-063). **Implemented.** |
| GET | `/api/events` | SSE stream: page changed/created/deleted, conflicts |
| GET | `/assets/*` | Files from the graph's `assets/` dir |
| GET | `/api/conflicts` | Outstanding unresolved conflicts |

Versions are jj commit ids, opaque to the client. Every write carries `base_version`, and stale writes go through the jj merge path (offline-and-sync.md). No passwords: the network is trusted, and TLS comes from a reverse proxy. With `--approve-devices`, every route but `/api/health` and `/api/device` answers only approved devices, recognised by a cookie, and others get `403` with a code to approve them by. A request without the cookie gets `401`, and the app then asks for a token with `POST /api/device` (D-034).

## Repository layout (proposed)
```
/Cargo.toml          (workspace)
/crates/tome      (binary: server, CLI)
/crates/graph        (parsing, index — pure, well-tested)
/crates/vcs          (jj wrapper)
/crates/spell        (spelling: Hunspell dictionaries, common mistakes, raw steno; D-061)
/crates/ai           (AI providers behind the `Assistant` and `Embedder` traits, D-039)
/web                 (Svelte app; built output embedded by crates/tome)
/tests/fixtures      (shared Markdown fixtures for Rust + TS parser tests; graph/ = synthetic LogSeq graph)
/documents           (this documentation)
```

## Rust ↔ Svelte integration
- **Dev:** run `cargo run` (axum on :4747) and `npm run dev` in `web/` (Vite on :5173, proxying `/api` to :4747) for hot reload.
- **Release:** `build.rs` in `crates/tome` runs the Vite build (or a `cargo xtask dist` / `just` recipe does it), and `rust-embed` bakes `web/dist` into the binary. The result is one self-contained executable.
- **Shared types:** the API types are defined once in Rust and exported to TypeScript with `ts-rs` (or `specta`), so frontend and backend can't drift. A CI check verifies that the generated types are current.
- **Tests:** Rust integration tests spin up the server against a temp jj repo built from `tests/fixtures/graph/`. Frontend tests run with Vitest, and end-to-end tests with Playwright (later).

## Environment note
As of 2026-12-24 the dev machine has `node` but no Rust toolchain installed (`rustup` needed).
