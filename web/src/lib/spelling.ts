// Misspelt words in a block that was just left (D-061): the server finds them,
// the obvious ones are corrected here, and all are marked until the page is left.
import type { Misspelling } from './bindings/Misspelling'

/** A word that's marked: misspelt, or corrected. */
export type Mark = {
  /** Where it is in the block's text. */
  start: number
  end: number
  suggestions: string[]
  /** What it was before it was corrected; null if it wasn't. */
  was: string | null
}

export type Marked = { text: string; marks: Mark[] }

/** Puts `to` where the marks in `which` are, and moves the ones after them along. */
function replaceMarks({ text, marks }: Marked, which: (m: Mark) => boolean, to: (m: Mark) => string, was: (m: Mark) => string | null): Marked {
  let out = ''
  let at = 0
  const moved = marks.map((m) => {
    out += text.slice(at, m.start)
    const start = out.length
    out += which(m) ? to(m) : text.slice(m.start, m.end)
    at = m.end
    return { ...m, start, end: out.length, was: which(m) ? was(m) : m.was }
  })
  return { text: out + text.slice(at), marks: moved }
}

/** Corrects the obvious mistakes in `text`. */
export function correct(text: string, found: Misspelling[]): Marked {
  const marks = found.map(({ start, end, suggestions }) => ({ start, end, suggestions, was: null }))
  const obvious = new Set(found.filter((m) => m.obvious).map((m) => m.start))
  return replaceMarks(
    { text, marks },
    (m) => obvious.has(m.start),
    (m) => m.suggestions[0],
    (m) => text.slice(m.start, m.end),
  )
}

/** Replaces a marked word by `to`, wherever it's marked for the same reason, and removes those marks. */
export function replaceWord(marked: Marked, mark: Mark, to: string): Marked {
  const word = wordOf(marked.text, mark)
  const same = (m: Mark) => m.was === mark.was && wordOf(marked.text, m) === word
  const at = marked.marks.map(same)
  const { text, marks } = replaceMarks(marked, same, () => to, () => null)
  return { text, marks: marks.filter((_, i) => !at[i]) }
}

export const wordOf = (text: string, m: Mark) => text.slice(m.start, m.end)

// Characters that never occur in text (Unicode "noncharacters"), put around
// marked words before rendering. So the marks are in the right places
// whatever the Markdown around them becomes.
const MISSPELT = '\uFDD0'
const CORRECTED = '\uFDD1'
const END = '\uFDD2'

export function withMarks({ text, marks }: Marked): string {
  let out = ''
  let at = 0
  for (const m of marks) {
    out += text.slice(at, m.start) + (m.was === null ? MISSPELT : CORRECTED) + wordOf(text, m) + END
    at = m.end
  }
  return out + text.slice(at)
}

/** Text from `withMarks` as it was before. */
export const withoutMarks = (text: string) => text.replace(/[\uFDD0-\uFDD2]/g, '')

/** The rendered `html` of text from `withMarks`. */
export function showMarks(html: string): string {
  const span = (kind: string) => `<span class="spelling ${kind}" role="button" tabindex="0">`
  return html.replaceAll(MISSPELT, span('misspelt')).replaceAll(CORRECTED, span('corrected')).replaceAll(END, '</span>')
}
