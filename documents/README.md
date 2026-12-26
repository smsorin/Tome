# Project documentation

Project name: **Tracker**. It's a self-hosted web UI for a directory of LogSeq-style Markdown notes.

| Document | Contents |
|---|---|
| [vision.md](vision.md) | What we're building, why, and what's out of scope |
| [requirements.md](requirements.md) | Functional and non-functional requirements (MVP) |
| [architecture.md](architecture.md) | Tech stack, components, API sketch |
| [logseq-format.md](logseq-format.md) | The on-disk format we read and write |
| [offline-and-sync.md](offline-and-sync.md) | PWA, local cache, offline edits, jj-based conflict handling |
| [decisions.md](decisions.md) | Decision log (short ADR-style entries) |
| [feature-requests.md](feature-requests.md) | Features the user has asked for that aren't built yet |
| [future.md](future.md) | Features we've deliberately postponed (AI backend, etc.) |
| [open-questions.md](open-questions.md) | Things we haven't decided yet |
| [bugs/](bugs/README.md) | Bug reports: reproduction, root cause, fix, status |

Real notes live in `../Journals`. **Never touch, modify or run the server against that directory.** It's read-only reference material (see the stats in logseq-format.md). Development and tests use our own synthetic graph in `tests/fixtures/graph/`. A copy of the real notes will be made later for real-world use.

Conventions:
- Docs are Markdown and live in this directory, versioned with the code (jj).
- When we decide an open question, move it into `decisions.md` and update the affected doc.
- Instructions for AI agents (testing policy, hard rules) are in [`../CLAUDE.md`](../CLAUDE.md).
