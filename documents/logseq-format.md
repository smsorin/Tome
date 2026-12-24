# LogSeq on-disk format (what we support)

Guiding rule: **we don't touch files unless the user edits them.** Anything we don't understand is shown as raw text and kept byte-for-byte. The long-term goal is to move off LogSeq entirely, so LogSeq compatibility matters for *reading* the existing graph, not for staying in sync with the LogSeq app forever.

## Reference graph: `../Journals` (surveyed 2026-12-24)
**Off limits: never modify it or run the server against it.** These numbers come from a one-time read-only structural survey (counts only). Our synthetic test graph (`tests/fixtures/graph/`) should mimic these traits: tabs, `:triple-lowbar`, `yyyy/MM/dd` journal titles, tags followed by punctuation, a few `((uuid))`/`id::`/`{{video}}`, multi-line blocks, a couple of non-outline files, `%`/`&` in page filenames, and one very large page.

| Metric | Value |
|---|---|
| Markdown files | 241 (129 journals, 69 pages, plus `logseq/` internals) |
| Size of `journals/` + `pages/` | ~800 KB. The largest single file is ~220 KB |
| VCS | **git**, not jj yet (see open questions) |
| `[[links]]` / `#tags` / `#[[tags]]` | 309 / ~576 / 2 |
| Block refs `((uuid))` / `id::` props | 10 / 10 (not supported: render raw) |
| Macros | `{{video ...}}` ×2 (render raw) |
| Markers | DONE 106, LATER 8, TODO 3, CANCELED 3 |
| Other properties | a handful (`Trigger::`, `Outcome::`, `Host::`, `Date::`) |
| Indentation | **tabs** everywhere, no space-indented bullets |
| Multi-line blocks | yes, ~195 continuation lines |
| Line endings | LF only |
| Assets / images / code fences | none in use (assets dir is empty) |
| Headings in blocks | a few (`- ## ...`) |

The graph is small today. The design target is **at least 10–100× this size** (tens of thousands of files, hundreds of MB) without a redesign, and individual pages of several hundred KB must stay responsive.

### Config of the reference graph (`logseq/config.edn`)
- `:file/name-format :triple-lowbar`: namespaces are encoded as `a___b.md`. There are currently no namespaced pages. Two page filenames contain `%`-encoded characters, and one contains `&`.
- `:journal/page-title-format "yyyy/MM/dd"`: a journal's *title* is e.g. `2026/12/24`. **This collides with namespace syntax**, since `[[2026/12/24]]` looks like a namespaced page. Resolve it by checking journal titles first. No date links exist in the graph today.
- Journal filename format: default `yyyy_MM_dd.md` (all 129 files match).
- `:preferred-workflow :now` (NOW/LATER), but TODO/DONE are used too.
- `:start-of-week 6`.

## Directory layout
```
<graph root>/
  journals/        2026_12_24.md   (one file per day)
  pages/           Some Page.md, Namespace___Child.md
  assets/          images and attachments
  logseq/          config.edn, custom.css, bak/ (LogSeq internals: ignore)
```
- Page title = filename (decoded), unless there's a `title::` property.
- Ignore `logseq/bak/`, `logseq/.recycle/`, and hidden dirs (`.jj`, `.git`).

## File structure
Each file is an **outline**: every block is a `- ` bullet, nested with tabs. Continuation lines of a block are indented to the block's content column.

```markdown
alias:: Other Name
tags:: project, idea

- First block with a [[Page Link]] and a #tag
  key:: value
	- Child block #[[Multi Word Tag]]
- DONE something
```
- **Page properties:** `key:: value` lines before the first bullet.
- **Block properties:** `key:: value` lines right under the block's first line.
- Files not in outline form (2 in the reference graph) must still render sensibly.

## References (supported)
| Syntax | Meaning |
|---|---|
| `[[Page Name]]` | Link to page "Page Name" |
| `#tag` | Link to page "tag" |
| `#[[Multi Word]]` | Link to page "Multi Word" |
| `tags::` / `alias::` values | Page references |
| `[[...]]` inside other property values | References |

Rules:
- Matching is **case-insensitive**. Display uses the stored title.
- `#tag` ends at whitespace. **Trailing `.` `,` `;` `:` `!` `?` `)` `'` are not part of the tag** (the reference graph has ~106 tags followed by `.` or `,`). Check this against LogSeq's exact behavior with fixture tests.
- Not a reference inside inline code, code blocks, or URLs (5 URLs with `#` fragments exist).
- Journal pages are referenced by their title format (`[[2026/12/24]]`).

## Not supported (rendered as raw text, preserved)
- Block references `((uuid))`, embeds, queries, macros (`{{video}}` etc.), `id::` properties (shown as raw text like other properties, never generated).

## Writing rules
- Edits are **text splices** of the edited block (or the full text from the editor). We never re-serialize a whole file from an AST.
- New blocks use the file's indentation style (tabs for this graph), and new files use tabs.
- Preserve line endings and the trailing newline.
- Writes are atomic (temp file + rename).
