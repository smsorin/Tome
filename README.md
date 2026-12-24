# Tracker

A web UI for a directory of LogSeq-style Markdown notes: browse, edit, journal and follow references, from desktop or phone (installable PWA, works offline). It's a single Rust binary with the Svelte UI embedded.

Design docs live in [`documents/`](documents/README.md).

## Layout
```
crates/tracker   binary: CLI, axum server, embedded UI
crates/graph     pages/journals discovery, parsing, index (pure)
crates/vcs       jj CLI wrapper
crates/ai        AI providers (Claude, Gemini) behind common traits; not used by the server yet
web/             Svelte 5 + TypeScript + Vite
tests/fixtures/  synthetic notes graph used by tests and dev
```

## Requirements
- Rust (via `rustup`), `npm`, `jj`.
- For coverage and visual tests (one-time):
  ```sh
  rustup component add llvm-tools-preview
  cargo install cargo-llvm-cov
  cd web && npm install && npx playwright install chromium
  ```

## Development
```sh
make dev-server   # terminal 1: Rust server on 127.0.0.1:4747 against target/dev-graph
make dev-web      # terminal 2: http://localhost:5173 with hot reload
make test         # Rust tests + frontend unit tests + typecheck
make coverage     # coverage (Rust + frontend), fails below 95% lines
make visual       # Playwright screenshot tests (desktop/mobile × light/dark)
make visual-update  # re-record screenshot baselines (review the diff first!)
make check        # all of the above + clippy + rustfmt
```
`cargo test` also regenerates the TypeScript API types in `web/src/lib/bindings/` (from Rust via ts-rs). Commit them along with the Rust change.

## Running
```sh
make build
target/release/tracker /path/to/notes          # localhost:4747
target/release/tracker /path/to/notes --listen-all --port 8080
```
The notes directory must be a jj repository root (`jj git init --colocate`).

### Docker
```sh
make docker                                   # builds the image `tracker`
docker run -d -p 127.0.0.1:4747:4747 \
  -v /path/to/notes:/notes --user "$(id -u):$(id -g)" -e TZ=Europe/Zurich tracker
```
Only approved devices get in. A new device shows "Access denied" and a short code; approve it on the host, then reload the page:
```sh
docker exec <container> tracker devices                            # waiting codes and approved devices
docker exec <container> tracker devices allow K7QM3P --name Phone
docker exec <container> tracker devices revoke Phone
```
Outside Docker, pass `--approve-devices` to get the same (D-034).

The notes are never stored in the container: it refuses to start unless a directory is mounted at `/notes`, is a jj repo and is writable by the container's user (`--user`, default uid 1000). Set `TZ`, because "today" is the server's date. Extra arguments are passed to `tracker` (e.g. `--port 8080`). See `compose.yaml` for Docker Compose and D-032 for details. `make docker-test` builds the image and checks those refusals.
