// Autocomplete for page references while editing (R7): `[[` and `#`.

export type Completion = { label: string; apply: string }
export type CompletionResult = { from: number; options: Completion[] }

const TAG_STOP = /[\s,;!?"'()[\]{}*~`<>]/

/**
 * Completions for the text around the cursor (`before`/`after`, within one
 * line), from page `titles`. `from` is the offset in `before` that the chosen
 * option replaces up to the cursor.
 */
export function refCompletions(before: string, after: string, titles: string[], limit = 30): CompletionResult | null {
  let from: number
  let query: string
  let tag: boolean
  const link = before.lastIndexOf('[[')
  if (link >= 0 && !before.slice(link).includes(']]')) {
    from = link + 2
    query = before.slice(from)
    tag = false
  } else {
    const m = /(?:^|[\s(|])#([^\s,;!?"'()[\]{}*~`<>#]*)$/.exec(before)
    if (!m) return null
    from = before.length - m[1].length
    query = m[1]
    tag = true
  }
  const q = query.trim().toLowerCase()
  const closing = after.startsWith(']]') ? '' : ']]'
  const matches = titles
    .filter((t) => t.toLowerCase().includes(q))
    .sort((a, b) => Number(!a.toLowerCase().startsWith(q)) - Number(!b.toLowerCase().startsWith(q)))
    .slice(0, limit)
  const options = matches.map((label) => ({
    label,
    apply: !tag ? label + closing : TAG_STOP.test(label) ? `[[${label}]]` : label,
  }))
  return { from, options }
}
