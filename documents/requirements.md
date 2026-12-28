# Requirements (MVP)

IDs are for cross-referencing in issues and commits.

## Startup / server
- **S1** Run as a single binary: `tome [DIR]` (defaults to the current directory). DIR is the root of the LogSeq graph (it contains `pages/`, `journals/`, optionally `logseq/config.edn`).
- **S2** The binary serves the web UI and a JSON API. The frontend assets are embedded in the binary, with no separate deploy.
- **S3** Listens on **`127.0.0.1:4747`** by default. `--port <N>` changes the port. `--listen-all` binds to all interfaces (`0.0.0.0` / `::`), and `--bind <ADDR>` gives full control. No authentication: the network is trusted (LAN/VPN). HTTPS comes from a reverse proxy in front, which serves the app at the root of its own domain (no base-path support needed).
- **S4** On startup, index all `.md` files (pages, journals, references). Keep the index updated when files change on disk, whether through external edits, `jj` operations or LogSeq itself (file watcher).
- **S5** DIR must be a jj repo (colocated with git is fine). If it isn't, the server refuses to start and prints a hint (`jj git init --colocate`). It never initialises a repo on its own.
- **S6** A Docker image runs the server. The notes directory must be mounted from outside (`-v /path/to/notes:/notes`): without a mounted volume, with a directory that isn't a jj repo, or with one the server can't write to, it refuses to start with a hint (D-032).
- **S7** Only approved devices can use the app (`--approve-devices`, on in the Docker image). A new device sees "Access denied" with a short code; running `tome devices allow CODE --name NAME` on the server and reloading lets it in for good. No passwords. `tome devices` lists waiting and approved devices, and `tome devices revoke NAME` removes one (D-034).
- **S8** Settings of a notes directory are in an optional TOML file, `.tome`, in its root. A mistake in it stops the server from starting, with the line and the reason. API keys are never read from it, only from environment variables (D-040). It can be changed on the settings page, as a form or as text, at once in effect; mistakes are refused there. The page also shows the log, how far the embeddings are, and the last commit (D-058).

## Browsing
- **B1** List all pages (sortable and filterable by name, with recently modified first as an option). The sidebar lists the most recent pages first by default; a small **Recent** toggle (remembered per browser) switches to listing them by name. Recent is the later of the day the page was last edited and the date of the latest journal that mentions it. On desktop the list can be closed with a click on **Pages**, is closed at first, and stays as it was left (per browser); on phones it's in the menu. Filtering is not done yet.
- **B2** List journals in reverse chronological order, with infinite scroll through previous days like LogSeq's journal view.
- **B3** Open any page or journal by name.
- **B4** Namespaced pages (`a/b/c`) are shown with their hierarchy.
- **B5** Search: a **Search** page (`/search`) finds text in all pages, journals and done tasks, and shows the first 10 pages with the matching lines, highlighted. *(Done with grep, D-044.)* With AI set up, it also finds sentences close in meaning, and answers questions from all the notes. *(Done, D-046.)* Searching by page name (quick switcher), ranking and indexes come later.

## References
- **R1** Parse `[[Page Name]]`, `#tag`, and `#[[Multi Word Tag]]` as links to pages. Tags and page links point to the same page namespace (LogSeq semantics).
- **R2** Rendered links are clickable and navigate to the target page.
- **R3** Links to pages that don't exist yet still work: opening one shows an empty page that is created on first edit.
- **R4** Every page shows **Linked references** (backlinks): blocks in other pages/journals that reference it, grouped by source page, with context.
- **R5** (Nice to have) **Unlinked references**: plain-text mentions of the page name.
- **R6** Name matching is case-insensitive, and aliases (`alias::` property) resolve to the same page.
- **R7** When editing, typing `[[` or `#` gives autocomplete over the names of existing pages, and over names that are linked to but have no page yet (D-068).
- **R9** The same autocomplete also suggests pages close in meaning to what's typed (`#gifts` → `Christmas`), below the matches by name and on a different background. Needs embeddings to be set up and the server to be reachable. *(Done, D-041.)*
- **R8** A click on a page's title renames it, and changes the references to it and to the pages below it, in a commit of its own (D-059).

## Journal
- **J1** A **Today** button that's always visible (header on mobile, sidebar on desktop). It opens today's journal **immediately**, with the cursor in a new empty block at the end, ready to type. Journal pages are small, so this must feel instant. Opening Tome (`/`) shows today's journal too, but without a cursor, so that phones keep their keyboard closed (D-057).
- **J2** Today's journal file is created on first write if it doesn't exist, with the filename format from the graph's config (default `yyyy_MM_dd.md`).
- **J5** "Today" is always the **server's date** (server timezone), also when the client is offline or in another timezone.
- **J3** No separate quick-add widget. **Offline:** if today's page isn't cached, show an empty page right away and let the user type. The edit is based on the last known version and reconciled by the jj merge path when back online. Never block typing on the network. *(Done, D-031.)*
- **J6** No journal templates: new journal pages start empty.
- **J4** Navigate to previous and next days, and jump to a date. The sidebar shows journals as a **calendar** of one month (today's by default, with previous/next month buttons): today is filled in, days with a journal are tinted and open it.
- **J7** A journal's `color:: <CSS color>` page property (`#rgb`, `#rrggbb`, with optional alpha, or a color name such as `teal`) is its **day color**: its header becomes a banner in that color, and its day in the calendar is filled with it. Other values are ignored (shown as a plain property). Pages other than journals have no day color.

## Tasks
- **T1** A page is a **task** when its page properties include `type:: task`. Task pages show a **TASK banner** with the state, the blocker, the next step and the deadline.
- **T2** `next::` holds what needs to happen next (Markdown, links allowed). `blocker::` holds what stands in the way: something outside, often out of the user's control, that has to happen before the task can go on (Markdown, links allowed). `deadline::` is a date, year first (`2026-12-28`) or day first (`28/12/2026`), with `-`, `/` or `.` between the parts (D-047). Typed in words (`next week`, `in 20 days`, `friday`), it's saved as the date that means (D-050). All are optional page properties, and a task can have any mix of them.
- **T3** States:
  - **Done:** the file has been moved to `done/` in the graph root.
  - **Needs attention:** open, with an unreadable deadline or one that has passed; or without a blocker and missing a next step or a deadline.
  - **Blocked:** any other open task with a blocker. It needs neither a next step nor a deadline.
  - **Waiting:** any other open task: it has a next step and a deadline of today or later.

  All dates are judged by the **server's date** (D-009).
- **T4** A **Tasks** page (`/tasks`, opened with an icon next to Today, or the word Tasks in the phone's top bar) lists open tasks in four groups: **Needs attention**, **Waiting**, **Blocked** and **Sparks** (T8). In each, the most overdue come first, then by deadline, then undated by title. The list is loaded again when a save finishes while it's open.
- **T5** `done/` is **not indexed**: done tasks aren't in the page list or the tasks page, and their own links don't create backlinks. Links *to* a done task, by title or alias, still open it, with a Done banner, and are listed as its linked references.
- **T6** Clicking the TASK banner edits the task's properties (`type::`, `next::`, `blocker::`, `deadline::`) like a block, with the cursor on the field clicked (one that isn't there yet is added, and dropped again if nothing is typed); an open task always has a Blocker field, "—" when empty; the banner updates as soon as the edit is saved. Making a page a task means adding `type:: task` by hand. **Mark done** in the banner moves the task's file to `done/`, and **Reopen** moves it back to `pages/`. Both need the server, so they're greyed out offline.
- **T7** Links to a task (open or done, by title or alias) carry a small **TASK** badge wherever notes are shown: blocks, properties and linked references. Links to a spark carry a **SPARK** badge.
- **T8** A **spark** (`type:: spark`) is an idea to keep, which the user might otherwise forget. It has the same properties as a task and is marked done the same way, but requires none of them. Its state is **Idea**, unless it has a deadline that is unreadable or has passed: then it needs attention like a task. Its banner says SPARK.
- **T10** A blocker can link to other pages and tasks, so tasks can be chained into a plan. A task shows how many other open tasks and sparks link to it in their `blocker::`, as **Blocks 2 others**, on the Tasks page and in its banner, to see which one would unblock the most (D-054).
- **T9** Below the four groups, the Tasks page lists the **to-dos in notes**: blocks on any page or journal that start with `TODO`, `DOING`, `LATER`, `NOW` or `WAITING`, under a link to their page. Done and canceled ones aren't listed. The most recent come first, 15 at a time; **Show more** adds the next 15 (D-051). Their labels can be clicked as on their page (M7), and the list stays in order, with the finished ones, until the page is left (D-065).

## Editing
- **E1** Editing is **block-based and inline**. The block (bullet/paragraph) under the cursor is shown as **raw text**, and everything else on the page stays **rendered**. Moving the cursor or focus to another block switches which one is raw. This is LogSeq's model.
- **E2** A per-page toggle shows the **whole file as raw text** (a full raw editor). The choice is remembered.
- **E3** Standard outline keys: Enter for a new block, Tab/Shift-Tab to indent/outdent, Backspace at the start to merge with the previous block, Delete at the end to pull up the next one. Up and down move by the lines as shown, and to the block above or below from the first or last one; Page Up and Page Down go straight to it (D-066).
- **E4** Create new pages.
- **E5** **Autosave**: debounced (~1 s after typing stops) and on blur. Each save carries the base jj version (see offline-and-sync.md).
- **E6** Preserve the file format. Only the edited block's text is spliced in, and everything else (properties, tabs, unknown syntax) stays byte-for-byte. The one exception: empty bullets are removed when an edited page is left (E8).
- **E8** Leaving a page that was edited (opening another, or closing the app) removes its **empty bullets**, unless there's text under them. Pages that were only read aren't changed (D-053). Those already in the notes can be removed on the settings page (D-060).
- **E9** Clicking anywhere **below the last entry** adds a new top-level one at the end, with the cursor in it. It's dropped again if nothing is typed (D-053).
- **E10** **Spelling:** once an entry is left, common misspellings in it are corrected and other unknown words underlined, with suggestions. Never in the entry being written. A click takes a correction back. American English is included; other Hunspell dictionaries and a Plover dictionary can be added. Can be switched off (D-061).
- **E11** Bullets can be **moved within a page** by dragging their dot, by mouse and touch, with everything under them. The last changes on a page can be **undone** with a button or Ctrl+Z (D-062).
- **E12** With embeddings on, wide windows show **related notes** from other pages next to the text while writing, and, if switched on, the most relevant ones picked by a language model on top. They never move the text (D-063).
- **E7** Use ready-made components for Markdown rendering and text editing, not hand-written ones (see architecture.md).

## Rendering
- **M1** CommonMark + GFM (tables, task lists, strikethrough, autolinks).
- **M2** LogSeq outline structure: nested bullets rendered as collapsible blocks.
- **M3** LogSeq extras that are commonly used: `TODO`/`DONE`/`NOW`/`LATER` markers, `key:: value` properties (rendered subtly or hidden), page properties at the top of the file.
- **M7** Clicking a task label switches it to the next one, and in the end back to where it was: `TODO` → `DOING` → `DONE` → `TODO`, and `LATER` → `NOW` → `DONE` → `LATER`. `WAITING` and `CANCELED` don't react, and no time tracking is written. Each naming has its own color. *(Done, D-035, D-064.)*
- **M4** Images and assets from `assets/` are served and displayed.
- **M5** Unsupported syntax (block refs, embeds, queries, macros) is rendered as visible literal text, never dropped.
- **M6** Conflicted files (jj conflict markers) are shown as raw text with a clear conflict banner.

## Mobile and offline
- **O1** Responsive layout that works on phone-sized screens, with touch-friendly controls.
- **O2** Installable as a PWA (manifest, icons, service worker). *(Done, D-030.)*
- **O3** App shell works offline. *(Done, D-030.)*
- **O4** Locally cache the pages/journals that have been viewed (and maybe the last N days of journals plus the page-name list for autocomplete). *(Done: viewed pages, the last 14 days of journals, the page list and tasks; D-030.)*
- **O5** Offline edits (journals first and foremost, but any cached page) are queued locally and synced when back online, on Android also with the app closed (best effort). *(Done, D-031, D-049.)*
- **O6** Clear UI indication of the online/offline state and of pending unsynced changes. *(Done, D-030, D-031.)*
- **O7** Sync conflicts that can't be auto-resolved are shown to the user, and the content isn't lost. Blocks added on two devices in the same place are all kept without asking. *(Done: a notice per conflicted page; D-031, D-055.)*

## Version control
- **V1** The backend auto-commits UI changes in batches: a commit after **10 minutes idle** or **1 hour of continuous editing**, whichever comes first. The commit message lists the files edited in Tome. The commit takes everything in the working copy, but changes made outside Tome don't start one (D-052). *(Done.)*
- **V2** The client always knows the jj version its content is based on. Offline or stale edits are applied **on top of that version** and then rebased/merged by jj onto the current state.
- **V3** If jj merges cleanly, nothing is shown to the user. If it conflicts, the file stays in the conflicted state, is **committed as-is** (jj supports conflicted commits), and the user is notified, then fixes it manually (for now).
- **V4** Auto-commits go into the **main history**: the server advances the `main` bookmark to each new commit. *(Done; the bookmark's name isn't configurable.)*
- **V5** *(Dropped for now, D-033.)* No push to a remote: backups of the notes are made outside Tome.
- **V6** Tests and development never use the real notes directory; they use synthetic fixture graphs created by the tests (temp dirs with `jj git init`).

## Non-functional
- **N1** Scale: the reference graph is ~250 files / 800 KB. Design for 10–100× that (tens of thousands of files) and single pages of several hundred KB. Indexing for search comes later, but data structures shouldn't preclude it.
- **N2** Never lose user text: writes are atomic (write temp + rename), and offline queue entries persist until acknowledged.
- **N3** Runs on Linux (primary). macOS/Windows are nice to have.
- **N4** No external services are required to run. AI integration comes later and is optional.
- **N5** **Privacy:** no data leaves the server and the user's devices. All assets are bundled, with no CDNs, telemetry or remote fonts.

## UI
- **U1** Small, efficient visuals: minimal chrome, small bundle, fast first paint. No heavy UI framework or component library.
- **U2** Desktop: a sidebar with navigation (Today, journals, pages, search). Mobile: a compact header with the same controls. Today, Tasks, Search and Privacy are icon buttons in one row (D-043).
- **U3** Detailed UI design happens per feature, as we get to it.
- **U4** **Privacy mode:** a **Privacy** button that's always in view (sidebar on desktop, header on mobile) blurs a page's notes so they can't be read at a glance. Only the current **root** stays readable: the first-level bullet being worked in, with everything under it. Pressing something blurred makes it the current one, and blurs the one before. *(Done, D-038.)*
