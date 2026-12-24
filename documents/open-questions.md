# Open questions

These are pending the user's answers. Move each one to decisions.md once answered. Answered on 2026-12-24: network/auth (D-008), block refs (D-007, D-013), commits (D-010), versioning (D-011), editing (D-012), dates (D-009), scale (D-015).

## Repository
1. **`../Journals` is a git repo, not jj.** Should we run `jj git init --colocate` there (git keeps working side by side)? Should the server refuse to start in a non-jj directory, or offer to initialise it?
2. **Remotes:** the git repo may be pushed somewhere. Should the backend ever push/fetch, or is that always manual?
3. **Should batched commits go into history directly** (`jj commit`, i.e. on top of `@-`), or into a dedicated branch/bookmark? And should the server move a bookmark (e.g. `main`) forward?
4. **Conflicted files and auto-commit:** commit conflicted state as-is (jj allows it), or hold off until resolved?

## Editing
5. **Quick add on mobile:** a single-line "add to today" input that appends a top-level bullet, in addition to opening today's page in the editor?
6. **Daily template:** should a new journal page start empty or from a template?

## UI
7. **Theme:** light/dark/follow system? Any visual preference (LogSeq-like, minimal)?
8. **Desktop layout:** left sidebar (pages/journals), backlinks below the page or in a right sidebar?
9. **Frontend stack:** OK with Svelte + TypeScript (D-002)?
10. **Base path:** will the reverse proxy serve this at the root of a (sub)domain, or under a path like `/notes/`?

## Misc
11. **Project name:** keep "Tracker"?
12. **Default port**, and should it bind to all interfaces (needed for phone access over LAN/VPN) or only to localhost behind the proxy?
13. **AI provider** later, and whether notes may be sent to a hosted provider at all.
