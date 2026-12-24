# Project documentation

Working name: **Tracker**. It's a self-hosted web UI for a directory of LogSeq-style Markdown notes.

| Document | Contents |
|---|---|
| [vision.md](vision.md) | What we're building, why, and what's out of scope |
| [requirements.md](requirements.md) | Functional and non-functional requirements (MVP) |
| [architecture.md](architecture.md) | Tech stack, components, API sketch |
| [logseq-format.md](logseq-format.md) | The on-disk format we read and write |
| [offline-and-sync.md](offline-and-sync.md) | PWA, local cache, offline edits, jj-based conflict handling |
| [decisions.md](decisions.md) | Decision log (short ADR-style entries) |
| [future.md](future.md) | Features we've deliberately postponed (AI backend, etc.) |
| [open-questions.md](open-questions.md) | Things we haven't decided yet |

Reference graph for testing and design: `../Journals` (see logseq-format.md).

Conventions:
- Docs are Markdown and live in this directory, versioned with the code (jj).
- When we decide an open question, move it into `decisions.md` and update the affected doc.
