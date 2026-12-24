# Vision

## One-liner
A single Rust binary that you start inside a LogSeq notes directory. It serves a web UI where you can browse, search, add and edit notes, from a desktop browser or from a phone set up as an installable offline-capable app.

## Motivation
- The notes are plain Markdown files that LogSeq created. We want to keep the format and not be tied to the LogSeq app.
- The UI should be reachable from any device, phone included, and should still work for quick journaling when offline.
- The notes directory is a **jj** repository, so version control gives us history and conflict resolution.
- It's a base for features we'll add later, AI-assisted ones in particular, which run through the backend.

## Core pillars (in priority order)
1. **References.** `[[Page]]` and `#tag` / `#[[multi word tag]]` links work in both directions, with backlinks ("Linked references") on every page.
2. **Journal.** Daily journal pages and a one-tap **Today** shortcut for adding a note right away.
3. **Browse and edit.** Navigate all pages and journals, create new pages, edit existing ones.
4. **Rendered and raw views.** Toggle between rendered Markdown and the raw file text.
5. **Mobile and offline.** Responsive UI, installable PWA, a local cache of recently used content, offline journal entries that sync later.
6. **Safe writes.** Changes never silently overwrite each other. Conflicts go through jj, and when it can't resolve them the user is told.

## Non-goals (for now)
- LogSeq block references and embeds (`((uuid))`, `{{embed ...}}`): not supported. See open questions.
- Full LogSeq feature parity (queries, whiteboards, flashcards, plugins, PDF annotations).
- Multi-user or multi-tenant use, and authentication. It's a single user on a trusted network, possibly on several devices.
- Full offline mirror of the whole graph: only a cache.
- Real-time collaborative editing.
