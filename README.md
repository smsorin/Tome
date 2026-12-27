# Tracker

A self-hosted personal knowledge management system: a daily journal, linked notes and tasks, in plain Markdown files that stay yours.

Tracker is a small web app for a directory of notes in [LogSeq](https://logseq.com)'s format. You run it on your own machine and use it from a desktop browser or as an app on your phone, also offline. There's no database: the notes are ordinary files, and their history is kept by [jj](https://jj-vcs.github.io/jj/) (Jujutsu, a version control system that works with git).

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="web/e2e/__screenshots__/tasks.spec.ts/tasks-desktop-dark.png">
  <img alt="The Tasks page: tasks grouped by what needs attention, is waiting or is blocked, then ideas, then to-dos found in notes" src="web/e2e/__screenshots__/tasks.spec.ts/tasks-desktop-light.png">
</picture>

It's a personal project for one user on a few devices, built around how its author takes notes. It isn't a full replacement for LogSeq: block references, embeds, queries and plugins aren't supported. They're shown as plain text and left as they are in the files.

## What it does

- **Journal.** Tracker opens on today's page. A calendar leads to the other days, and a day can have its own color.
- **Links in both directions.** Write `[[Page]]` or `#tag`, and the linked page lists every place that mentions it. Renaming a page updates the links to it.
- **Tasks.** A page with `type:: task` has a next step, a blocker and a deadline (`next friday` works). The Tasks page shows what needs attention, what's waiting and what's blocked, followed by the `TODO`s and `LATER`s from all notes.
- **Sparks.** Pages with `type:: spark` are ideas to keep without having to act on them.
- **Editing in place.** Click a bullet to edit its Markdown while the rest stays rendered. Bullets can be dragged, changes undone, and obvious misspellings are corrected.
- **Phone and offline.** It installs as an app. Edits made offline are sent once the server can be reached, and merged with what changed in the meantime. If both sides changed the same text, both versions are kept.
- **Privacy mode.** One button blurs everything but the bullet you're working on, for when others can see your screen.
- **Search**, in all notes, journals and done tasks.
- **AI, only if you set it up.** Ask questions about your notes, find pages by meaning, and see related notes while you write, with Claude or Gemini. See [what is sent](#ai).

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="web/e2e/__screenshots__/page.spec.ts/project-alpha-desktop-dark.png">
  <img alt="A page with its properties and bullets, and below them the journal entries that link to it" src="web/e2e/__screenshots__/page.spec.ts/project-alpha-desktop-light.png">
</picture>

## Your data

- Notes are Markdown files in a directory you choose. Text you don't edit isn't reformatted.
- What you edit is committed to that directory's jj repository, after 10 minutes without changes or at most an hour. Tracker never pushes it anywhere, so **backups are up to you**.
- Without AI, nothing leaves your server and your devices: no analytics, no CDNs, no remote fonts.

## Try it

You need Rust ([rustup](https://rustup.rs)), a C++ compiler, Node.js with `npm`, `make`, and [jj](https://jj-vcs.github.io/jj/latest/install-and-setup/). Tracker is developed and used on Linux; other systems are untested.

In a clone of this repository:
```sh
make build dev-graph
target/release/tracker target/dev-graph
```
Then open <http://localhost:4747>. These are made-up notes, so change anything you like.

## Use it with your notes

The notes directory must be the root of a jj repository. To start with an empty one:
```sh
mkdir ~/notes && cd ~/notes
jj git init --colocate
```
For existing LogSeq notes, run only `jj git init --colocate` in their directory (the one with `pages/` and `journals/`). It also works if they're already in git. Make a backup first.

Then, from the clone:
```sh
target/release/tracker ~/notes
```

| Option | |
|---|---|
| `--port 8080` | Another port than 4747 |
| `--listen-all` | Accept connections from other devices, not only from this machine |
| `--bind ADDRESS` | Listen on this address only |
| `--approve-devices` | Only let in devices you have approved |

> [!WARNING]
> Tracker has no passwords. With `--listen-all` or `--bind`, anyone who can reach the port can read and change your notes, unless you add `--approve-devices`. It's made for a home network or a VPN, not for the open internet.

### Approving devices
With `--approve-devices`, a new device shows "Access denied" and a short code. Approve it on the server, then reload the page:
```sh
target/release/tracker devices --dir ~/notes            # waiting codes and approved devices
target/release/tracker devices --dir ~/notes allow K7QM3P --name Phone
target/release/tracker devices --dir ~/notes revoke Phone
```

### On a phone
Installing the app and working offline need HTTPS. Put a reverse proxy in front that serves Tracker at the root of its own host name. [`docker/INSTALL.md`](docker/INSTALL.md) has the details, and a ready-made setup for Traefik.

### Docker
```sh
docker build -t tracker .
docker run -d --name tracker -p 127.0.0.1:4747:4747 \
  -v ~/notes:/notes --user "$(id -u):$(id -g)" -e TZ=Europe/Zurich tracker
docker exec tracker tracker devices allow K7QM3P --name Phone
```
- Devices always have to be approved here, including the browser on the same machine.
- Set `TZ` to your time zone, because "today" is the server's date.
- The notes are never stored in the container. It refuses to start unless a jj repository is mounted at `/notes` and the `--user` can write to it.
- For Docker Compose, there's a [`compose.yaml`](compose.yaml), with its settings in [`docker/env.example`](docker/env.example).
- `make docker` also puts a version on the image, and `make docker-package` packs it for another machine. Both need a clone made with jj (`jj git clone`), or `jj git init --colocate` run in the clone.

## Settings

Settings can be changed on the settings page. They're kept in an optional file named `.tracker`, in the notes directory:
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

### AI
AI is off unless `.tracker` has the sections for it. API keys don't go in that file, because it's versioned with the notes. Set `ANTHROPIC_API_KEY` or `GEMINI_API_KEY` in the server's environment (in Docker: `-e ANTHROPIC_API_KEY`).

**With an assistant, each question sends all your notes to that provider**, complete, with code, URLs and done tasks. That only happens when you press Enter or "Ask AI" on the Search page, never while typing (D-046). A question can cost a lot more than usual if the provider hasn't seen the notes in the last few minutes: with Claude Opus 5.6, 800 KB of notes come to very roughly $1, and a few cents for further questions within 5 minutes.

**With embeddings on, all your notes are sent to that provider**, sentence by sentence (without code and URLs), along with what you type after `#` or `[[`. In return, the autocomplete also suggests pages by meaning, on a purple background (D-041), and the Search page finds sentences by meaning, for which it sends what you type there (D-046). The results are kept in `.jj/tracker/embeddings.redb`, which can be deleted at any time.

In wide windows (from 1300 px), related notes then show next to the text while you write; for that, the entry is sent each time you pause. **With ranking on, the entry and the notes found are also sent to its provider**, each time you pause (D-063).

## Development

```
crates/tracker   the program: command line, web server, embedded UI
crates/graph     finds, parses and indexes pages and journals
crates/vcs       runs jj
crates/spell     spelling
crates/ai        AI providers (Claude, Gemini)
web/             the UI: Svelte 5, TypeScript, Vite
tests/fixtures/  made-up notes for tests and development
documents/       design, requirements and decisions
```

Coverage and the screenshot tests need a one-time setup:
```sh
rustup component add llvm-tools-preview
cargo install cargo-llvm-cov
cd web && npm install && npx playwright install chromium
```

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

The [documentation](documents/README.md) starts with the vision and the architecture. The `D-xxx` numbers here and in the code refer to the [decision log](documents/decisions.md). Bugs are written up in [documents/bugs/](documents/bugs/README.md).
