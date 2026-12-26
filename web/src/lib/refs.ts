// Page-reference syntax: `[[Page]]`, `#[[Page]]`, `#tag`, and `tags::`/`alias::`
// property values. This mirrors crates/graph/src/parse.rs exactly; both are
// tested against tests/fixtures/parse/. Only ASCII characters are inspected,
// so UTF-16 indices are fine.
import type { Property } from './bindings/Property'

const TAG_STOP = new Set(',;!?"\'()[]{}*~`<>')
const ASCII_PUNCT = new Set('!"#$%&\'()*+,-./:;<=>?@[\\]^_`{|}~')
const isWs = (c: string | undefined) =>
  c === ' ' || c === '\t' || c === '\n' || c === '\r' || c === '\f'

/** Whether a `#` at `i` may start a tag (start of text, or after space/tab/`(`/`|`). */
export function isTagStart(src: string, i: number): boolean {
  if (i === 0) return true
  const prev = src[i - 1]
  return prev === ' ' || prev === '\t' || prev === '(' || prev === '|' || prev === '\n'
}

/** Parses `[[...]]` (with nesting) at `start`. Empty or unclosed: null. */
export function bracket(src: string, start: number): { inner: string; end: number } | null {
  let depth = 0
  let j = start
  while (j + 1 < src.length) {
    if (src[j] === '[' && src[j + 1] === '[') {
      depth++
      j += 2
    } else if (src[j] === ']' && src[j + 1] === ']') {
      depth--
      j += 2
      if (depth === 0) {
        const inner = src.slice(start + 2, j - 2).trim()
        return inner ? { inner, end: j } : null
      }
    } else {
      j++
    }
  }
  return null
}

/** End (exclusive) of a `#tag` name starting at `start`, or null if it isn't one. */
export function tagEnd(src: string, start: number): number | null {
  let end = start
  while (end < src.length && !isWs(src[end]) && !TAG_STOP.has(src[end])) end++
  while (end > start && (src[end - 1] === '.' || src[end - 1] === ':')) end--
  return end > start && src[start] !== '#' ? end : null
}

function closingBackticks(src: string, from: number, run: number): number | null {
  let j = from
  while (j < src.length) {
    if (src[j] === '`') {
      let len = 0
      while (src[j + len] === '`') len++
      if (len === run) return j + len
      j += len
    } else {
      j++
    }
  }
  return null
}

function scanLine(line: string, out: string[]) {
  let i = 0
  while (i < line.length) {
    const c = line[i]
    if (c === '`') {
      let run = 0
      while (line[i + run] === '`') run++
      i = closingBackticks(line, i + run, run) ?? i + run
    } else if (c === '\\') {
      i += ASCII_PUNCT.has(line[i + 1]) ? 2 : 1
    } else if (c === '[' && line.startsWith('[[', i)) {
      const b = bracket(line, i)
      if (b) {
        out.push(b.inner)
        i = b.end
      } else {
        i += 2
      }
    } else if (c === '#' && isTagStart(line, i)) {
      if (line.startsWith('[[', i + 1)) {
        const b = bracket(line, i + 1)
        if (b) {
          out.push(b.inner)
          i = b.end
        } else {
          i += 3
        }
        continue
      }
      const end = tagEnd(line, i + 1)
      if (end === null) {
        i++
      } else {
        out.push(line.slice(i + 1, end))
        i = end
      }
    } else {
      i++
    }
  }
}

/** Splits text into lines like Rust's `str::lines`. */
export function lines(text: string): string[] {
  const out = text.split('\n')
  if (out[out.length - 1] === '') out.pop()
  return out.map((l) => (l.endsWith('\r') ? l.slice(0, -1) : l))
}

export type Fence = '```' | '~~~' | null

export function updateFence(fence: Fence, line: string): Fence {
  const trimmed = line.trimStart()
  if (fence) return trimmed.startsWith(fence) ? null : fence
  if (trimmed.startsWith('```')) return '```'
  if (trimmed.startsWith('~~~')) return '~~~'
  return null
}

/** Page references in Markdown text, skipping code and escapes. */
export function scanRefs(text: string): string[] {
  const out: string[] = []
  let fence: Fence = null
  for (const line of lines(text)) {
    const wasInFence = fence !== null
    fence = updateFence(fence, line)
    if (!wasInFence && fence === null) scanLine(line, out)
  }
  return out
}

/** The parts of a `tags::` or `alias::` value: separated by commas, except for those inside `[[...]]`. */
function splitNames(value: string): string[] {
  const out: string[] = []
  let start = 0
  let i = 0
  while (i < value.length) {
    const b = value.startsWith('[[', i) ? bracket(value, i) : null
    if (b) {
      i = b.end
      continue
    }
    if (value[i] === ',') {
      out.push(value.slice(start, i))
      start = i + 1
    }
    i++
  }
  out.push(value.slice(start))
  return out
}

/** The page names a property value refers to. */
export function propertyRefs([key, value]: Property): string[] {
  const k = key.toLowerCase()
  if (k !== 'tags' && k !== 'alias') return scanRefs(value)
  return splitNames(value)
    .map((v) => {
      let s = v.trim()
      if (s.startsWith('#')) s = s.slice(1)
      if (s.startsWith('[[') && s.endsWith(']]')) s = s.slice(2, -2)
      return s.trim()
    })
    .filter((s) => s !== '')
}

export function dedup(refs: string[]): string[] {
  const seen = new Set<string>()
  return refs.filter((r) => {
    const k = r.toLowerCase()
    if (seen.has(k)) return false
    seen.add(k)
    return true
  })
}
