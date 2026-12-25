// Search results: which parts of a line match, cut to a readable length.

export type Part = { text: string; hit: boolean }

/** Characters kept before the first match, and in all. */
const BEFORE = 60
const LENGTH = 200

/**
 * `line` split into matching and other parts, without its bullet. The server
 * finds `query` as plain text, ignoring case; so does this.
 */
export function snippet(line: string, query: string): Part[] {
  let text = line.trim().replace(/^- /, '')
  const pattern = new RegExp(`(${query.trim().replace(/[\\^$.*+?()[\]{}|/]/g, '\\$&')})`, 'giu')
  const first = text.search(pattern)
  if (first > BEFORE) text = `…${text.slice(first - BEFORE)}`
  if (text.length > LENGTH) text = `${text.slice(0, LENGTH)}…`
  // With a group in the pattern, `split` also returns the matches, at odd positions.
  return text
    .split(pattern)
    .map((part, i) => ({ text: part, hit: i % 2 === 1 }))
    .filter((p) => p.text !== '')
}
