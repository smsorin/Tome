# Instructions for AI agents working on Tracker

Tracker is a Rust + Svelte web UI for a directory of LogSeq-style Markdown notes. Read `documents/README.md` first. The design, requirements and decision log (`documents/decisions.md`) live there. Keep the docs current: when a decision changes, update the affected doc and add or modify a `D-xxx` entry.

## Hard rules
- **Never touch `../Journals`** (the user's real notes). Don't read note contents, modify it, run jj in it, or point the server at it. Use `tests/fixtures/graph/` or temp repos made by tests.
- **Privacy:** no runtime network calls to third parties. Bundle all assets, with no CDNs, analytics or remote fonts (D-014). The future AI integration is the only, server-side exception.
- **Version control is jj, not git.** Record work with `jj commit -m "<message>"` when a request or an intermediate stage is finished, without asking. New code must have tests, and all tests must pass (`make check`) before committing.
- Files we don't edit are never rewritten. Unsupported syntax is shown raw and preserved byte-for-byte (D-013).

## Testing policy
Tests are a first-class part of every change, not a follow-up.

- **Plenty of tests.** Every feature and bug fix comes with tests in the same change: unit tests for logic, integration tests for API/VCS behaviour (against temp jj repos), and UI tests for anything user-visible. A bug fix starts with a failing test that reproduces it.
- **Coverage is measured and must stay above 95%**, line coverage, separately for:
  - Rust: `cargo llvm-cov` over the workspace.
  - Frontend (TypeScript/Svelte): Vitest with `@vitest/coverage-v8`.

  `make coverage` fails if either drops below 95%. Don't lower the threshold or add exclusions to get past it. If code is genuinely hard to test, restructure it so it can be tested (e.g. the binary is tested as a subprocess in `crates/tracker/tests/cli.rs`). Make anything that truly can't be tested minimal, and say so in the change.
  - The only coverage exclusions are generated types (`web/src/lib/bindings/`) and the frontend entry point `web/src/main.ts`, which only mounts `<App>` and is exercised by the visual tests. Adding another exclusion needs the user's OK.
  - The frontend also enforces statements and functions at 95%. Branch coverage is reported but not enforced, because compiled `.svelte` output contains compiler-generated branches.
- **Visual regression tests for the UI** use Playwright screenshot comparisons (`expect(page).toHaveScreenshot()`):
  - Tests live in `web/e2e/*.spec.ts` and import `test`/`expect` from `./fixtures.ts`, which freezes the clock at `FROZEN_NOW`. Baselines are in `web/e2e/__screenshots__/`.
  - Four projects: `desktop-light`, `desktop-dark`, `mobile-light`, `mobile-dark`. `web/e2e/serve.mjs` starts the real debug binary on port 4748 against a temp jj copy of the fixture graph. Tests that write (`e2e/edit.spec.ts`) use a second instance on port 4749, so they can't change what the read-only screenshots show. They run in all four projects at once against it, so each test uses its own page named after the project and screenshots only `main` (the sidebar lists every project's pages). Device approval (`e2e/devices.spec.ts`) uses a third instance on port 4750, started with `--approve-devices` on a fixed graph path so the test can run `tracker devices allow`.
  - Screenshots must be deterministic: fixed fixture data, fixed viewports, the bundled Inter font (never rely on system fonts), animations off, and a frozen clock.
  - Cover at least a **desktop** (1280×800) and a **mobile** (390×844) viewport, plus light and dark themes where relevant.
  - Every UI change adds or updates screenshots. Baselines are committed. A baseline is only updated deliberately (`--update-snapshots`), never to make a failing run pass without checking the diff.
  - A changed baseline file must mean changed pixels. Comparison is pixel-based with no colour tolerance (`threshold: 0`, at most 10 differing pixels for Chromium's corner anti-aliasing), re-recording only rewrites baselines whose pixels differ (`--update-snapshots=changed`), and `e2e/check-png-metadata.mjs` (run by `make visual`) rejects PNGs carrying metadata such as timestamps or text chunks. When a screenshot fails, the Playwright HTML report (`web/playwright-report/`) shows expected, actual and a highlighted diff image. Use those when showing the user what changed.
- **The user prefers to review how the UI looks rather than the code.** After any UI change:
  - Show the user the new or changed screenshots, side by side with the old baseline when it changed, and send them with the file-sharing tool if available.
  - Describe visual changes in terms of what the user will see.
  - Point out any unexpected visual diffs.
- Before reporting work as done, run `make check` (tests, coverage, visual tests, clippy, rustfmt, svelte-check) and report the actual result, including any failures.

## Commands
See the `Makefile` and `README.md`. Rust lives in `~/.cargo/bin` (the Makefile adds it to `PATH`). One-time setup: `rustup component add llvm-tools-preview`, `cargo install cargo-llvm-cov`, `cd web && npx playwright install chromium`.
- `make test`: Rust tests (regenerates TS bindings) + frontend checks.
- `make coverage`: coverage for Rust and frontend, enforcing 95%.
- `make visual`: Playwright visual regression tests. `make visual-update` re-records baselines (only deliberately).
- `make check`: everything above plus clippy and rustfmt.
- `make dev-server` / `make dev-web`: run locally against a scratch copy of the fixture graph.

## Releases
The version in the root `Cargo.toml` (`[workspace.package]`) and the `vX.Y.Z` tags must stay in sync: a tag `vX.Y.Z` only goes on a commit whose `Cargo.toml` says `X.Y.Z`. Images are versioned `vX.Y.Z-DATE-COMMIT` from it (D-048), so other commits need no version change. Only release when the user asks:
1. Set the version in `Cargo.toml`, and run `cargo update --workspace --offline` to update `Cargo.lock`.
2. Run `make check`, then `jj commit -m "Release vX.Y.Z"`.
3. Tag that commit: `jj tag set vX.Y.Z -r @-`. Every version change gets a new tag, and never tag without step 1. Tags are history: never move or delete one.

## Conventions
- Rust 2024 edition, `clippy -D warnings`, `rustfmt`. Keep `crates/graph` pure (no I/O beyond reading the graph, no HTTP, no VCS).
- API types are defined in Rust and exported to TypeScript via ts-rs. Commit the regenerated `web/src/lib/bindings/`.
- Prefer ready-made, well-maintained libraries over hand-written parsers or editors (D-012). Vet new dependencies for network calls.
- Keep the UI small and efficient (D-017).
