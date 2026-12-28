// Autocomplete for page references while editing (R7): `[[` and `#`.

export type Completion = {
  label: string
  apply: string
  /** Shown after the label: why it's suggested, if not for its name. */
  detail?: 'related' | 'new page' | 'no page yet'
}
export type CompletionResult = { from: number; options: Completion[] }

/** The reference being typed at the cursor. */
export type RefQuery = {
  /** Offset in the line of the name, which goes up to the cursor. */
  from: number
  text: string
  /** The text that puts a link to `title` there. */
  apply: (title: string) => string
}

const TAG_STOP = /[\s,;!?"'()[\]{}*~`<>]/

/** The reference being typed between `before` and `after` the cursor, within one line. */
export function refQuery(before: string, after: string): RefQuery | null {
  const link = before.lastIndexOf('[[')
  if (link >= 0 && !before.slice(link).includes(']]')) {
    const from = link + 2
    const closing = after.startsWith(']]') ? '' : ']]'
    return { from, text: before.slice(from).trim(), apply: (title) => title + closing }
  }
  const m = /(?:^|[\s(|])#([^\s,;!?"'()[\]{}*~`<>#]*)$/.exec(before)
  if (!m) return null
  const apply = (title: string) => (TAG_STOP.test(title) ? `[[${title}]]` : title)
  return { from: before.length - m[1].length, text: m[1], apply }
}

/**
 * Page `titles`, and `unwritten` names (linked to, but without a page yet),
 * that contain what's typed: first those that start with it, pages before others.
 */
export function nameMatches(query: RefQuery, titles: string[], unwritten: string[] = [], limit = 30): Completion[] {
  const q = query.text.toLowerCase()
  const option = (label: string): Completion => ({ label, apply: query.apply(label) })
  return [...titles.map(option), ...unwritten.map((name): Completion => ({ ...option(name), detail: 'no page yet' }))]
    .filter((c) => c.label.toLowerCase().includes(q))
    .sort((a, b) => Number(!a.label.toLowerCase().startsWith(q)) - Number(!b.label.toLowerCase().startsWith(q)))
    .slice(0, limit)
}

/**
 * Adds pages with a `related` meaning (D-041) below the matches by name. The
 * first option is the one Enter picks, so if there are no matches by name,
 * that's what was typed, and never a related page.
 */
export function withRelated(query: RefQuery, byName: Completion[], related: string[]): Completion[] {
  const shown = new Set(byName.map((c) => c.label.toLowerCase()))
  const more = related
    .filter((title) => !shown.has(title.toLowerCase()))
    .map((label): Completion => ({ label, apply: query.apply(label), detail: 'related' }))
  if (more.length === 0) return byName
  const typed: Completion = { label: query.text, apply: query.apply(query.text), detail: 'new page' }
  return [...(byName.length > 0 ? byName : [typed]), ...more]
}
