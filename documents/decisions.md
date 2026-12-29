# Decision log

Format: ID, date, status, decision, rationale. Statuses: **accepted**, **proposed** (Claude's suggestion, pending user OK), **superseded**.

## D-001 — Backend in Rust (2026-12-24, accepted)
The user requirement: a single binary started in the notes directory.

## D-002 — Frontend: Svelte + TypeScript SPA, embedded in the binary (2026-12-24, accepted)
- Svelte 5 + Vite + TS, `vite-plugin-pwa`, IndexedDB, markdown-it, CodeMirror 6.
- Rationale: offline-first PWA work (service worker, IndexedDB, background sync), editor components and mobile UX are most mature in JS/TS. Svelte keeps the bundle small and the code simple.
- Alternative considered: Leptos (Rust/WASM) for a single-language codebase. Rejected for now over PWA/editor ecosystem maturity and bundle size on mobile.

## D-003 — HTTP server: axum + tokio, assets via rust-embed (2026-12-24, proposed)

## D-004 — Rendering is client-side; server only parses for indexing (2026-12-24, proposed)
Rationale: offline viewing requires client-side rendering anyway, so it's better not to have two renderers. Shared fixtures keep the Rust and TS reference parsers in agreement.

## D-005 — Files are the source of truth; no database (2026-12-24, proposed)
The index is in-memory and rebuilt on start, with an on-disk cache possible later if startup gets slow.

## D-006 — jj via CLI first (2026-12-24, proposed)
Shell out to `jj`. Revisit `jj-lib` if performance or control requires it.

## D-007 — LogSeq block references not supported (2026-12-24, accepted)
`((uuid))`, embeds and queries are shown as literal text and preserved on write.

## D-008 — No authentication; TLS via reverse proxy (2026-12-24, accepted; amended by D-034)
The network is trusted (LAN/VPN). The server speaks plain HTTP behind a user-managed reverse proxy. There are still no passwords or user accounts, but with `--approve-devices` only approved devices get in (D-034).

## D-009 — Server date is authoritative (2026-12-24, accepted)
"Today" and all timestamps use the server's timezone. The client gets it from `/api/config` and uses it offline.

## D-010 — Batched auto-commits (2026-12-24, accepted)
Commit after 10 min idle or 1 h of continuous editing. The message lists file names. ~~Only UI-written paths are committed.~~ (Everything is: D-052.)

## D-011 — Client tracks the jj version; stale edits are merged (2026-12-24, accepted; merge mechanics amended by D-026)
Offline/stale edits are applied on top of the client's base version and merged with the current state. If it's clean, it's applied silently. If it conflicts, the file is left conflicted and the user is notified.

## D-012 — Autosave; block-based inline editing (2026-12-24, accepted)
The current block is raw and the rest is rendered. A whole-page raw toggle is available. Built from ready-made pieces: markdown-it for rendering, CodeMirror 6 for editing.

## D-013 — Don't touch files we don't edit (2026-12-24, accepted)
Unsupported syntax is shown raw and preserved. The goal is to move off LogSeq eventually.

## D-014 — Privacy: nothing leaves the server and user devices (2026-12-24, accepted)
All assets are bundled, with no third-party network calls. The future AI integration is the only, opt-in exception.

## D-015 — Search indexes deferred (2026-12-24, accepted)
The MVP has page-name search only. Indexes come as a later feature, but must scale to 10–100× the reference graph.

## D-016 — No quick-add; Today opens the page instantly (2026-12-24, accepted)
Today drops the user into today's journal with the cursor ready. Offline with no cached copy, it shows an empty page and reconciles later via the jj merge path. No templates.

## D-017 — Minimal UI, sidebar on desktop (2026-12-24, accepted)
Small, efficient visuals. Detailed UI is decided per feature.

## D-018 — AI: provider-agnostic, Claude and Gemini (2026-12-24, accepted)
Server-side only. Sending notes (or parts) to the provider for AI requests is accepted. Amended by D-041: with embeddings turned on, all notes are sent, not just those needed for a request. Amended by D-046: a question to the assistant sends all notes.

## D-019 — Project name stays "Tracker" (2026-12-24, replaced by D-067)

## D-020 — Real notes directory is off limits (2026-12-24, accepted)
Never modify or run against `../Journals`. Use synthetic fixtures and temp repos.

## D-021 — Network defaults (2026-12-24, accepted)
Default `127.0.0.1:4747`. `--listen-all` / `--bind` to expose it. The proxy serves the app at the root of its own domain.

## D-022 — History & push (2026-12-24, accepted; push dropped by D-033)
Auto-commits go into the main history (the `main` bookmark advances). Conflicted files are committed as-is. ~~A daily push to the remote, never forced.~~

## D-023 — Non-jj directory: refuse to start (2026-12-24, accepted)
Print a hint and never initialise a repo automatically.

## D-024 — Testing policy: >95% coverage, visual regression tests (2026-12-24, accepted)
Coverage is measured for Rust (cargo-llvm-cov) and the frontend (Vitest + v8) and must stay above 95% line coverage. The UI has Playwright screenshot-based visual regression tests (desktop + mobile) against the fixture graph. The user reviews UI changes through screenshots rather than code. Details for agents are in `CLAUDE.md`.

## D-025 — Task pages (2026-12-24, accepted)
Extended by D-045 (blockers and sparks), D-047 (deadline formats) and D-050 (deadlines in words).
- A task is marked by page properties: `type:: task`, `next::`, `deadline:: YYYY-MM-DD`.
- Waiting = a next step plus a deadline that hasn't passed (today counts). Everything else needs attention, including a next step without a deadline.
- Done = the file is moved to `done/`, which isn't indexed, but links still open done tasks.
- Read-only in this first version. The server has a hidden `--today` flag so tests can pin the date.

## D-026 — Stale edits: base from jj, three-way merge in the server (2026-12-24, proposed)
Amends D-011, which planned a rebase in a server-owned jj workspace.
- Versions are still jj commit ids (of the working-copy commit `@`, snapshotted on every read and write). A save carries `base_version`. The server reads the file at that version with `jj file show`, which works for old `@` commits after they're rewritten and has no side effects.
- If the file on disk still equals the base, the content is written as is. Otherwise the server merges the client's content with the current file against the base (`diffy`, diff3 algorithm, the same rules as git: changes to the same or adjacent lines conflict). A clean merge is written silently. **Since D-055,** what conflicts by line is then merged by block and by word, so few conflicts are left. A conflict writes the file with git-style markers labelled `your edit` / `saved version`, and the UI shows a conflict banner and the raw editor.
- Why not the jj workspace: a spike showed that `jj new <old @ commit>` makes that hidden commit visible again as a divergent change in the user's repo, which the server would then have to clean up, with risk around the user's own concurrent jj use. A workspace also needs a checkout. The in-process merge has no side effects on the repo, costs one `jj file show`, and is easy to test.
- Consequence: the conflict is plain text in the file, not a jj-native conflict. It's committed like any other text (V3) and fixed by editing.

## D-027 — Editing UI (2026-12-24, proposed)
- **Block editing:** clicking a block replaces it with a CodeMirror 6 editor over its raw text (bullet and indentation removed, property lines included). The cursor goes where the click was: the rendered text before the click point is matched character by character against the raw text, skipping markup that didn't render (`[[`, `**`, a link's URL, …). Page properties and preambles are edited as raw lines. Saving splices only the edited block's lines back. Unchanged lines keep their exact bytes, even with odd indentation.
- **Keys (blocks only):** Enter splits the block at the cursor (the new block becomes the first child if the block has children). Tab/Shift-Tab indent/outdent the block with its children. Outdenting makes the following siblings its children (LogSeq's default). Backspace at the start merges into the previous block in file order. Arrow up/down on the first/last line, as shown, move to the previous/next block, and Page Up/Page Down do so from anywhere (D-066). Escape or a click elsewhere stops editing. (Escape first closes an open autocomplete popup; it isn't swallowed by a lookup still pending just after typing.) Shift-Enter is a newline in the block.
- **Phones:** while editing, a toolbar with Outdent / Indent / Done sticks to the bottom of the screen, because phone keyboards have no Tab. Today is in the mobile top bar (J1).
- **Autosave:** 1 s after typing stops, on leaving a block, and when the page is hidden or closed. One save at a time. Autosaving never changes the page while it is edited, not even to show a merge with changes made elsewhere (D-056): a new line or a half-typed property name stays as typed, and the page is only re-read into blocks when the editor is left. A status (Unsaved / Saving… / Saved / merged / conflict / error) is shown next to the title.
- **New pages and Today:** a missing page offers "Click to start writing". Today (`/today`) opens the server's today journal with the cursor in a new empty block at the end. An empty block added this way that nothing is typed into is dropped again, so visiting doesn't create files or empty bullets. Files are created by the first save with content. Journal titles map to `journals/yyyy_MM_dd.md`, and other names to `pages/` with `/` → `___` and unsafe characters `%`-encoded.
- **Autocomplete (R7):** `[[` and `#` complete page names from the page list, refreshed when a save creates a page. Since D-068, also names without a page.
- **Task banner (T6):** clicking it edits the page properties, where the task's keys are, in place of the banner; clicking Next or Deadline puts the cursor at the end of that line. Saves return the task info recomputed from the saved content (`SaveResult.task`), so the banner is current straight away.
- Not done yet: undo across blocks (CodeMirror's undo is per block), drag and drop, and collapsing blocks. (Marking a task done: D-037.)

## D-028 — Journals as a calendar, day colors (2026-12-24, proposed)
- The sidebar's list of journals is replaced by a month calendar (J4): weeks start on Monday, month names are English (no locale dependence), today comes from `GET /api/today` (server date, D-009; the browser's date until it arrives). Today's cell is filled with the button color; days with a journal are tinted and link to it; today without a journal links to `/today`. Journals whose file name isn't a date can't be placed, so they're listed with the pages.
- Day colors (J7) are computed in `graph` (`day_color`, journals only) and travel in `PageSummary.color`, `PageView.color` and `SaveResult.color`, so an edit recolors the header and the calendar right away. Only hex colors and letter-only names are accepted, so the value can go into a CSS custom property safely. The header and calendar mix the color with the background (`color-mix`), so text stays readable in both themes.
- Not done yet: jumping to a typed date, and a calendar cell for days without a journal other than today (opening a past day's empty journal needs its title, which only the server knows).

## D-029 — "Recent" page order: file mtime and journal mentions (2026-12-24, proposed)
- A page's last edit is its file's modification time, not jj history: it costs one `stat` per file, while walking history for every page would be slow on a large graph. Tome's own saves update it. A change pulled from elsewhere updates it when jj rewrites the file; a fresh checkout gives every file the same time, and then journal mentions decide the order.
- A mention counts by the **journal's date**, not when it was written (the user's choice), so writing about a page in yesterday's journal ranks it by yesterday. Only journals count: mentions in other pages don't, so editing a hub page doesn't bump everything it links to. Aliases count as mentions of their page.
- Recent is the default order (the user's choice); the toggle switches to names.
- Edit and mention are compared by day (the edit in the browser's time zone); on the same day, the later edit comes first, then the name. A save marks the page as just edited in the open list; new mentions show after the next page-list load.

## D-030 — Offline, step 1: installable app, shell and read cache (2026-12-24, proposed)
- **Service worker:** `vite-plugin-pwa` (Workbox, `generateSW`) precaches the built files (~820 KB, fonts included) and answers navigations with `index.html`, so the app opens with no network (O3). It doesn't touch `/api`. Workbox's runtime is emitted into `dist/` and served by the binary; nothing is loaded from elsewhere. Installable with a manifest (`start_url` `/today`) and PNG icons rendered from the logo by `web/scripts/icons.mjs` (O2).
- **Updates never reload on their own** (`registerType: 'prompt'`): a new version waits, and the app shows "A new version of Tome is ready. Reload", so an update can't interrupt typing.
- **API data is cached by the app, not the service worker:** `lib/offline.ts` keeps the last response of every GET in IndexedDB (`idb-keyval`), keyed by path (pages by lower-cased name and by title). Offline, the API client returns the copy; with no copy, the page says it isn't saved on this device yet. Keeping this in the app keeps it testable and lets it know a copy's version, which offline edits will need as their base. Saves update the copy. The page list, tasks and every opened page are kept, plus the journals of the last 14 days, fetched in the background after the page list (O4). The newest 500 entries are kept.
- **Offline means "the server can't be reached"**, not `navigator.onLine`: a failed request or a proxy's 502–504 sets it, any answer clears it. While offline the app pings `/api/health` every 15 s, on the browser's `online` event (and 1 s after it, for requests that were still failing) and when shown again; once back, it reloads the page list. A notice above the page says it's offline (O6).
- "Today" offline uses the copy only if it is from the device's date. The server's date (`/api/today`) isn't answered from a copy.
- Step 2 (offline edits) is D-031.

## D-031 — Offline, step 2: the outbox (2026-12-24, proposed)
- **Write-ahead, not only offline:** every save is stored in the outbox (IndexedDB) before it's sent, and deleted only when the server acknowledges that exact save. That covers a closed tab or a crash during a save, not just being offline (N2). It costs one small IndexedDB write per save.
- **One entry per page** (latest content + base version), not a log of edits: saves carry the full file, so the latest contains the rest, and re-sending is idempotent through the three-way merge. Hence no idempotency keys.
- **Who sends:** an open page's Saver sends its own entry (and adopts the new version as usual); the background sync (`syncAll`, at start and on reconnect) sends the entries of pages that aren't open. Both sending the same entry is harmless.
- **What the user sees:** "Saved on this device" as the save status; the offline notice counts pages waiting to sync; a background sync that conflicted, or that the server refused, gets a notice with a link and a Dismiss button. Refused entries stay in the outbox.
- **Today offline (J3):** `/api/today` now also returns the server's time zone (D-009), the repo version, and journal titles for yesterday to a month ahead, so the client can name and base today's journal without reimplementing the title format. The app asks the browser to persist its storage (`navigator.storage.persist`) on the first save.
- Known limit: the same day's journal started offline on two devices (or offline and on the desktop) both add to an empty file, and the merge conflicts. Both versions were kept between markers. *(Resolved by D-055.)*

## D-032 — Docker image; the notes must be a mounted volume (2026-12-24, proposed)
- **Image:** a multi-stage `Dockerfile` builds the UI (node), jj (`cargo install jj-cli --locked`, pinned by `JJ_VERSION`, so nothing prebuilt is downloaded) and the server, into a `debian:trixie-slim` runtime with only the two binaries and `tzdata`. `compose.yaml` is an example. `make docker` builds it; `make docker-test` (`docker/test.sh`, not part of `make check` because it needs a Docker daemon and a long build) checks the refusals below and that a mounted fixture copy is served.
- **The notes are never inside the container.** There is no `VOLUME` (an anonymous volume would let it start with notes that vanish with it). The entrypoint is `tome --require-mount --bind 0.0.0.0` with working directory `/notes`; arguments to `docker run` are appended, so they can't drop the check. `--require-mount` refuses to start unless DIR lies on a mount other than `/`, per `/proc/self/mountinfo`. An empty or anonymous volume is then refused by the jj check (D-023).
- **Writes must work:** at every start (not only in Docker) the server checks it can create a file in `.jj`, and refuses with a hint about read-only mounts and `--user $(id -u):$(id -g)`. Otherwise a wrong owner would only show up as failed saves. The image runs as uid 1000 by default, so files stay owned by the user, not root.
- **Server date:** containers default to UTC, so `TZ` should be set (D-009); `tzdata` is included for it. jj's identity for commits comes from `JJ_USER` / `JJ_EMAIL` (default `Tome` / `tome@localhost`).
- **Other machines (2026-12-25):** `make docker-package` packs the built image with `compose.yaml`, a settings template (`docker/env.example`) and `docker/INSTALL.md` into one archive to copy over; no registry, and no source or build on the target. So `compose.yaml` only runs an existing image (no `build:`), and takes its settings from `.env`, including the address to listen on (`BIND`, default `127.0.0.1`). `docker/test-package.sh` installs the archive in a temp directory and checks saving, file ownership, a clean stop and replacing the container.
- **Traefik:** `compose.traefik.yaml`, switched on by `COMPOSE_FILE` in `.env`, joins Traefik's Docker network and sets the router labels, so HTTPS doesn't depend on the published port. Plain HTTP on that port may stay open too: device approval protects both. `docker/test-traefik.sh` checks it with a real Traefik.

## D-033 — No push to a remote, for now (2026-12-24, accepted)
Drops the daily push (V5, D-022). The user's remote is an NFS mount, and backups will be made by an automated job on the machine that holds the notes, not by Tome. Tome never runs `jj git push` or `fetch`, so it needs no credentials, and the Docker image needs neither `git` nor an SSH client. Revisit if a networked remote is wanted (see future.md).

## D-034 — Approved devices only (2026-12-24, accepted; amended 2026-12-29)
Not strong security: the aim is that a guest on the same Wi-Fi can't open the journal by accident. IP allowlists don't work because devices change addresses, so each browser is recognised by a cookie and approved once from the server.
- **Token:** with `--approve-devices` (on in the Docker image, off for a bare `tome`), every browser gets a random 256-bit token in the `tracker_device` cookie (`HttpOnly`, `SameSite=Lax`, `Secure` behind an HTTPS proxy that sends `X-Forwarded-Proto`, 400 days, the browser maximum, renewed with every API answer). The token is never shown, and the server stores only its SHA-256.
- **Handed out only on request (2026-12-29):** an API request without the cookie gets `401 {"error":"no device token"}`; the app then sends one `POST /api/device` for all its requests, and repeats them. Only that call sets a new token, only if it comes without one, and only for a JSON body, which forms on other sites can't send. Until then page loads and API calls handed out tokens too, so a single request without the cookie replaced an approved token for good: the user's phone had to be approved again every day or so. A link from another site did it, as `Strict` withholds the cookie there; what did it on the phone (Chrome) isn't known. `Lax` sends it with links, and still not with `PUT` or `POST` from other sites.
- **Log:** page loads and API requests without a token, and every token handed out, are logged with path, browser and `Sec-Fetch-Site`, but without the query or the token.
- **Code:** a device whose token isn't approved gets `403 {"error":"device not allowed","code":"K7QM3P"}` from every `/api` route except `/api/device` and `/api/health` (which the app pings to tell whether the server is up). The code is 6 characters without look-alikes (no 0/O, 1/I/L, U), stays the same for that device, and expires an hour after it was first shown. At most 20 codes wait at a time. The code only names a waiting token; it isn't a credential, so its length doesn't matter.
- **Approving:** `tome devices` lists the waiting codes (with the client address, from `X-Forwarded-For` behind a proxy, and the user agent) and the approved devices; `tome devices allow CODE --name NAME` approves one; `tome devices revoke NAME` removes one. In Docker: `docker exec <container> tome devices …`. The running server notices changes, so no restart is needed: the device reloads and is in.
- **State:** `.jj/tome/devices.json` (approved: name, token hash, date; written only by the CLI, one command at a time (`devices.lock`), re-read by the server when its inode or mtime changes) and `.jj/tome/pending.json` (waiting codes; written only by the server, emptied at startup). Inside `.jj`, jj never snapshots them, they survive restarts and container rebuilds, and a backup of the notes holds nothing to log in with.
- **UI:** a refused device sees only "Access denied" with its code and the command to run; no sidebar or page list. The copies kept for offline reading are deleted. Edits waiting in the outbox are kept, so they sync if the device is approved again.
- **Not covered:** an iPhone home-screen app has its own cookies, separate from Safari, so it's approved once more after installing. Clearing a browser's site data means approving it again.

## D-035 — Click a task label to start or pause it (2026-12-24, accepted; amended by D-064)
- `LATER` ↔ `NOW` and `TODO` ↔ `DOING` (M7): each naming stays in its own pair, as in LogSeq. `DONE`, `WAITING` and `CANCELED` aren't clickable; they're still changed by editing the text.
- **No time tracking** (the user's choice): LogSeq's `:LOGBOOK:` entries are never written. Only the marker word changes in the file (E6).
- It's an ordinary edit: autosave, the outbox and merging apply, and quick clicks are saved together.
- Labels in linked references aren't clickable: those blocks belong to other pages, and a page only saves itself. (Those on the Tasks page are, since D-065.)

## D-036 — TASK badge on links to tasks (2026-12-24, proposed)
- Every link that opens a task gets a TASK badge (T7): `[[links]]`, tags, `tags::`/`alias::` values and the page titles in linked references. Done tasks count, since their links still open a task. The sidebar's page list and the Tasks page have none: one is plain navigation, and on the other everything is a task.
- **Known names, not per-page data:** `GET /api/task-names` lists the names, loaded together with the page list and kept for offline use. So a link typed a moment ago is badged too. `done/` isn't indexed (T5), so it's read on each request, which happens only when the page list loads.
- The list is reloaded when a save makes a page a task or stops it being one. A new alias of an existing task is picked up at the next load.
- The badge is CSS generated content, not text in the page: click-to-cursor matching (D-027) and copied text don't see it.

## D-037 — Mark done, Reopen, and aliases of done tasks (2026-12-24, accepted)
- **Mark done** (T6) saves pending edits, then `PUT /api/done/{name}` renames `pages/X.md` to `done/X.md`, bytes unchanged, and takes it out of the index at once. No `done::` date or other text is added. It's a `PUT` because repeating it is harmless, and because browsers don't let other sites send one.
- **Refused** if the page isn't a task, is a journal, or if another page would then answer to the title: one in `done/`, or one with it as an alias.
- **Reopen** (`PUT /api/open/{name}`) is the exact reverse, so a mistaken tap can be undone from the phone. It's refused if the title now opens another page, and never overwrites a file in `pages/`.
- **Not offline:** the outbox holds page contents, not moves, so the buttons are disabled.
- **Edits from before the move** (another device, or one that was offline) are merged into the moved file: when the base version has no such file in `done/`, the one in `pages/` is the base, and the other way round.
- **Aliases:** names that match no indexed page or `done/` title are looked up among the aliases in `done/`. That reads those files, only when a page isn't found otherwise. A done task's linked references include links by alias.
- Not done yet: files moved by hand still need a restart to be noticed (file watcher, S4).

## D-038 — Privacy mode (2026-12-24, accepted)
Against somebody glancing at the screen, not against anyone using the device: the text is still in the page.
- **One root at a time** (the user's choice): each first-level bullet is a root, readable or blurred together with everything under it. The current root is the one being edited or last pressed. Page properties (with the task banner's fields), each linked reference and the raw view count as one item each. Opening a page starts with nothing current, so everything is blurred.
- **The first press only unblurs.** It doesn't edit, follow a link or switch a task marker, as the user can't see what they're pressing. Once readable, the root reacts as usual.
- **Not blurred:** page titles, in the page itself, the sidebar and the headings of linked references; and the Tasks page. Privacy mode is about the notes on a single page (the user's scope).
- The switch is remembered per browser, so a reload stays blurred. Pressing it keeps the cursor in the block being edited.
- If a save merges changes made elsewhere while nothing is being edited, everything is blurred again, because the blocks may have moved.
- On phones the header now stays at the top while scrolling, so that Privacy (and Today, J1) are always in reach.

## D-039 — AI provider interfaces: `crates/ai` (2026-12-24, proposed)
Implements D-018. Only the interfaces and the two providers so far: no API route or UI used them at first. Embeddings are used since D-041.
- **Two traits, not one:** `Assistant` (`ask`: a question in, an answer out) and `Embedder` (`embed`: texts in, vectors out). Anthropic has no embedding model, so Claude is only an `Assistant` and Gemini is both. The two can come from different providers.
- **`Provider`** is the list of known providers. It parses the name used in configuration and creates the assistant or embedder. Adding a provider is one module plus one variant.
- **One question at a time.** No conversations: both providers want their own opaque "thinking" data sent back with the history, so a conversation needs a provider-specific part that we'll design when a feature needs it. No streaming either, for the same reason: nothing shows an answer yet.
- **Embeddings** say whether a text is a document or a query, because models embed the two differently. Vectors have length 1, and those of different models or sizes can't be compared, so whoever stores them must store the model too.
- **Errors** are grouped by what the caller can do: fix the key, wait, try later, or tell the user there's no answer.
- **Claude** uses Anthropic's official Rust SDK (beta, so upgrades may need changes). Default model `claude-opus-5-6` (OK'd by the user, like those of Gemini; D-040 makes them settings). If its safety filter declines a question, Anthropic retries it on another Claude model; `Answer.model` says which one answered.
- **Gemini** has no Rust SDK from Google, so it's called over REST with `reqwest` (which the Anthropic SDK uses too). It uses the Interactions API, since Google calls the older `generateContent` legacy. Default models `gemini-helium` and `gemini-embedding-2` (768 dimensions).
- **Privacy:** Google keeps Interactions requests by default, so we always send `store: false`. Redirects aren't followed, as they'd pass the key and the notes to another host. The provider's own terms still apply: Anthropic requires 30-day retention for `claude-opus-5-6`, and Google may use what is sent on the unpaid tier to improve its products, except in the EEA, Switzerland and the UK. The crate reads no notes, files or environment variables; the caller decides what's sent. Neither provider's request bodies are logged at the default log level, but `RUST_LOG=trace` logs them.
- **Tests** run against a local fake server. `cargo run -p ai --example try_provider` tries a real provider by hand.

## D-040 — Settings in `.tome` (2026-12-24, accepted; details proposed)
- The user's choice: settings belong to the notes directory, in a file named `.tome` in its root. It's optional. Tome only writes it from the settings page (D-058).
- **TOML**, because it's meant to be edited by hand and allows comments. Unknown settings are errors, so a typo doesn't go unnoticed, and stop the server from starting.
- **`[ai.assistant]` and `[ai.embeddings]`** each have a `provider` and an optional `model` (left out: the provider's default). Embeddings also have `min_similarity` (D-041). Without its section, or with `enabled = false` in it, that part is off, so AI stays opt-in (D-014).
- **No API keys in the file:** it's versioned with the notes, and would put them in the history and in every backup. They come from `ANTHROPIC_API_KEY` and `GEMINI_API_KEY`. A missing key turns that part off with a warning in the log; the notes stay available. Error messages name the line and what was expected, but never what the file says there, in case a key was put there by mistake: they end up in the log.
- Changes made on the settings page take effect at once, and those made in the file at the next start.
- What the server stores for itself, such as approved devices, stays in `.jj/tome/` (D-034), which isn't versioned.

## D-041 — Embeddings: suggesting pages by meaning (2026-12-24, accepted)
Typing `#gifts` suggests [[Christmas]], even if nothing is called "gifts".
- **Privacy (amends D-018):** with `[ai.embeddings]` in `.tome` and an API key, every sentence of the notes is sent to the provider once, and then each new or changed one, plus what is typed after `#` or `[[` when typing pauses. Without them, nothing is. Code, URLs, properties, block references and macros are never sent, as they aren't prose and may hold secrets. Amended by D-068: names without a page are sent, also if they're only linked to in properties.
- **What a page is about** (`crates/graph/src/passages.rs`): its title and aliases, the sentences on it, and the sentences elsewhere that link to it. A page is as close as its closest passage. Pages that are only linked to and have no file count too. Journals are never suggested, but their sentences count for the pages they link to.
- **Sentences** are split with `unicode-segmentation`, and Markdown is removed with `pulldown-cmark`. A line break ends a sentence.
- **When:** in the background, at startup for whatever isn't stored yet, and after edits once there were none for a minute, so half-typed sentences aren't sent. After a failure it tries again a minute later, and then waits twice as long each time, up to 10 minutes (an hour until 2026-12-26: quotas are usually per minute), or as long as the provider asks if that's longer. Once some sentences got through, the next wait is a minute again. Files changed outside Tome are noticed at the next start (S4).
- **Storage:** `.jj/tome/embeddings.redb`, a `redb` key-value file: transactions, checksums, pure Rust. Not versioned, like the approved devices (D-034). It's only a cache: a damaged file is renamed to `.damaged` and made again from the notes. The key is a hash of the model, the vector size and the text, so moved or repeated sentences cost nothing, and another model starts over. Vectors that aren't used any more are removed.
- **Size:** one byte per number instead of four, scaled per vector, since only the direction matters. Measured: 0.84 KB per sentence after packing (at every start; up to 1.8 KB before).
- **Search:** `usearch`, an in-memory index and not a database, filled from the file at startup. Measured with 10,000 generated vectors: 1 s to load, under 0.5 ms to search, 1.7 KB of memory each. It's C++, so building needs a C++ compiler.
- **Not enough memory:** if the vectors need more than half of what's free (in the container, if there is one), suggestions are off, with a warning in the log. `TODO` in `related.rs`: search the file on disk instead.
- **UI:** matches by name show at once, as before. Related pages follow 300 ms after the last key, below them, on a purple background and labelled "related" (at most 5). Enter never picks one that wasn't chosen: if no name matches, the first option is what was typed, labelled "new page". Offline, or if the provider fails or takes longer than 3 s, there are just none.
- **Cutoff:** pages less similar than `min_similarity` in `[ai.embeddings]` aren't suggested. `TODO`: the default, 0.5, is a guess, left for later by the user. To be tuned with `cargo run -p ai --example similarity` on made-up notes.

## D-042 — No MCP server for the providers' own apps, for now (2026-12-24, on hold)
The wish: ask questions about the notes in a normal Claude or Gemini chat, without downloading or uploading files. The idea was for Tome to offer its notes as MCP tools (search, read pages and journals, follow links, list tasks). Dropped for now, to come back to later:
- **No nice way from the Docker container to the regular apps.** claude.ai, the Claude phone apps and the Gemini app connect to MCP servers from the provider's cloud, so Tome would have to be reachable from the internet. It isn't, and won't be (D-008).
- **Not wanted:** running Claude Code or Gemini CLI in the container.
- **Considered:** a `tome mcp` command on the user's computer, which Claude Desktop starts and which talks to Tome over the LAN or VPN. It needs a program and settings on each computer, and doesn't cover phones or the Gemini app.
- **Still open:** a chat page in Tome itself, using the `Assistant` interface (D-039). It works wherever Tome does, phones included, but needs API keys and isn't the providers' own app.
- **Worth checking again:** whether the apps can reach private MCP servers by then. In December 2026 Claude had tunnels for that only on Enterprise plans.

## D-043 — Icons for the main buttons (2026-12-25, accepted)
- Today (calendar), Tasks (checklist) and Privacy (eye) are icons in one row, at the top of the sidebar and in the phone's top bar, to be more compact (the user's choice). Tasks is therefore reachable on phones without opening the menu.
- The eye is open while the notes are readable, and crossed out on a filled button while they're blurred. Every icon has a tooltip and a label for screen readers.
- The icons are a few Lucide paths copied into `Icon.svelte` (ISC license): no dependency, nothing to load.
- Search joined the row with D-044.

## D-044 — Search with grep (2026-12-25, accepted)
- The user's choice for now: `GET /api/search` runs `grep` over `pages/`, `journals/` and `done/`. No index to build or keep current, so files changed outside Tome are found too. An index stays for later (D-015).
- The query is plain text, not a pattern, and case is ignored. Only the text is searched, not page titles.
- **The first 10 pages in grep's order**, with up to 3 matching lines each; grep is stopped once an 11th is found. No ranking. `pages/` comes before `journals/`, so a common word may show no journals.
- **UI:** a Search icon next to Today and Tasks opens `/search`, which searches 200 ms after typing pauses. The matches are highlighted in the raw line, and long lines are cut around the first one. The text is in the URL (`?q=`), so going back from a result shows the list again.
- In privacy mode (D-038) the lines are blurred, but not the titles. Pressing them makes that page's lines readable.
- It needs the server, so it doesn't work offline. `grep` must be installed; the Docker image has it.

## D-045 — Blockers and sparks (2026-12-25, accepted)
The user's wish: a task can have a blocker, and then needs no deadline; and sparks, for ideas they might forget they ever had.
- **`blocker::`** is free text, like `next::`. With one, neither a next step nor a deadline is required, but both are allowed. Such a task is **Blocked**, a state and a group of its own on the Tasks page, so that undated blocked tasks don't hide among those waiting for a date.
- **`type:: spark`** is a second kind of task, with the same properties, Mark done and Reopen. None of the properties is required.
- **A deadline that is set still counts:** if it has passed or can't be read, a blocked task or a spark needs attention too.
- **Missing fields** are shown as "—" in the banner only when they're required. Since 2026-12-26, so is the blocker of every open task, though it's optional: the user had missed that tasks can have one. Clicking a missing field adds its line.
- Sparks are listed last on the Tasks page, so they're seen in passing without asking for anything. Tome doesn't bring them up otherwise.
- `GET /api/task-names` now maps each name to its kind, for the SPARK badge.

## D-046 — Search by meaning, and asking the AI (2026-12-25, accepted; details proposed)
The user's wish: next to the text search (D-044), search page results from the embeddings, and an answer from an LLM that gets all the notes. All in parallel: three separate requests, each shown when it's there, and one failing doesn't affect the others.
- **By meaning:** `GET /api/similar` uses the embeddings of D-041 and shows up to 10 pages, each with its closest sentence. Unlike the suggestions, it finds journals too, and shows a sentence where it's written, not on the pages it links to. For that, sentences of journals that link to nothing are now embedded as well. Done tasks aren't, as they aren't in the index. `min_similarity` applies.
- **Asking:** `POST /api/ask` sends the complete text of all pages, journals and done tasks to `[ai.assistant]`, then the question. No retrieval: the reference graph (800 KB) fits the models' 1M-token context. If the notes ever don't fit, the provider's error is shown; nothing is left out silently.
- **Order for caching** (the user's idea): from the least to the most recently modified file, with the date and the question at the end. Providers charge about a twentieth (Claude Opus 5.6) for a beginning they have seen in the last minutes, and an edit only changes the end. Gemini does this by itself. Claude needs marks, at most 4: after the last note, and 4, 16 and 64 notes before it, so that the beginning is still found after some notes were edited. They last 5 minutes from the last use; an hour would cost 60% more to write.
- **Only on Enter or "Ask AI"** (the user's choice), while the other two, being fast, search as you type: an answer takes longer and would look odd appearing while typing. Also, each request costs up to about $1 for the reference graph, and half-typed questions would too.
- **The answer stays** until the next question or a reload, so opening a page it names and coming back doesn't cost anything. It's blurred in privacy mode.
- **Safety:** the notes are marked as material, not instructions. Answers never show images, as loading one could send notes elsewhere. The request is a POST with JSON, so other websites can't trigger it.
- Not streamed: the answer appears at once, usually after some seconds up to a minute.

## D-047 — Deadlines day first, and Tasks instead of Tome in the top bar (2026-12-25, accepted; details proposed)
- **Deadlines** can also be written day first: `28/12/2026` was shown as "not a date". `-`, `/` and `.` all work, and the year needs four digits. `3/4/2027` is 3 April: month first is never assumed, so `12/28/2026` still isn't a date. The deadline is shown, and kept in the file, as written.
- **The phone's top bar** says Tasks, and opens the tasks page, where it said Tome and opened the empty start page (the user's wish: it was mistaken for the tasks). `/` itself still works, but nothing links to it.

## D-048 — Docker images are versioned by commit (2026-12-25, accepted; details proposed)
- **Nothing to increment between releases:** `docker/version.sh` makes the version from the release in `Cargo.toml` and the last jj commit's date and id, e.g. `v0.0.1-2026-12-25-2f38ee5`, plus `-dirty` when there are uncommitted changes. `make docker` tags the image with it and with `latest`; earlier versions keep their tag.
- The same version is in `tome --version`, the image's `org.opencontainers.image.version` label and the package's file name. A build outside `docker/build.sh` says `dev` (Docker) or the workspace version (cargo).
- **Releases** are jj tags `vX.Y.Z` on a commit whose `Cargo.toml` says `X.Y.Z` (steps in `CLAUDE.md`). Changing the version always comes with a new tag, and tags never move. The release shows at a glance how old an image is; the commit is there for debugging. `v0.0.1` itself is on the commit before `Cargo.toml` was set to `0.0.1`, and stays there. Building an image fails, and so does `make test`, when `Cargo.toml` is behind the last tag.
- **Going back:** `TOME_VERSION` in `.env` chooses the tag `compose.yaml` runs (default `latest`). Old images are removed by hand (`docker/INSTALL.md`).

## D-049 — Background sync, and a refresh when shown again (2026-12-25, accepted; details proposed)
The user's wish: edits made offline on an Android phone should sync without opening the app. The server is mostly reached over a VPN that is normally off.
- **The service worker sends the outbox** when Chrome wakes it: with Background Sync once there's a connection, and with Periodic Background Sync (at most every 12 hours, installed app only) for when the server couldn't be reached then. Neither can wait for the VPN or the home network, so this is best effort; opening the app always syncs.
- **Battery:** the one-off sync is only requested when the app goes to the background with edits waiting, not for each save. Requests time out after 10 s. The periodic one uses no network when nothing waits.
- **Receipts and locks** let a suspended editor go on after the worker sent its text, without conflicting with itself (offline-and-sync.md).
- **Shown again, the app refreshes** what's on screen. Before, an app left open showed old text until the page was opened again.
- **Own worker file:** `web/src/sw.ts` (`injectManifest`) replaces the generated one of D-030, with the same precache and update behaviour. `workbox-precaching` and `workbox-routing`, already used by the generated worker, are now direct dependencies.
- Not chosen: push messages, as Chrome's go through Google's servers (D-014), and a native Android app, which could react to joining the home Wi-Fi.

## D-050 — Deadlines in words (2026-12-25, accepted; details proposed)
The user's wish: a deadline typed as "next week" or "in 20 days" should become the right date.
- **Saved as a date:** what's typed is replaced by `YYYY-MM-DD` in the file, as the words would mean another day tomorrow. Autosaves already send the date; the editor keeps the words until it's left. Dates typed in numbers stay as written (D-047).
- **In the browser,** counted from the device's date when it was typed, so it works offline and a late sync doesn't change it. Only a deadline typed in Tome is replaced: with one that was in the file already, it's unknown when it was written, so it stays "not a date".
- **`chrono-node`** (MIT, no dependencies, no network calls, about 14 KB gzipped) reads the words, English only. The Rust crates found (`interim`, `chrono-english`) say they cover only a limited set of patterns, and on the server they'd count from when an edit arrives.
- **`web/src/lib/deadline.ts`** adds: all of the text must be a date; no ranges or times of day; numeric dates never reach chrono, which would read `12/28/2026` month first; a month from 31 January is 28 February; weeks end on Sunday.
- **Meanings:** "next week" is 7 days from today, and "next month" the same day next month. "Friday" is the coming one, or today on a Friday; "next Friday" is the one in next week.

## D-051 — To-dos in notes on the Tasks page (2026-12-25, accepted; details proposed)
The user's wish: a section at the bottom of the Tasks page with the `TODO`s, `LATER`s and variations, most recent first, 15 at first with a way to get more, and no `DONE`s.
- **Open markers:** `TODO`, `DOING`, `LATER`, `NOW` and `WAITING`. `CANCELED` and `CANCELLED` are left out like `DONE`. `done/` isn't indexed, so nothing in done tasks shows either.
- **Most recent:** a block has no date of its own. One in a journal counts from the journal's day, and one on a page from the day the file was last edited, so any edit of a page brings its to-dos up. Finding when each line was written (`jj file annotate`) would be too slow for every page. On one page they stay in the order they're written in.
- **Limited by the server,** which also sends the total, so a long backlog isn't downloaded after each save.

## D-052 — Auto-commits take everything (2026-12-26, accepted)
The user's choice, to keep it simple (amends D-010):
- **Only edits made in Tome start a commit,** with the timing of D-010, and its message lists the files they changed.
- **It commits the whole working copy** (`jj commit` without paths), so changes made by something else go along.
- **Changes made by something else aren't looked for.** Without an edit in Tome, they stay uncommitted until the next one. The same goes for edits left behind by a crash; a clean shutdown commits them.
- **`main`** is moved to each commit, but only forwards. If the user moved it elsewhere, the commit is made all the same and a warning logged.
- **A description** the user gave the working copy stays, before the list of files.

## D-053 — Adding at the end, and tidying up when leaving (2026-12-26, accepted; details proposed)
The user's wishes: a click below the last entry should start a new one, Delete on an empty line should remove it, and empty bullets shouldn't pile up in the files.
- **Click below:** everything from the last entry down to the linked references, or to the end of the window, is a (invisible) button. The new entry is top-level, like Today's (D-027).
- **Delete** at the end of a block appends the next block to it, the counterpart of Backspace at the start. In an empty block that removes the empty line.
- **Tidying** (amends D-013 and E6) only removes empty bullets, for now; nothing else in the file is reformatted. It happens when the page is left, not while it's open, as one may be about to type into them, and only if the page was edited since it was opened. Switching to another app or tab isn't leaving. Pages with conflicts are left alone.
- An empty bullet with text somewhere under it stays, as removing it would change the outline.
- **Empty bullets are as tall as a line.** They used to have no height unless they were being edited, so they couldn't be seen or clicked, and went unnoticed in the files.

## D-054 — What a task blocks (2026-12-26, accepted; details proposed)
The user's wish: chain tasks by naming one as another's blocker, and see how many wait for each, to weigh which one to do first.
- **Counted:** other open tasks and sparks that link to it in `blocker::`, by title or alias, each once. Done ones aren't. Plain text doesn't count, only links (`[[Task]]` or `#Task`).
- **Only directly:** if C waits for B and B for A, A counts one. Counting the whole chain would hide which tasks can start right after.
- **Shown** only from 1 up, on the Tasks page and in the banner. Which tasks they are is in the linked references. The order of the Tasks page stays by deadline.
- A page that isn't a task (a person, say) can be named as a blocker too, but has no banner to show the count in.
- Marking a task done doesn't change those that wait for it: their `blocker::` stays until it's edited.

## D-055 — Conflicts are resolved by block (2026-12-26, accepted; details proposed)
The user's wish: blocks added on two devices will often compete for the last spot of a page, and the server should sort that out. Amends D-026; the code is `crates/tome/src/merge.rs`.
- **When:** only if the merge by line conflicts. Everything else is merged as before.
- **Blocks added in the same place** are all kept, in any order (the saved ones come first), each under the block it was written under. A block added on both sides is kept once.
- **Edits of different blocks** never conflict. Edits of the same block are merged by word.
- **The same words changed:** both versions are kept as two blocks, one under the other, with a notice. Markers would turn the whole page raw.
- **Edited on one side and removed on the other:** the edited block stays, with a notice. So does a removed block if something was added or edited under it.
- **Header properties** are merged by key.
- **Markers are left for:** the same header property changed on both sides, text before the first bullet, files that have markers already, and pages where hundreds of blocks changed on both sides.
- **The word merge** can give a sentence nobody wrote, if both sides changed different words of it. It isn't pointed out, only that the page was merged.
- **No new library:** `diffy` merges words too, given one per line. `reconcile-text` never reports an overlap, so both versions couldn't be kept.
- **Sending a save twice** (after a lost answer) loses nothing and nearly always changes nothing. A block that was mostly rewritten on both sides may be there twice.

## D-056 — What has the focus is left alone (2026-12-26, accepted; details proposed)
The user's rule: "Anything that has user focus should not change by anything other than user action." Amends D-026, D-031 and D-049.
- **Merged saves** are held back while a block is edited, and shown 0.3 s after the editing ended. Not at once, or the page would move under the click that ended it. Until then the status says that the save was merged.
- **Until it's shown,** what's typed is an edit of what was sent before, and not of the merged file. So a save carries that text as `base_content`, also in the outbox and from the service worker.
- **Conflict markers** (rare since D-055): no more saves are sent until the editor is left, as they would put markers around markers. The text waits in the outbox.
- **A refresh** skipped because of what's edited (D-049) is made up for afterwards.
- **What counts as edited:** a block or the page properties with the cursor in it, and the raw view once it was clicked or typed into. A raw view that only got the focus when it was opened doesn't, nor does the untouched empty block on Today: they'd keep showing old text otherwise.
- **The page list's error** is shown above the page, not instead of it.

## D-057 — Start page and page list (2026-12-26, accepted)
- **`/` shows today's journal,** as the empty start page was of no use. Without a cursor, or a phone's keyboard would open each time the app is. The Today button (`/today`) still puts it in a new block (J1). The installed app starts at `/`.
- **The page list on desktop** is closed at first and remembers how it was left. The Recent toggle is hidden along with it. In the phone's menu the list is always open.

## D-058 — Settings page (2026-12-26, accepted; details proposed)
At `/settings`, with a button next to Privacy. Amends D-040.
- **`.tome` as a form or as text,** with the Raw switch that pages have. Unlike pages it's saved with a button, as a change can start sending notes to a provider, and cost money. The switch waits until changes are saved or undone.
- **Checked before it's written,** the same way as at the start. A mistake is refused with its line, and the file stays as it was. So is a change if something else changed the file meanwhile. If the file already has a mistake, only the text is shown.
- **The form changes only what was edited** and keeps comments, using `toml_edit` (by the authors of `toml`). Switching a part off writes `enabled = false`, so its model stays for later.
- **In effect at once:** the providers are replaced as a whole; questions being answered finish with the old ones. If the embeddings' settings didn't change, their vectors stay in memory; otherwise they're loaded from the store again.
- **API keys** are never shown, only whether the environment variable is set.
- **Log:** the latest 1,000 lines, kept in memory next to the output on stderr, and gone after a restart (the user's choice). They name pages, so they're blurred in privacy mode.
- **Status:** sentences embedded, and an error with the time of the next try; the last commit, by Tome or not, the files waiting for the next one, and why the last one failed. The page looks again every 5 seconds while it's visible.
- **Needs the server,** so none of it is kept for offline use.

## D-059 — Renaming pages (2026-12-26, accepted; details proposed)
A click on a page's title edits it. Rename or Enter does it, Escape or Cancel doesn't. Leaving the field does nothing, as a rename changes many files.
- **References** are changed wherever they're recognised (`crates/graph/src/rename.rs`), also in done tasks: `[[Page]]`, `#Page`, `#[[Page]]` and names in `tags::`. A `#Page` becomes `[[New title]]` if the new title doesn't work as a tag. References by an alias still work, and stay. So do names in `alias::`, which say what a page is called. The rest of each file stays byte for byte.
- **Pages below it** (`Old/Child`), and references to them, are renamed along.
- **Refused:** a title that another page has or goes by, one that references or file names can't hold (`[[`, `]]`, `___`), the name of a journal, and renaming a journal. The user decided against merging the two pages.
- **All or nothing:** everything is worked out before anything is written. Whatever isn't committed yet is committed first, and the rename gets a commit of its own. If writing fails, `jj restore` brings the notes back to the first commit.
- **Devices that don't know yet:** the server keeps the old names in `.jj/tome/renamed.json`. An edit that's based on the page before the rename goes to the new one, and the answer tells the device the new title. A page written later under the old name is a new page. Opening the old name says where the page went.
- **"Recent":** pages whose links were changed count as edited.
- **Commas:** `tags:: [[a, b]]` is now one name instead of two, in both parsers, or a title with a comma couldn't be used there.

## D-060 — Removing old empty bullets (2026-12-26, accepted)
- **Started by the user,** on the settings page, which first says how many there are on how many pages. This changes files that weren't edited, the one exception to D-013.
- **The same rules** as when a page is left (D-053): a bullet with text under it stays, and pages with conflict markers are left alone. The server has its own `tidy` (`crates/graph/src/tidy.rs`); both are tested against `tests/fixtures/tidy.json`.
- **All or nothing,** in a commit of its own after one with everything from before, like a rename (D-059).

## D-061 — Spelling (2026-12-26, accepted)
- **On the server, after a block is left.** The browser sends the block, and gets back where the misspelt words are. The obvious ones are corrected (dotted underline), the others only marked (wavy). The marks last until the page is left. A block that was opened again or changed meanwhile isn't touched (D-056). Not offline, not in the raw view, and not in the last block if the page is left directly from it.
- **Unknown:** in no dictionary. `spellbook` (MPL-2.0, unmodified) reads Hunspell dictionaries; American English is built in, from SCOWL (`crates/spell/dictionaries/`, with its licence, MIT and BSD).
- **Obvious:** `typos-dict` (MIT or Apache-2.0), a list of known misspellings, has exactly one correction for it. Measured on Wikipedia's list of 4,264 common misspellings: it corrects 89% as listed, and most of the 3% that differ only lacked a capital, which is added now. Of 1,686 technical names that aren't in the dictionary, it would change 5. Rules of our own (letters swapped, doubled or missing) corrected 57% and changed 30 names, and the first suggestion of Hunspell is worse still.
- **Not reported:** words with a capital, unless they start a sentence and are common mistakes; words in page titles and aliases; words that are on two other pages, unless they're common mistakes; `[spelling] words`; code, links, references, properties, file names. If more than half of the words are unknown, a longer block is in another language and left alone, and a shorter one is only marked.
- **"X is right"** and taking a correction back add the word to `[spelling] words` in `.tome`, so it isn't reported again on any device. They can be edited on the settings page.
- **More dictionaries** go in the folder `dictionaries/` of the notes: `X.dic` with `X.aff` (Hunspell), `X.json` (Plover). They're versioned with the notes, and used without a restart. One with a mistake is left out, and logged.
- **Raw steno:** strokes that Plover didn't know (`TKPWHRAD`) are marked. With a Plover dictionary, entries that differ by one key are suggested. None is included, so its licence doesn't matter.
- **On by default,** as it needs no setup and sends nothing anywhere.

## D-062 — Moving bullets, and undo for the page (2026-12-26, accepted)
- **Drag by the dot,** with the mouse or a finger; scrolling and tapping the text work as before. A line shows where the bullet goes: up and down decides between which bullets, right and left how deep. What's under it goes along. Near the top or bottom of the window, the page scrolls. Escape gives up.
- **Within one page,** as an edit of its text (`moveBlock`): the lines are moved and their indentation changed, nothing else. Afterwards all blocks have to be where they're expected. Otherwise (say, a code fence without an end would take in the bullets below) nothing is moved.
- **Undo** takes back the last change on the page, one at a time: an edited block, Enter, Tab, joined blocks, a move, a switched marker, a corrected word, everything typed in the raw view. It's a button at the bottom right, there only when there's something to undo; on phones, it's in the toolbar while editing. Ctrl+Z does it too, in a block once its own undo (D-027) has nothing left. No keyboard shortcut is needed for any of this.
- **For this visit only:** the changes are forgotten when the page is left, and when changes from elsewhere are shown, as undoing would remove those too. There's no redo. Older versions are in jj.

## D-063 — Related notes while writing (2026-12-26, accepted)
- **Where:** in a panel right of the text, from 1300 px wide, with its own scrolling. It takes free space only, so it never moves the text; a test compares the text's position before and after. Narrower windows and phones have none, and ask for nothing.
- **What:** up to 12 blocks from other pages and journals, one per page: the one with the sentence closest in meaning to the block being written, with the bullets it's under. Blocks of fewer than 4 words are searched for along with the bullets above them. A click opens the page.
- **When:** after typing has paused for a second and at least 3 words are different from the last time. One request at a time; an answer for a block that was left is dropped. After an error (most likely a rate limit) it stops for 2 minutes. What's shown stays until there's something better, and doesn't change while the mouse is on it.
- **Ranking is a switch of its own, off by default** (`[ai.ranking]`), as it sends the block, the bullets above it and the fragments to a language model without being asked each time, unlike D-046. Up to 5 are then shown above the others, as "Most relevant". It has its own model setting, by default the provider's fast one, which is told to think little.
- **The model answers with numbers only,** and Tome shows its own text for them, so nothing made up can appear. Any other answer counts as none, and the first results stay. It has 20 seconds.
- **Not measured with a real model:** `crates/tome/examples/ranking.rs` tries the prompt on made-up notes, and prints the time and tokens. It needs an API key.
- **Finding is on** with the embeddings (`[ai.fragments] enabled = false` switches it off): the block's text goes to the same provider that gets it anyway once it's saved (D-041), only sooner, and possibly before it's finished.

## D-064 — Clicking a label also finishes the task (2026-12-27, accepted)
Amends D-035, where a click only started or paused a task.
- **The cycles** (M7): `TODO` → `DOING` → `DONE` → `TODO`, and `LATER` → `NOW` → `DONE` → `LATER`. So after a mistaken click, clicking on leads back to what it was.
- **Both end in `DONE`,** so the file doesn't say which naming a finished block had. A different word for one of them would, but LogSeq wouldn't know it. Instead, the page remembers it (`web/src/lib/cycle.ts`) until another page is opened. A `DONE` from before that goes to `TODO`.
- Blocks have no ids, so it's remembered by the block's first line. If that is changed while it's done, it goes to `TODO`.
- **Colors:** `TODO` and `DOING` are blue, `LATER` and `NOW` teal, and the label is filled in while in progress.

## D-065 — Clicking the to-dos on the Tasks page (2026-12-27, accepted)
Labels in "To-dos in notes" (D-051) switch like on the page they're on (D-064).
- **How:** the page is loaded, the marker of that one block changed, and the page saved through the outbox, so merging and working offline are as for any other edit (`web/src/lib/todos.ts`). Clicks are handled one after the other.
- **Never another block:** it's found by its text, and by its line if several have the same. If it isn't there any more, nothing is changed, and the list says so and is loaded again.
- **What was clicked stays,** struck through once it's done, and so does the order, until the page is left. Otherwise a finished to-do would be gone before a mistake could be corrected, and as editing a page makes its to-dos the most recent, they'd jump to the top. For this, the whole list is loaded after a click, not only the 15 shown.
- Labels in linked references still can't be clicked.

## D-066 — Moving between blocks with the keyboard (2026-12-27, accepted)
- **Up and down** go by the lines as shown on screen, where a long line of text takes up several. Only from the first or last of them do they go to the block above or below: up to its end, down to its start. (Before, they went by the lines in the file: [bug 003](bugs/003-arrow-up-leaves-wrapped-block.md).)
- **Page Up and Page Down** go to the end of the block above or below, from anywhere in a block. Scrolling by page is of little use in short notes. In the raw view, and in an open autocomplete popup, they scroll as usual.
- The horizontal position isn't kept from one block to the next (the user's choice).

## D-067 — The project is called Tome (2026-12-27, accepted)
Renamed from Tracker, the user's wish, before the code is published. Replaces D-019. Older entries here use the new name too.
- **In the notes directory,** the server renames `.tracker` to `.tome` and `.jj/tracker/` to `.jj/tome/` when it starts, so settings, approved devices and embeddings are kept (`crates/tome/src/former.rs`). If both names exist, the old one is left alone, with a warning in the log. The renamed settings file goes into the next automatic commit.
- **In browsers,** the cookie, the IndexedDB and local storage names, the locks and the sync tag keep the old name. Nobody sees them, and changing them would mean approving every device again and could lose edits that wait to be sent. New ones should follow the names next to them.
- **An older version** doesn't know the new names. To go back to one, rename both by hand first.
- **Docker:** the image, the Compose project and service, and `TOME_VERSION` are renamed. The old container has to be stopped by hand ([INSTALL.md](../docker/INSTALL.md)).
- Tags, and the messages of older commits, stay as they are.

## D-068 — Autocomplete offers names without a page (2026-12-28, accepted)
The user's wish: notes about a subject often pile up under a link long before its page is written. That name should be offered like any other.
- **Which:** every name linked to with `[[…]]`, `#…` or `tags::` that no page, alias or done task has, spelled as it was first written. Not journal days, nor day colors (`color:: #D97706`), which only look like tags. A name is gone from the list once nothing links to it.
- **UI:** among the matches by name, labelled "no page yet". Names that start with what's typed come first, and pages before names without one.
- **Up to date:** `GET /api/unwritten` is loaded with the page list and kept for offline use, and loaded again when a save changes which names a page links to. So a name just used is offered in the next block.
- **By meaning (amends D-041):** the text of the name is embedded, as are the sentences that link to it, which was so already. New is that names only linked to in properties count too. For that, those names are sent to the provider, but nothing else of the properties. Names that contain a URL aren't.
