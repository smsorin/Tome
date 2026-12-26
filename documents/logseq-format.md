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
  .tracker         Tracker's settings (TOML, optional; D-040)
  done/            done task pages (Tracker-specific; not indexed, see requirements T1–T8)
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
- Text before the first bullet (other than page properties) is a **preamble** block. It isn't part of the outline and is rendered without a bullet. A non-outline file is a single preamble block.
- A first block made only of properties, with no children, holds page properties (LogSeq's alternative page-properties form).

## References (supported)
| Syntax | Meaning |
|---|---|
| `[[Page Name]]` | Link to page "Page Name" |
| `#tag` | Link to page "tag" |
| `#[[Multi Word]]` | Link to page "Multi Word" |
| `tags::` / `alias::` values | Page references, separated by commas (not those inside `[[...]]`) |
| `[[...]]` inside other property values | References |

Rules:
- Matching is **case-insensitive**. Display uses the stored title.
- `#tag` starts only at the start of a line or after a space, tab, `(` or `|`. So `foo#bar`, `url/#frag` and `**#bold**` are not tags. The name runs until whitespace or one of `, ; ! ? " ' ( ) [ ] { } * ~ ` < >`. Trailing `.` and `:` are dropped, so `#reading.` → `reading`, `#v1.2` → `v1.2`, `#a/b` → `a/b`. `#` followed by `#` or a space is never a tag (headings).
- Not a reference inside inline code, fenced code (``` or ~~~), or after a backslash escape (`\#nope`).
- `[[...]]` may nest (`[[outer [[inner]] ]]` refers to `outer [[inner]]`). Empty `[[]]` and unclosed `[[x` are not references.
- References are deduplicated per block, case-insensitively.
- **The exact behaviour is specified by `tests/fixtures/parse/`** (Markdown + expected JSON). The Rust parser (`crates/graph/src/parse.rs`), the TypeScript parser (`web/src/lib/outline.ts`, `refs.ts`) and the markdown-it renderer (`web/src/lib/markdown.ts`) are all tested against it.
- Journal pages are referenced by their title format (`[[2026/12/24]]`).

## Not supported (rendered as raw text, preserved)
- Block references `((uuid))`, embeds, queries, macros (`{{video}}` etc.), `id::` properties (shown as raw text like other properties, never generated).

## Writing rules
- Edits are **text splices** of the edited block (or the full text from the editor). We never re-serialize a whole file from an AST.
- New blocks use the file's indentation style (tabs for this graph), and new files use tabs.
- Preserve line endings and the trailing newline.
- Writes are atomic (temp file + rename).
