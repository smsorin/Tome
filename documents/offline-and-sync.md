# Offline support, versioning, sync and conflicts

## Goals
- The phone can be installed as a PWA and opens instantly, with or without network.
- Recently viewed pages and journals are readable offline.
- Journal notes can be **added and edited offline** and sync automatically later.
- jj is the merge engine. Non-overlapping changes merge silently, and real conflicts leave the page in a conflicted state and notify the user.

## Network assumptions
- The phone reaches the server over the same LAN or a VPN. The network is trusted, so there's **no login**.
- TLS is terminated by a reverse proxy the user sets up later. The server speaks plain HTTP. The service worker needs a secure context, which the proxy provides; `localhost` works for development.
- The server must work behind a proxy: no absolute URLs baked in, and it should respect a configurable base path (open question).

## Privacy
Notes are sensitive. **Nothing leaves the server and the user's devices.** All JS/CSS/fonts are bundled into the binary, with no CDNs, analytics, telemetry or remote fonts. Third-party libraries are vetted for phoning home. The future AI integration is the only exception; it's opt-in and goes through the server.

## Dates: server time only
"Today" and all timestamps use the **server's timezone**.
- The server publishes its IANA timezone (e.g. `Europe/Zurich`) in `/api/config`.
- Offline, the client computes "today" with `Intl.DateTimeFormat(..., {timeZone: serverTz})`. That's correct even when the phone is in another timezone, as long as the phone's clock (UTC) is right.

## Versions
- The server describes the state of the repo with a **jj commit id** (the "repo version"). Every response that returns page content includes the version it was read at, and SSE events push new versions.
- The client stores, per cached page, `{content, version}`, i.e. the jj commit at which that content was current.
- Commit ids of the working-copy commit change on every snapshot. Old ids stay resolvable through jj's evolution log (`jj evolog`) as long as they're not garbage-collected. The server must not GC aggressively; keep at least ~30 days.

## Write path

### Online edit (normal case)
Client sends `PUT /api/pages/{name}` with `{content | block splice, base_version}`.
1. If the file is unchanged since `base_version` → write it atomically, snapshot (`jj` snapshots the working copy), return the new version.
2. If it changed (another device or an external edit) → go through the **merge path** below. This is the same code path as offline sync.

### Offline edits
The client queues mutations in an IndexedDB **outbox**: `{id (idempotency key), page, new_content, base_version, created_at}`. On reconnect it sends them in order. An entry is removed only on server ack.

### Merge path (uses jj)
Given `base_version` B, the client's content for file F, and the current working copy W:
1. In a **dedicated jj workspace** owned by the server (`jj workspace add .tracker-merge`, outside the notes tree or ignored), create a commit `C = jj new B`, write F with the client's content. This is "the change made on top of the version we had".
2. Rebase C onto the current state (`jj rebase -s C -d @` relative to the main workspace's working-copy commit), or create a merge.
3. jj tells us if F is conflicted in the result:
   - **Clean** → take F from the result and write it into the main working copy, then ack with the new version.
   - **Conflict** → the file goes into a **conflicted state**. jj writes conflict markers, and the conflicted commit is kept. The UI shows a persistent notification ("Conflict in `journals/2026_12_24.md`") and renders the page as raw text with markers until the user fixes it manually (in the UI raw editor or via jj).
4. Clean up the temporary commits.

Using a separate workspace means the user's main working copy is never mid-merge. Spike this early: verify that the `jj` CLI gives us everything (conflict detection via `jj resolve --list` or templates), and that it works with the user's own concurrent jj usage.

## Commit batching
The backend auto-commits UI edits:
- A **batch** starts with the first uncommitted UI write.
- Commit when **10 minutes pass with no writes** (idle), or when the batch is **1 hour old** (continuous typing), whichever comes first.
- Message: the list of changed files, e.g. `tracker: journals/2026_12_24.md, pages/Foo.md`.
- Only the paths written by the UI are committed (`jj commit <paths> -m ...`). Unrelated changes the user has in the working copy stay in the working copy.
- A clean shutdown (SIGTERM/Ctrl-C) flushes the pending batch.
- Conflicted files are **committed as-is**, conflict included (jj represents conflicts in commits natively). A later commit resolves them.
- Commits land in the **main history**: after committing, the server moves the `main` bookmark (configurable name) to the new commit.

## Daily push
- Once a day the server runs `jj git push --bookmark main` to the configured remote (default `origin`). If the day's push was missed (server off or network down), it runs at the next startup or when the network returns.
- It flushes the pending commit batch first.
- It never force-pushes. If the push is rejected (the remote moved), it notifies the user; manual fix for now.
- Disable with config `push = false`.

## Interaction with external edits
The user may also edit files or run `jj` directly. The file watcher picks up changes, re-indexes, and emits SSE events, and open clients refresh unfocused blocks. If the block being edited changed underneath, the client keeps the local edit and the save goes through the merge path.

## Client cache policy
- Always cached: app shell, page-name list (for autocomplete and link rendering), server config (timezone, journal formats).
- Journals for the last ~14 days, plus every page opened in the last ~30 days. LRU eviction above a size cap.
- Not a full mirror, by design.

## Platform caveats
- iOS Safari has no Background Sync, so the client syncs on app open/focus/`online` events. Storage may be evicted if the PWA isn't installed to the home screen.
