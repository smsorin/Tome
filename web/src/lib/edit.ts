// Block editing as text splices on the raw file (E1, E3, E6). A page is cut
// into segments: the page-properties header, an optional preamble, then one
// segment per outline block, in file order (the same blocks as parsePage).
// Every operation rewrites only the lines of the blocks it touches; all other
// bytes, line endings and the trailing newline stay as they were.
import { clickMarker } from './cycle'
import { parsePage, parseProperty, splitMarker } from './outline'

export type SegmentKind = 'props' | 'preamble' | 'block'

export type Segment = {
  kind: SegmentKind
  /** Index into parsePage(content).blocks; -1 for the properties header. */
  block: number
  /** First line (0-based). */
  start: number
  /** End of the segment's text (exclusive): trailing blank lines are not part of it. */
  end: number
  /** Start of the next segment (or the line count). */
  next: number
  /** Bullet indentation (blocks only). */
  indent: string
  depth: number
  /** Segment index of the parent block. */
  parent: number | null
}

/** Result of an edit: new content plus the segment to edit next and where the cursor goes. */
export type Edit = { content: string; focus: number; cursor: number }

type Doc = { lines: string[]; eol: string; trailing: boolean }

function toDoc(content: string): Doc {
  const eol = content.includes('\r\n') ? '\r\n' : '\n'
  if (content === '') return { lines: [], eol, trailing: true }
  const lines = content.split(eol)
  const trailing = lines[lines.length - 1] === ''
  if (trailing) lines.pop()
  return { lines, eol, trailing }
}

function fromDoc({ lines, eol, trailing }: Doc): string {
  return lines.length === 0 ? '' : lines.join(eol) + (trailing ? eol : '')
}

const leadingWs = (line: string) => /^[ \t]*/.exec(line)![0]
const isBlank = (line: string) => line.trim() === ''

export function segments(content: string): Segment[] {
  const { lines } = toDoc(content)
  const parsed = parsePage(content)
  const starts = parsed.blocks.map((b) => b.line - 1)
  const out: Segment[] = []
  const offset = parsed.page_properties.length > 0 ? 1 : 0
  if (offset) {
    out.push({ kind: 'props', block: -1, start: 0, end: 0, next: starts[0] ?? lines.length, indent: '', depth: 0, parent: null })
  }
  parsed.blocks.forEach((b, i) => {
    out.push({
      kind: b.preamble ? 'preamble' : 'block',
      block: i,
      start: starts[i],
      end: 0,
      next: starts[i + 1] ?? lines.length,
      indent: b.preamble ? '' : leadingWs(lines[starts[i]]),
      depth: b.depth,
      parent: b.parent === null ? null : b.parent + offset,
    })
  })
  for (const s of out) {
    s.end = s.next
    while (s.end > s.start && isBlank(lines[s.end - 1])) s.end--
  }
  return out
}

function stripWs(line: string, max: number): string {
  let i = 0
  while (i < max && (line[i] === ' ' || line[i] === '\t')) i++
  return line.slice(i)
}

/** A line of a block as the editor shows it: without bullet and indentation. */
function dedent(line: string, k: number, indent: string): string {
  if (k > 0) return stripWs(line, indent.length + 2)
  const rest = line.slice(indent.length)
  return rest.startsWith('- ') ? rest.slice(2) : ''
}

/** The text the editor shows for segment `i`. */
export function segmentText(content: string, i: number): string {
  return segmentTexts(content)[i]
}

/** The texts of all segments, as `segmentText` gives them. */
export function segmentTexts(content: string): string[] {
  const { lines } = toDoc(content)
  return segments(content).map((s) => {
    const own = lines.slice(s.start, s.end)
    return (s.kind === 'block' ? own.map((l, k) => dedent(l, k, s.indent)) : own).join('\n')
  })
}

function serialize(text: string, indent: string): string[] {
  return text.split('\n').map((l, k) => {
    if (k === 0) return l === '' ? `${indent}-` : `${indent}- ${l}`
    return l === '' ? '' : `${indent}  ${l}`
  })
}

/** Replaces segment `i`'s text. Lines whose text didn't change keep their exact bytes. */
export function setSegmentText(content: string, i: number, text: string): string {
  const doc = toDoc(content)
  const s = segments(content)[i]
  const old = doc.lines.slice(s.start, s.end)
  let next: string[]
  if (s.kind === 'block') {
    const oldText = old.map((l, k) => dedent(l, k, s.indent))
    next = serialize(text, s.indent).map((line, k) => (oldText[k] === text.split('\n')[k] ? old[k] : line))
  } else {
    next = text === '' ? [] : text.split('\n')
  }
  doc.lines.splice(s.start, s.end - s.start, ...next)
  return fromDoc(doc)
}

/** Switches segment `i`'s task marker to the next one (lib/cycle.ts); null if it has none that switches. */
export const switchMarker = (content: string, i: number) => setMarker(content, i, clickMarker)

/** Changes segment `i`'s task marker to `to`, or what `to` makes of its line; null if there's none. */
export function setMarker(content: string, i: number, to: string | ((line: string) => string | null)): string | null {
  const text = segmentText(content, i).split('\n')
  // Properties may come before the text, which is where the marker shows.
  const at = text.findIndex((l) => !parseProperty(l))
  if (at < 0) return null
  const { marker } = splitMarker(text[at])
  const next = typeof to === 'string' ? to : to(text[at])
  if (!marker || !next) return null
  text[at] = next + text[at].slice(marker.length)
  return setSegmentText(content, i, text.join('\n'))
}

/** Segment index just past `i`'s subtree. */
function subtreeEnd(segs: Segment[], i: number): number {
  let k = i + 1
  while (k < segs.length && segs[k].kind === 'block' && segs[k].depth > segs[i].depth) k++
  return k
}

/** One level of indentation in this file: tabs unless bullets are indented with spaces only. */
export function indentUnit(content: string): string {
  const bullets = toDoc(content).lines.filter((l) => /^[ \t]+-( |$)/.test(l))
  if (bullets.length === 0 || bullets.some((l) => l.startsWith('\t'))) return '\t'
  return ' '.repeat(Math.min(...bullets.map((l) => leadingWs(l).length)))
}

/** Enter: splits block `i` (being edited, with `text`) at `at`; the rest becomes a new block. */
export function splitBlock(content: string, i: number, text: string, at: number): Edit {
  const c = setSegmentText(content, i, text.slice(0, at))
  const segs = segments(c)
  const s = segs[i]
  // A block with children gets the new block as its first child.
  const indent = segs[i + 1]?.parent === i ? segs[i + 1].indent : s.indent
  const doc = toDoc(c)
  doc.lines.splice(s.end, 0, ...serialize(text.slice(at).replace(/^\n/, ''), indent))
  return { content: fromDoc(doc), focus: i + 1, cursor: 0 }
}

/** Tab: makes block `i` (with its children) a child of its previous sibling. */
export function indentBlock(content: string, i: number, text: string, cursor: number): Edit | null {
  const c = setSegmentText(content, i, text)
  const segs = segments(c)
  const s = segs[i]
  let prev = i - 1
  while (prev >= 0 && segs[prev].kind === 'block' && segs[prev].depth > s.depth) prev--
  if (prev < 0 || segs[prev].kind !== 'block' || segs[prev].parent !== s.parent) return null
  const child = segs[prev + 1]
  const unit =
    child !== s && child.parent === prev && child.indent.startsWith(s.indent) && child.indent !== s.indent
      ? child.indent.slice(s.indent.length)
      : indentUnit(c)
  const end = subtreeEnd(segs, i)
  const doc = toDoc(c)
  const stop = end < segs.length ? segs[end].start : doc.lines.length
  for (let l = s.start; l < stop; l++) if (!isBlank(doc.lines[l])) doc.lines[l] = unit + doc.lines[l]
  return { content: fromDoc(doc), focus: i, cursor }
}

/** Shift-Tab: moves block `i` out one level; its following siblings become its children. */
export function outdentBlock(content: string, i: number, text: string, cursor: number): Edit | null {
  const c = setSegmentText(content, i, text)
  const segs = segments(c)
  const s = segs[i]
  if (s.parent === null) return null
  const remove = s.indent.length - segs[s.parent].indent.length
  const end = subtreeEnd(segs, i)
  const doc = toDoc(c)
  const stop = end < segs.length ? segs[end].start : doc.lines.length
  for (let l = s.start; l < stop; l++) doc.lines[l] = stripWs(doc.lines[l], remove)
  return { content: fromDoc(doc), focus: i, cursor }
}

/**
 * Moves block `i`, with those under it, to just before segment `before` (the
 * number of segments: to the end), at `depth`. Null if that can't be done
 * without changing other blocks.
 */
export function moveBlock(content: string, i: number, before: number, depth: number): { content: string; index: number } | null {
  const segs = segments(content)
  const end = subtreeEnd(segs, i)
  if (before > i && before < end) before = end
  const count = end - i
  const doc = toDoc(content)
  const lineOf = (k: number) => (k < segs.length ? segs[k].start : doc.lines.length)

  // Indented like the first other block under the same parent.
  const others = segs.flatMap((s, k) => (k < i || k >= end ? [{ ...s, index: k }] : []))
  let parent = null
  for (const s of others) if (s.index < before && s.kind === 'block' && s.depth === depth - 1) parent = s
  if (depth > 0 && !parent) return null
  const sibling = others.find((s) => s.kind === 'block' && s.depth === depth && s.parent === (parent?.index ?? null))
  const indent = sibling?.indent ?? (parent ? parent.indent + indentUnit(content) : '')

  const old = segs[i].indent
  const own = doc.lines
    .slice(lineOf(i), lineOf(end))
    .map((l) => (isBlank(l) ? l : l.startsWith(old) ? indent + l.slice(old.length) : indent + stripWs(l, old.length)))
  const rest = [...doc.lines.slice(0, lineOf(i)), ...doc.lines.slice(lineOf(end))]
  rest.splice(before > i ? lineOf(before) - own.length : lineOf(before), 0, ...own)
  const moved = fromDoc({ ...doc, lines: rest })

  // Whatever can go wrong (an open code fence, properties that would become
  // the page's, odd indentation) shows in the outline.
  const index = before > i ? before - count : before
  const shape = (s: Segment, deeper = 0) => `${s.kind} ${s.depth + deeper}`
  const expected = others.map((s) => shape(s))
  expected.splice(index, 0, ...segs.slice(i, end).map((s) => shape(s, depth - segs[i].depth)))
  const got = segments(moved).map((s) => shape(s))
  return got.join() === expected.join() ? { content: moved, index } : null
}

/** Backspace at the start of block `i`: appends its text to the previous block. */
export function mergeUp(content: string, i: number, text: string): Edit | null {
  const segs = segments(content)
  if (i === 0 || segs[i - 1].kind !== 'block') return null
  const doc = toDoc(content)
  doc.lines.splice(segs[i].start, segs[i].next - segs[i].start)
  const c = fromDoc(doc)
  const prevText = segmentText(c, i - 1)
  return { content: setSegmentText(c, i - 1, prevText + text), focus: i - 1, cursor: prevText.length }
}

/** Delete at the end of block `i` (being edited, with `text`): appends the next block's text to it. */
export function mergeDown(content: string, i: number, text: string): Edit | null {
  const c = setSegmentText(content, i, text)
  return i + 1 < segments(c).length ? mergeUp(c, i + 1, segmentText(c, i + 1)) : null
}

/** Removes empty bullets, for when a page is left. One with text somewhere under it stays. */
export function tidy(content: string): string {
  if (hasConflict(content)) return content
  const { blocks } = parsePage(content)
  const keep = blocks.map((b) => b.preamble || b.text.trim() !== '' || b.properties.length > 0)
  // Children come after their parent.
  for (let i = blocks.length - 1; i >= 0; i--) {
    const parent = blocks[i].parent
    if (keep[i] && parent !== null) keep[parent] = true
  }
  if (keep.every(Boolean)) return content
  const doc = toDoc(content)
  // An empty block's text is one line; blank lines after it stay.
  const empty = new Set(blocks.filter((_, i) => !keep[i]).map((b) => b.line - 1))
  doc.lines = doc.lines.filter((_, l) => !empty.has(l))
  return fromDoc(doc)
}

/** An empty top-level block at the end of the page to type into (Today, J1). */
export function appendBlock(content: string): Edit {
  const segs = segments(content)
  const last = segs.length - 1
  if (last >= 0 && segs[last].kind === 'block' && segs[last].depth === 0 && segmentText(content, last) === '') {
    return { content, focus: last, cursor: 0 }
  }
  const doc = toDoc(content)
  doc.lines.push('-')
  const next = fromDoc(doc)
  return { content: next, focus: segments(next).length - 1, cursor: 0 }
}

/** Whether the file holds unresolved conflict markers (M6). */
export function hasConflict(content: string): boolean {
  return /^<{7}( |$)/m.test(content) && /^>{7}( |$)/m.test(content)
}
