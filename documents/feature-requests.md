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
- Nothing. Decided on 2026-12-26: the last 1,000 log lines, not kept after a restart.

## FR-2 — Today as the landing page (2026-12-26, requested)
**Wish:** opening Tracker shows today's journal. The empty start page is quite useless.

**Notes:**
- `/` now says "Pick a page or journal from the sidebar." (D-047). `/today` already opens today's journal with the cursor in a new empty block (J1), and creates no file until something is typed (D-027).

**Open:**
- Nothing. Decided on 2026-12-26: no cursor there, so that a phone's keyboard stays closed; the Today button still places it.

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
- Decided on 2026-12-26: within one page only, for now. Dragging to another page? Saves, the offline queue and merging all work on one page at a time, so that would need a change to how saving works, on the server and in the browser.

## FR-5 — Never change what the user is editing (2026-12-26, requested; a bug)
**Wish:** something keeps changing the page while a block is being edited. That's a general no-no: what has the user's focus only changes by what the user does (a key, a click on a suggestion). Fixes can be made once the focus has left the block.

The user sees it as new lines being eaten, with nothing else changing the files.

**Cause of the eaten lines, fixed on 2026-12-26** (commit ded4b195, D-053): it was the renderer. An empty bullet was drawn without any height once the cursor left it, so of several Enters in a row only the first seemed to work, though all were in the file. Measured: after Enter three times, the next block was one line lower instead of three. To be confirmed by the user with a new image. What's below is still to be built.

**Notes:** while editing, the page is replaced when:
- a save was merged with a change made elsewhere (another tab or device, LogSeq): the editor is made anew, with the cursor where editing began. **Reproduced** (2026-12-26): with another block changed elsewhere, new lines typed at the end of a block disappear about a second later, and the cursor jumps. Without a change elsewhere, autosave leaves the text and the cursor alone. (It did eat new lines until 2026-12-25 09:40, commit 510f9676.) D-027 allows this; the wish overrules it.
- that merge conflicts: the page switches to the raw view with the conflict markers.
- the app is shown again while the raw view has the focus but nothing is unsaved (D-049).
- the page list can't be loaded: the error is shown instead of the page.

What it takes:
- Just holding a merge back isn't enough: the next save would be compared with a version that already has part of the user's text, and conflict with itself. Typing during a merged save probably has this problem already. So a save must be able to carry the text it started from, also in the outbox and in the service worker.
- A conflict should wait too: the server doesn't write it while the user is typing, and the text stays in the outbox until the focus leaves.
- What was held back, or not refreshed, is shown when the focus leaves.

**Design** (2026-12-26, not built yet; after FR-10):
- `SaveRequest` gets an optional `base_content`: the text the edit started from, used instead of the file at `base_version`. When a merged result isn't shown yet, the next save sends what was sent before as `base_content`, with the new version. It's also kept in the outbox entry, and sent by `syncAll` and by the service worker.
- `PageView` holds a merged result back while a block or the raw editor has the focus, and shows it once the focus has left and nothing is unsaved. A refresh that was skipped is made up for then.
- Conflicts need nothing special: the user's version is in the merged file as it is, so the next save finds it there.
- An empty field added from the task banner counts as being edited, unlike the empty block on Today.
- The page list's error is shown above the page, not instead of it.
- Tests: the two cases reproduced on 2026-12-26 (new lines at the end of a block and the cursor, with another block changed elsewhere) in a real browser.

**Open:**
- Empty lines *inside* a block (Shift-Enter) are drawn as Markdown does: several in a row look like one, and those at the end aren't shown, nor when the block is opened again, though they stay in the file. Decided on 2026-12-26: keep that.
- Today opens with the cursor in an empty new block. Should the page around it still refresh when the app is shown again, as long as nothing was typed? Otherwise a phone left on Today would keep showing old text. Decided on 2026-12-26: yes.

## FR-6 — Collapsible page list (2026-12-26, requested)
**Wish:** on desktop, the Pages list in the sidebar can be collapsed, and is by default.

**Notes:**
- Remembered per browser, like the Recent toggle (B1), which is hidden along with the list.
- On phones the list is in the menu, and stays as it is.

## FR-7 — Spelling correction (2026-12-26, requested)
**Wish:**
- Misspellings are corrected, not only marked. That needs some confidence in the fix: an unknown word may be a project's name, while other mistakes are very obvious.
- Without AI first; AI may help where it's set up.
- The user writes English with stenography, using the Plover dictionary. Something specific to that would be ideal; plain English will do.
- Tracker comes with English, and others can add their own dictionaries.
- Can be switched on and off on the settings page (FR-1) and in `.tracker`.

**Notes:**
- **Not the browser's check:** a web page can't see what it finds or suggests, so Tracker couldn't apply it. It also doesn't know steno mistakes. So this needs a library: `spellbook` (Rust, MPL-2.0) reads Hunspell dictionaries, which exist for most languages. It calls itself alpha, so its results are to be checked first, and the licence of the English dictionary too.
- **On the server:** a block is sent when the focus leaves it, and the corrections come back. Dictionaries then don't make the app bigger, and are added in one place. Offline nothing is corrected.
- **Never in the block being edited** (FR-5), only after it was left.
- **When to correct** without asking: the word is in no dictionary, one candidate is clearly the closest, and nothing says it's a name. Otherwise it's only marked, with suggestions to click.
- **What counts as a name:** page titles and aliases, words that are used elsewhere in the notes, and words with capitals or digits. Links, code, URLs and properties are left alone.
- **Taking it back:** a corrected word is marked for a while. A click restores it, and it's not corrected again.
- **Steno:** strokes that Plover doesn't know come out as raw steno (`TKPWH`), which is easy to recognise. With a Plover dictionary (JSON, strokes to words), the closest strokes give the likely words, a much better guess than similar letters. The user's own file could be used, with the names they've added; whether Plover's may be shipped with Tracker depends on its licence.
- **Wrong but real words,** which steno often gives, are in every dictionary. Only AI would notice them: on request, showing each correction to accept or refuse.

**Tasks,** in order:
1. Find misspelt words with `spellbook` and English, on made-up notes: how often is the first suggestion right, and how often is a name taken for a mistake?
2. Mark them, with suggestions to click.
3. Correct the obvious ones, and take it back with a click.
4. Own dictionaries, and the switches.
5. Raw steno, with a Plover dictionary.
6. AI, on request.

**Open:**
- Nothing now. Decided on 2026-12-26: American English. How to add a Plover dictionary is left until it's needed; there only has to be a way.

## FR-8 — Rename pages (2026-12-26, requested)
**Wish:** edit a page's title. All references to it are then changed to the new one. A `#tag` may have to become `[[…]]`, so that longer titles work.

**Notes:**
- Was planned as R8. The index already knows every reference, by title or alias.
- References are written as `[[Page]]`, `#Page`, `#[[Page]]`, and as plain names in `tags::`. A `#Page` can stay one if the new title works as a tag; else it becomes `[[New title]]`. References by an alias still work and stay.
- It changes many files at once, unlike anything so far. It has to be done by the server in one go, like Mark done. Only the references change; the rest of each file stays byte-for-byte (E6).
- **Auto-commit (FR-3) should come first,** with a commit right before and after a rename, so that it can be undone.
- Done tasks aren't indexed (T5), but can contain references too, and can be renamed themselves.
- An edit of the old page that's still waiting on an offline device would create the old page again. The server has to know the page was renamed, or the old title is kept as an alias.
- Other pages that are being edited at that moment: their next save merges, which FR-5 has to get right first.

**Open:**
- The new title already exists: refuse, or merge the two pages? (Decided on 2026-12-26: refuse.)
- Pages below it (`Old/Child`): renamed along? (Decided on 2026-12-26: yes.)
- Journals can't be renamed, as their title is their date.

## FR-9 — Related fragments while writing (2026-12-26, requested; big, split into tasks)
**Wish:** on desktop, with AI set up, show fragments from other pages that are related to the block being edited, floating to the right of the text.
- The block with the focus is embedded, and the closest matches from pages other than the current one show immediately.
- Then a longer request asks the LLM to rank the fragments found by how relevant they could be to somebody writing that block, most likely in the middle of that discussion. When the answer comes, those fragments are shown as well.
- **Very important:** it never moves the user's text. Whatever comes up has its own scroll space.
- Requests are held back, so that typing doesn't cause one per key.

**Notes:**
- **Finding:** `Related::similar` (D-046) already finds the closest sentence per page or journal in the vectors in memory. New: leaving out the current page, and showing more than one sentence, as a fragment has to make sense by itself.
- **Room:** the sidebar and the text take 65rem (1040 px), and the text is aligned left. So a panel fits to the right of it from about 1300 px, without the text moving. In narrower windows there's none.
- **Privacy:** embedding the block sends nothing new, only sooner: its sentences are sent anyway once edits stop (D-041). The ranking does: the block and the fragments go to the assistant without being asked, while D-046 says that only happens on an explicit request. So it needs a switch of its own in `.tracker` (FR-1), off by default.
- **Speed and price:** `[ai.assistant]` is chosen for thorough answers, which can take minutes. Ranking happens many times an hour and should take seconds, so it needs its own, faster model setting.
- **Rate limits:** they're shared with embedding the notes. On Gemini's free tier (100 a minute) the two would get in each other's way.
- **No made-up text:** the LLM gets numbered fragments and answers with numbers only; Tracker shows its own text for them. Fragments are marked as material, not instructions, as in D-046.
- In privacy mode (D-038) the fragments are blurred. Offline there are none.

**Tasks,** in order. After 3 it's useful without the LLM; 4 decides if 5 and 6 are worth it.
1. **Server, finding:** an endpoint that takes the block's text and its page, and returns the closest fragments from other pages, with enough of the text around them. Tests with the fake embedder.
2. **The panel:** fixed at the right, with its own scrolling, only in wide windows. Each fragment has its page's title as a link. Screenshots prove that the text stays where it is, with and without the panel.
3. **When to ask:** only after typing has paused, when the block changed enough and has a few words. One request at a time; an answer for a block that was left is dropped. After a rate limit error it stops for a while. Results stay until better ones are there, so the panel doesn't flicker.
4. **The prompt:** a set of made-up notes and blocks with the fragments that should come first, and a small program (like `crates/ai/examples/similarity.rs`) to compare prompts and models by hand: are the right ones first, how long does it take, what does it cost.
5. **Server, ranking:** an endpoint for it with the prompt from 4, its own model setting and a time limit. An answer that can't be read counts as none.
6. **Showing the ranking:** the ranked fragments are added to the panel. Nothing jumps away under the mouse, and if the ranking fails, the first results just stay.
7. **Switches and docs:** in `.tracker` and on the settings page, apart for finding and ranking.

**Open:**
- How the ranked ones are shown: as a group of their own above the first results, or the first results put in the new order? (Decided on 2026-12-26: a group of their own, "Most relevant", so that nothing moves around.)
- Does the block alone say enough, or should the bullets above it be sent along? Short blocks ("ask him about it") mean little by themselves. (To be tried in 4.)
- Clicking a fragment: open its page, which leaves the block, or insert a link to it? (Decided on 2026-12-26: open it.)

## FR-10 — Resolve conflicts automatically (2026-12-26, requested)
**Wish:** new blocks competing for the last spot on a page will be very common. The backend should try to resolve that by itself. Other conflicts should also be resolved with a library when possible.

**Notes:**
- Saves are merged by line with `diffy`, by git's rules (D-026). Tried with git: all of these conflict, though people would see none: a block added at the end on both sides; the last block edited on one side and one added after it on the other; two neighbouring blocks edited; different words changed in one block.
- The first is a known limit of today's journal written on two devices (D-031).
- The merge is one function on the server (`crates/tracker/src/write.rs`), so this needs no change to saving, the outbox or the app.
- Proposed, each step only for what the one before leaves in conflict:
  1. **By line,** as now.
  2. **By block:** Tracker knows the blocks. Blocks added in the same place on both sides are all kept, in any order (the user's choice; the one saved first goes first), and edits of different blocks don't conflict. Small enough to write ourselves.
  3. **By word, in one block:** a library. `reconcile-text` merges words, needs only the three texts and never leaves markers. It's young (0.x), so its licence, dependencies and results are to be checked first.
  4. **Markers,** as now, for what's left.
- A word merge can give a sentence nobody wrote, without anybody noticing. So real overlaps (the same words changed on both sides, or a block edited on one side and deleted on the other) should stay conflicts.
- With auto-commit (FR-3), what was there before a merge can be found again.
- Fewer conflicts also make FR-5 easier, and the pages an offline device sends after a rename (FR-8).

**Design** (2026-12-26, not built yet), all in `write::merge`, first by line with `diffy` as now, and only on a conflict:
- **No new dependency:** `diffy` can merge by word too, with each word and each space as a line of its own. It reports overlaps, which `reconcile-text` doesn't.
- **Pieces:** a page is cut into its header properties (one piece per line, matched by key), the text before the first bullet, and one piece per block with its continuation lines. Blank lines after a piece aren't compared.
- **Matching:** the pieces of each side are matched in order with those of the base: equal, or similar enough (the same beginning and end, or shared words). What isn't matched was added or removed.
- **Added in the same place:** both are kept, the saved ones first, but first those of both sides that are indented deeper than the shallowest one, so that no child gets another parent. The same block added on both sides is kept once.
- **Edited on one side:** that one. On both: by word, and if that overlaps, both versions as two blocks. Edited on one side and removed on the other: the edited one is kept.
- **`conflict`** is then also true without markers, when two versions were kept or a removed block came back. The app must say so in words ("both versions were kept"), and only shows the raw view if there are markers (it already checks the text for them).
- **Markers** stay for the rest: the same header property changed on both sides, text before the first bullet, files that have markers already, and very long pages.
- **To test on many generated cases:** nothing typed on either side is lost, and merging a result again changes nothing (saves are sent twice after a lost answer).

**Open:**
- The same words changed on both sides: keep the markers, or keep both versions as two blocks? (Decided on 2026-12-26: two blocks under each other, with a notice, as markers turn the whole page raw.)

## FR-11 — Remove the empty bullets already in the notes (2026-12-26, requested)
**Wish:** a one-time clean-up of the empty bullets that piled up in all notes. New ones are removed when an edited page is left (E8).

**Notes:**
- After auto-commit (FR-3), with a commit right before and after, so that it can be undone.
- The same rules as when leaving a page (D-053): bullets with text under them stay, and pages with conflicts are left alone. That code (`tidy`) is in the browser, and would be needed on the server.
- Started by the user, with a button on the settings page (FR-1) that first says how many bullets on how many pages. This changes files that weren't edited, an exception to D-013.
