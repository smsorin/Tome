# Future work (post-MVP)

## AI backend integration
- The UI sends requests to *our* server, and the server calls the AI provider. API keys live only on the server and are never shipped to the client.
- Implement it as a backend module (`crates/ai` or similar) behind a provider-agnostic trait. A default provider would be Anthropic's Claude API.
- Possible features: summarise a page or week of journals, "ask my notes" (retrieval over the index), suggest links/tags, turn a quick note into structured blocks.
- Implications for today's design: keep the index queryable (backlinks, full text) so it can be fed into retrieval, keep the API layer extensible, and requests must work only online. Queue them offline or disable them.

## Other likely features
- Full-text search (tantivy).
- Block-level editing in rendered mode, drag/drop reordering, collapse state.
- Page rename with reference rewriting.
- Unlinked references.
- TODO/DONE task views across the graph.
- Graph/link visualisation.
- Conflict resolution UI (side-by-side merge) instead of "fix it manually".
- Assets upload (photos from phone into `assets/`).
- Templates for journal pages.
