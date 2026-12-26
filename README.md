# Tracker

A web UI for a directory of LogSeq-style Markdown notes: browse, edit, journal and follow references, from desktop or phone (installable PWA, works offline). It's a single Rust binary with the Svelte UI embedded.

Design docs live in [`documents/`](documents/README.md).

## Layout
```
crates/tracker   binary: CLI, axum server, embedded UI
crates/graph     pages/journals discovery, parsing, index (pure)
crates/vcs       jj CLI wrapper
crates/ai        AI providers (Claude, Gemini) behind common traits
web/             Svelte 5 + TypeScript + Vite
tests/fixtures/  synthetic notes graph used by tests and dev
```

## Requirements
- Rust (via `rustup`), a C++ compiler, `npm`, `jj`.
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
make clean        # delete build output, reports, Docker packages and the scratch graph
```
`cargo test` also regenerates the TypeScript API types in `web/src/lib/bindings/` (from Rust via ts-rs). Commit them along with the Rust change.

## Running
```sh
make build
target/release/tracker /path/to/notes          # localhost:4747
target/release/tracker /path/to/notes --listen-all --port 8080
```
The notes directory must be a jj repository root (`jj git init --colocate`).

### Settings
Settings of a notes directory live in an optional TOML file named `.tracker` in its root. It's read at startup, and can be changed on the settings page.
```toml
[ai.assistant]                     # answers questions about the notes; off without this section
provider = "claude"                # claude or gemini
model = "claude-opus-5-6"          # optional: the provider's default (gemini: gemini-helium)
enabled = true                     # optional: false switches it off and keeps the rest

[ai.embeddings]                    # finds pages by meaning; off without this section
provider = "gemini"                # only gemini has embeddings
model = "gemini-embedding-2"       # optional
min_similarity = 0.5               # optional, 0 to 1: raise it if suggestions are too far-fetched

[ai.fragments]                     # related notes next to the text while writing; needs the embeddings
enabled = true                     # optional: on by default

[ai.ranking]                       # a fast model picks the most relevant of them; off without this section
provider = "claude"                # claude or gemini
model = "claude-haiku-5-5"         # optional: the provider's fast one (gemini: gemini-3.5-flash-lite)

[spelling]                         # on without this section; sends nothing anywhere
enabled = true
words = ["traefik"]                # more words that are right
```
API keys don't go in this file, because it's versioned with the notes. Set `ANTHROPIC_API_KEY` or `GEMINI_API_KEY` in the server's environment (in Docker: `-e ANTHROPIC_API_KEY`).

**With an assistant, each question sends all your notes to that provider**, complete, with code, URLs and done tasks. That only happens when you press Enter or "Ask AI" on the Search page, never while typing (D-046). A question can cost a lot more than usual if the provider hasn't seen the notes in the last few minutes: with Claude Opus 5.6, 800 KB of notes come to very roughly $1, and a few cents for further questions within 5 minutes.

**With embeddings on, all your notes are sent to that provider**, sentence by sentence (without code and URLs), along with what you type after `#` or `[[`. In return, the autocomplete also suggests pages by meaning, on a purple background (D-041), and the Search page finds sentences by meaning, for which it sends what you type there (D-046). The results are kept in `.jj/tracker/embeddings.redb`, which can be deleted at any time.

In wide windows (from 1300 px), related notes then show next to the text while you write; for that, the entry is sent each time you pause. **With ranking on, the entry and the notes found are also sent to its provider**, each time you pause (D-063).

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

To run it on another machine, `make docker-package` builds and tests `target/tracker-docker-ARCH.tar.gz`: the image, `compose.yaml`, a settings template and the steps ([`docker/INSTALL.md`](docker/INSTALL.md)). Copy it there; that machine needs only Docker with Compose, and the same CPU architecture.
