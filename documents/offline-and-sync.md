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
- The server publishes its IANA timezone (e.g. `Europe/Zurich`) in `/api/today` (`$TZ` if it names a zone, else the system's).
- Offline, the client computes "today" with `Intl.DateTimeFormat(..., {timeZone: serverTz})`. That's correct even when the phone is in another timezone, as long as the phone's clock (UTC) is right.

## Versions
- The server describes the state of the repo with a **jj commit id** (the "repo version"). Every response that returns page content includes the version it was read at, and SSE events push new versions.
- The client stores, per cached page, `{content, version}`, i.e. the jj commit at which that content was current.
- Commit ids of the working-copy commit change on every snapshot. Old ids stay resolvable through jj's evolution log (`jj evolog`) as long as they're not garbage-collected. The server must not GC aggressively; keep at least ~30 days.

## Write path

### Online edit (normal case)
Client sends `PUT /api/pages/{name}` with `{content, base_version}` (the full new file content), and with `base_content` if it hasn't shown the last merge yet (D-056).
1. If the file is unchanged since `base_version` → write it atomically, snapshot (`jj` snapshots the working copy), return the new version.
2. If it changed (another device or an external edit) → go through the **merge path** below. This is the same code path as offline sync.

The response is `{version, content, path, merged, conflict}`, where `content` is the file as written. The client shows the merged content when it differs from what it sent. If the user typed while the save was in flight, the client keeps its old base version, so the next save merges those edits too.

### Offline edits (D-031)
Every save goes into an IndexedDB **outbox** first (`web/src/lib/outbox.svelte.ts`), then to the server. There's one entry per page: `{title, content, base, at}`, the latest full content and the version it was edited from. A later save of the page replaces the entry, since it contains the earlier one. An entry is deleted only when the server has acknowledged that exact save (`at` matches), so text survives a closed tab, a crash or a lost connection (N2).
- Offline, nothing is sent: the save status says "Saved on this device" and the offline notice counts the pages waiting.
- Back online, an open page re-sends its own entry; `syncAll` sends the others, oldest first, at app start, on reconnect and when the app is shown again. Pages opened while they have an entry show the entry's content, edited from its base.
- No idempotency key is needed: a save is the full content plus its base, so sending it twice merges to the same file (base B, ours X, theirs X → X).
- A conflict in a background sync shows a notice linking to the page; a refused save (e.g. an unknown base version) shows the server's reason and stays in the outbox.
- With the app closed or in the background, the service worker sends the entries when the browser wakes it (below).
- Today offline without a copy opens an empty journal (J3): its title comes from the last `/api/today` (titles for yesterday to a month ahead), its date from the server's time zone, and its base is the repo version of that answer. If the journal was also written elsewhere meanwhile, the merge of two additions to an empty file conflicts; both versions are kept.

### Background sync (D-049)
Chrome, also on Android, can wake the service worker (`web/src/sw.ts`, `web/src/lib/background.ts`) while the app is closed:
- **Background Sync:** when the app goes to the background with entries waiting, it registers a one-off sync. Chrome runs it once there's *a* connection, which doesn't mean the server is reachable (it may need a VPN). If it isn't, Chrome tries again a few times and then gives up.
- **Periodic Background Sync:** a fallback for that, in the installed app only. Chrome decides when, at most every 12 hours. With nothing waiting, it uses no network.
- Entries stay in the outbox until acknowledged, so a failed sync loses nothing: the app sends them when it's next shown.

The app may only be suspended, with an editor still based on the old version. So for each save, the worker leaves a **receipt** (`web/src/lib/outbox-store.ts`), and the editor goes on from its version; from the old one, further typing would conflict with what the worker sent. A lock per page (Web Locks) keeps the app and the worker from sending the same page at once, and the worker does nothing while the app is on screen. Conflicts are reported when the app is next shown.

### Shown again (D-049)
When the app is shown again or reconnects, it sends what's waiting and reloads the page list, today's date, and the page or task list on screen. A page with unsaved text or a block being edited is left alone; its next save merges, and it's reloaded once the block is left (D-056). Today moves on to the new day's journal.

### Merge path (D-026)
Given `base_version` B, the client's content for file F, and the current file on disk:
1. Take the base from `base_content` if the client sent it (D-056). Otherwise read F at B with `jj file show -r B` (missing at B = empty). Old working-copy commit ids stay readable after jj rewrites them, and reading doesn't change the repo.
2. Three-way merge in the server: base = F at B, ours = the client's content, theirs = F on disk (diff3, git's rules). What conflicts by line is merged by block, and then by word (D-055).
3. **Clean** → write the result and ack with the new version.
   **Both versions kept** (the same words changed on both sides, or a block edited on one and removed on the other) → written as blocks, with a notice in the UI.
   **Conflict** in what isn't a block → write the result with git-style markers (`<<<<<<< your edit` … `=======` … `>>>>>>> saved version`). The UI shows a conflict banner and the raw editor until the user removes the markers. The conflicted text is committed like any other change.

An unknown base version (e.g. garbage-collected) is rejected with HTTP 409, and the client asks for a reload. Writes are serialized in the server.

D-011 originally planned to rebase in a separate jj workspace. A spike showed that this brings hidden commits back as divergent changes in the user's repo, so the merge is done in-process (see D-026).

## Commit batching
The backend auto-commits UI edits (`crates/tracker/src/commits.rs`, D-010, D-052):
- A **batch** starts with the first uncommitted UI write.
- Commit when **10 minutes pass with no writes** (idle), or when the batch is **1 hour old** (continuous typing), whichever comes first.
- Message: the list of files written by the UI, e.g. `tracker: journals/2026_12_24.md, pages/Foo.md`.
- Everything in the working copy is committed (`jj commit -m ...`), including changes made outside Tracker. Those don't start a batch: they wait for the next UI write (D-052).
- A clean shutdown (SIGTERM/Ctrl-C) flushes the pending batch.
- Conflicted files are **committed as-is**, conflict included (jj represents conflicts in commits natively). A later commit resolves them.
- Commits land in the **main history**: after committing, the server moves the `main` bookmark to the new commit, creating it if needed. Never backwards or sideways: then the commit is made, and a warning logged.
- A description the user gave the working copy stays, before the list of files.
- A failed commit is logged, and tried again after the usual wait.

## No remote push (D-033)
The server never pushes or fetches. Backing up the notes (and their `.jj`) is left to the machine they live on.

## Interaction with external edits
The user may also edit files or run `jj` directly. The file watcher picks up changes, re-indexes, and emits SSE events, and open clients refresh unfocused blocks. If the block being edited changed underneath, the client keeps the local edit and the save goes through the merge path.

## Client cache policy (D-030)
- App shell: precached by the service worker (`vite-plugin-pwa`). Navigations offline get `index.html`; `/api` is never handled by the worker. A new version waits for the user to click "Reload".
- API data: the app keeps the last response of every GET in IndexedDB (`web/src/lib/offline.ts`): the page list, tasks, every page opened, and the journals of the last 14 days, fetched in the background. Saves update the page's copy. The newest 500 entries are kept.
- Offline (the server can't be reached: a network error or a proxy's 502–504), the API returns the copy, and the UI says it's offline. Pages without a copy say so. The app pings `/api/health` until the server answers again.
- Not a full mirror, by design.
- The last `/api/today` answer (time zone, version, upcoming journal titles) is kept for offline dates and an empty Today page.

## Platform caveats
- iOS Safari (and Firefox) have no Background Sync, so there the client only syncs on app open, when shown again, and on `online` events. Storage may be evicted if the PWA isn't installed to the home screen.
