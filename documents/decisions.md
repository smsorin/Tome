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

## D-008 — No authentication; TLS via reverse proxy (2026-12-24, accepted)
The network is trusted (LAN/VPN). The server speaks plain HTTP behind a user-managed reverse proxy.

## D-009 — Server date is authoritative (2026-12-24, accepted)
"Today" and all timestamps use the server's timezone. The client gets it from `/api/config` and uses it offline.

## D-010 — Batched auto-commits (2026-12-24, accepted)
Commit after 10 min idle or 1 h of continuous editing. The message lists file names. Only UI-written paths are committed.

## D-011 — Client tracks the jj version; jj resolves stale edits (2026-12-24, accepted)
Offline/stale edits are applied on top of the client's base version, then rebased by jj in a server-owned workspace. If it's clean, it's applied silently. If it conflicts, the file is left conflicted and the user is notified.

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
Server-side only. Sending notes (or parts) to the provider for AI requests is accepted.

## D-019 — Project name stays "Tracker" (2026-12-24, accepted)

## D-020 — Real notes directory is off limits (2026-12-24, accepted)
Never modify or run against `../Journals`. Use synthetic fixtures and temp repos.

## D-021 — Network defaults (2026-12-24, accepted)
Default `127.0.0.1:4747`. `--listen-all` / `--bind` to expose it. The proxy serves the app at the root of its own domain.

## D-022 — History & push (2026-12-24, accepted)
Auto-commits go into the main history (the `main` bookmark advances). Conflicted files are committed as-is. A daily push to the remote, never forced.

## D-023 — Non-jj directory: refuse to start (2026-12-24, accepted)
Print a hint and never initialise a repo automatically.

## D-024 — Testing policy: >95% coverage, visual regression tests (2026-12-24, accepted)
Coverage is measured for Rust (cargo-llvm-cov) and the frontend (Vitest + v8) and must stay above 95% line coverage. The UI has Playwright screenshot-based visual regression tests (desktop + mobile) against the fixture graph. The user reviews UI changes through screenshots rather than code. Details for agents are in `CLAUDE.md`.

## D-025 — Task pages (2026-12-24, accepted)
- A task is marked by page properties: `type:: task`, `next::`, `deadline:: YYYY-MM-DD`.
- Waiting = a next step plus a deadline that hasn't passed (today counts). Everything else needs attention, including a next step without a deadline.
- Done = the file is moved to `done/`, which isn't indexed, but links still open done tasks.
- Read-only in this first version. The server has a hidden `--today` flag so tests can pin the date.
