# Feature requests

What the user has asked for and isn't built yet. **Wish** is what was asked; **Notes** are what the current code and decisions mean for it, and **Open** is still to be decided. When one is built, its behaviour moves to [requirements.md](requirements.md), its choices to [decisions.md](decisions.md), and it's removed here. Ideas nobody has asked for yet, or that were postponed, are in [future.md](future.md).

## FR-1 — Settings page (2026-12-26, requested)
**Wish:**
- Change the `.tracker` file from the UI, without SSH to the server. This is the bare minimum.
- See useful information on the same page: the logs, and how far the embeddings are.
- More may be added later, so the page should have room for it.

**Notes:**
- D-040 says that Tracker never writes `.tracker`. This changes that.
- A mistake in `.tracker` stops the server from starting (S8), and then the page can't be used to fix it. So the text has to be checked before it's saved, with the line and the reason shown.
- Changes take effect at the next start (D-040). Without SSH there's no way to restart, so saving should apply them, or the page needs a way to restart.
- API keys stay in environment variables, as `.tracker` is versioned with the notes (D-040). The page can show whether a key is set, never the key.
- Logs only go to the container's output today. To show them, the server has to keep the latest lines itself.
- Embedding progress: how many sentences are stored out of how many, and if it's waiting after an error, the error and the time of the next try.

**Open:**
- Edit `.tracker` as text, or with a form? A form must keep the file's comments.
- How many log lines to keep, and whether they should survive a restart.

## FR-2 — Today as the landing page (2026-12-26, requested)
**Wish:** opening Tracker shows today's journal. The empty start page is quite useless.

**Notes:**
- `/` now says "Pick a page or journal from the sidebar." (D-047). `/today` already opens today's journal with the cursor in a new empty block (J1), and creates no file until something is typed (D-027).

**Open:**
- Should the cursor be ready there too, as with the Today button? On a phone, that may open the keyboard each time the app is opened.
