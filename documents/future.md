# Future work (post-MVP)

## AI backend integration
- The UI sends requests to *our* server, and the server calls the AI provider. API keys live only on the server and are never shipped to the client.
- The provider-agnostic interfaces and the **Anthropic Claude** and **Google Gemini** providers exist in `crates/ai` (D-039). Providers and models are chosen in `.tracker` (D-040). Embeddings suggest related pages in the autocomplete (D-041); and find sentences on the search page, where the assistant also answers questions (D-046).
- Notes, or parts of them, **will be sent to the chosen provider**. This is the accepted exception to the privacy rule (D-014, D-018). Only the server sends them. The assistant gets all of them, but only for an explicit request (D-046); ranking related notes, if turned on, sends a few of them while writing (D-063); embeddings, if turned on, need all of it (D-041).
- Possible features: summarise a page or week of journals, streaming the answers to questions, notes too big for the model (retrieval over the index), suggest links/tags, turn a quick note into structured blocks.
- Chatting about the notes in the providers' own apps, over MCP, is **on hold** (D-042).
- Implications for today's design: keep the index queryable (backlinks, full text) so it can be fed into retrieval, keep the API layer extensible, and requests must work only online. Queue them offline or disable them.

## Other likely features
- Full-text search (tantivy).
- Collapse state. (Drag and drop of blocks: [FR-4](feature-requests.md).)
- Page rename with reference rewriting: requested, [FR-8](feature-requests.md).
- Unlinked references.
- TODO/DONE task views across the graph.
- Graph/link visualisation.
- Conflict resolution UI (side-by-side merge) instead of "fix it manually".
- Pushing to a remote (dropped from the MVP, D-033): a daily `jj git push` of `main`, never forced. In Docker it would need an SSH client, mounted credentials and a passwd entry for the `--user` uid.
- Assets upload (photos from phone into `assets/`).
