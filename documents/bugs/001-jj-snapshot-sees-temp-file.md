# 001: jj fails to snapshot while a save is being written

- **Found:** 2026-12-24, while adding offline support (D-030).
- **Status:** fixed (2026-12-24), with a regression test. See "If it comes back" below.
- **Area:** `crates/tracker/src/write.rs` (`atomic_write`), any jj call in `crates/vcs`.

## Symptoms
A request fails with HTTP 500 and the server logs:

```
ERROR tracker: request failed: jj log --no-graph -r @ -T commit_id: Internal error: Failed to snapshot the working copy
Caused by:
1: Failed to open file /tmp/tracker-e2e-FQ5vtD/pages/.tracker-FEAYPr.tmp
2: No such file or directory (os error 2)
```

(Variant: `1: Failed to stat file …/pages/.tracker-XXXXXX.tmp`.)

The failing request is not the save, but whatever else ran jj at the same moment: usually a page load (`GET /api/pages/{name}` reads the version with `jj log -r @`, which snapshots the working copy first). A `jj` command the user runs by hand in the graph during a save could fail the same way.

Seen once in `make check`: in `web/e2e/edit.spec.ts`, "the cursor goes where the block was clicked" (desktop-light) timed out after 30 s in `locator.boundingBox`, with the error above in the `[WebServer]` output at that time. Probably the page load failed and the block never appeared, though that link isn't proven. The spec passed 5 times out of 5 when run alone. It showed up after the offline work added background prefetching of the last 14 days' journals (`web/src/lib/prefetch.ts`), which means many more page reads overlapping the edit tests' saves on the same server (port 4749).

## Root cause
`atomic_write` wrote the new content to a temp file (`.tracker-XXXXXX.tmp`) **in the target's directory**, which is inside the jj working copy, then renamed it over the target. jj snapshots the working copy at the start of every command. If a snapshot ran between the temp file's creation and its rename, jj listed the temp file, then failed to open or stat it because it had already been renamed away. If the snapshot was quick enough to read it, the temp file would instead be recorded in the working-copy commit, then deleted again by the next snapshot: noise in history.

Saves are serialized (`AppState::writes`), but reads aren't serialized with them, and can't be serialized with the user's own jj runs anyway.

## How to reproduce
Regression test (fails every time with the old code, in about 0.03 s):

```
cargo test -p tracker --lib writes_are_never_seen_half_done_by_jj
```

It inits a jj repo in a temp dir. One thread calls `atomic_write` on `pages/a.md` in a loop, while the main thread calls `vcs::Repo::current_version()` 40 times. It also checks that the commit contains only `pages/a.md`. To see it fail, change `tmp_dir` in `atomic_write` back to `dir` (the target's directory).

Without Rust, with a throwaway repo (never in `../Journals`). Save as a script and run it with `bash`:

```
d=$(mktemp -d)
cd "$d" && jj git init --colocate --quiet && mkdir pages
( while true; do echo x > pages/.t.tmp && mv pages/.t.tmp pages/a.md; done ) &
w=$!
n=0
for i in $(seq 200); do jj log --no-graph -r @ -T commit_id >/dev/null 2>err || break; n=$i; done
kill $w
echo "ok iterations before failure: $n"; head -2 err
cd /; rm -rf "$d"
```

With jj 0.47.1 this stopped after 5 iterations with "Internal error: Failed to snapshot the working copy". It shows jj's behaviour, not Tracker's, so it still fails after the fix. That is expected.

A note on approach: a first attempt that only ran `current_version()` from 8 threads at once (jj against jj, no writes) did **not** reproduce it. jj handles concurrent commands fine; the trigger is a file vanishing between jj listing and reading it.

## Fix
`atomic_write` now creates the temp file in `<root>/.jj/`. jj never snapshots `.jj/`, and since `.jj` is in the graph's root, the rename stays on one filesystem and remains atomic. Without a `.jj` directory (only plain temp dirs in unit tests; the server refuses non-jj directories, D-023), it falls back to the target's directory.

## If it comes back
- The same class of failure can still come from **other programs** writing short-lived files in the graph: an editor's swap or backup files (vim `.swp`, `~` files), sync tools, or LogSeq itself. Then the vanished file is named in the error, and it isn't `.tracker-*`.
- Possible further measures, none done yet:
  - Retry a jj command once when stderr contains "Failed to snapshot the working copy".
  - Read versions with `--ignore-working-copy`, and snapshot explicitly under the write lock. The file watcher (not built yet) will need an answer for external changes anyway.
  - Teach jj to ignore temp-file patterns through the graph's `.gitignore`. That's the user's file, so ask first.
- To stress the e2e path: `make visual-prereqs`, then run `cd web && npx playwright test e2e/edit.spec.ts` several times, and grep the output for `Failed to snapshot`. Don't use `--repeat-each`: the edit tests create pages named after the project and collide when repeated against one server.
