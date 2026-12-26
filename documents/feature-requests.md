# Feature requests

What the user has asked for and isn't built yet. **Wish** is what was asked; **Notes** are what the current code and decisions mean for it, and **Open** is still to be decided. When one is built, its behaviour moves to [requirements.md](requirements.md), its choices to [decisions.md](decisions.md), and it's removed here. Ideas nobody has asked for yet, or that were postponed, are in [future.md](future.md).

## FR-1 — Settings page (2026-12-26, requested)
**Wish:**
- Change the `.tracker` file from the UI, without SSH to the server. This is the bare minimum.
- See useful information on the same page: the logs, and how far the embeddings are.
- More may be added later, so the page should have room for it.
- Edit `.tracker` both ways: as a form, and as raw text, with the same rendered/raw switch as on pages (E2).

**Notes:**
- D-040 says that Tracker never writes `.tracker`. This changes that.
- A mistake in `.tracker` stops the server from starting (S8), and then the page can't be used to fix it. So the text has to be checked before it's saved, with the line and the reason shown.
- Changes take effect at the next start (D-040). Without SSH there's no way to restart, so saving should apply them, or the page needs a way to restart.
- Saving from the form must change only the settings edited, and keep the file's comments and the rest as they are, like block edits on pages (E6).
- API keys stay in environment variables, as `.tracker` is versioned with the notes (D-040). The page can show whether a key is set, never the key.
- Logs only go to the container's output today. To show them, the server has to keep the latest lines itself.
- Embedding progress: how many sentences are stored out of how many, and if it's waiting after an error, the error and the time of the next try.

**Open:**
- How many log lines to keep, and whether they should survive a restart.

## FR-2 — Today as the landing page (2026-12-26, requested)
**Wish:** opening Tracker shows today's journal. The empty start page is quite useless.

**Notes:**
- `/` now says "Pick a page or journal from the sidebar." (D-047). `/today` already opens today's journal with the cursor in a new empty block (J1), and creates no file until something is typed (D-027).

**Open:**
- Should the cursor be ready there too, as with the Today button? On a phone, that may open the keyboard each time the app is opened.

## FR-3 — Commit changes to the notes by itself (2026-12-26, requested)
**Wish:** the user noticed that changes to the notes haven't been committed, and thought this was covered. Some uncommitted changes are fine, but not for longer than a few hours. Keep it simple: Tracker's own edits decide when to commit, everything is committed, and changes made by something else aren't looked for (D-052).

**Notes:**
- It was decided (V1, V4, D-010, D-022) but never built, as [offline-and-sync.md](offline-and-sync.md#commit-batching) says: what's written in Tracker stays in the working-copy commit until someone commits by hand.
- The decided rule is well within the wish: a commit after 10 minutes without edits, or after 1 hour of continuous editing.
- The text isn't lost meanwhile: it's in the files, and jj snapshots them when Tracker reads the version. What's missing is a described commit, and `main` moving to it.

**To check when building it:**
- What has piled up until now goes into the first commit, after the first edit.
- A failing commit must be noticed: logged, and shown on the settings page (FR-1) with the time of the last commit.

## FR-4 — Move bullets by drag and drop (2026-12-26, requested)
**Wish:** move bullets around on a page with the mouse. No keyboard shortcut for it: the user types on a steno keyboard, which may not have one like Alt+Up.

**Notes:**
- Fits the design: a move is an edit of the page's text, like Tab, and takes the bullet's children along. Saving stays as it is, and no dependency is needed.
- Should work by touch too (O1). The bullet's dot would be the handle, so that scrolling and tapping text still work.
- Undo only works inside the block being edited (D-027), so a wrong drop could only be dragged back. An undo for the whole page should come first; Delete and Tab would gain from it too.
- Bullets have no identity but their place in the file. One moved on one device and edited on another will probably conflict. IDs in the files would avoid that, but would be costly to go back on, so: no.

**Open:**
- Dragging to another page? Saves, the offline queue and merging all work on one page at a time, so that would need a change to how saving works, on the server and in the browser.
