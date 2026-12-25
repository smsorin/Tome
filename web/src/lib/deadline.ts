// Deadlines typed in words ("next week", "in 20 days") become dates when the
// page is saved (D-050), counted from when they were typed: kept as words,
// they'd mean another day tomorrow. Dates written in numbers are left to the
// server (parse_deadline in crates/graph/src/task.rs) and stay as written.
import { GB } from 'chrono-node/en'
import { hasConflict } from './edit'
import { parsePage } from './outline'

/** What chrono doesn't know or gets wrong, in words it does know. Weeks end on Sunday. */
const REWORDED: [RegExp, string][] = [
  [/^(by|on|before) /, ''],
  [/^day after tomorrow$/, 'the day after tomorrow'],
  [/^(this week|end of (the |this )?week)$/, 'sunday'],
  [/^end of next week$/, 'sunday next week'],
]

const pad = (n: number) => String(n).padStart(2, '0')

/** The date (`2027-01-14`) that `text` means at `now`; null if it isn't one in words. */
export function dateInWords(text: string, now: Date): string | null {
  // Numeric dates aren't for chrono: it reads 12/28/2026 as month first (D-047).
  if (/\d\s*[-/.]\s*\d/.test(text)) return null
  let words = text.trim().toLowerCase().replace(/\s+/g, ' ')
  for (const [from, to] of REWORDED) words = words.replace(from, to)
  // Noon, so that a change to or from summer time can't move the day.
  const noon = new Date(now.getFullYear(), now.getMonth(), now.getDate(), 12)
  const found = GB.parse(words, noon, { forwardDate: !words.startsWith('last ') })
  // All of the text must be the date: not "call Bob on Friday", a range, or a time of day.
  if (found.length !== 1 || found[0].text !== words || found[0].end || found[0].start.isCertain('hour')) return null
  const date = found[0].start.date()
  // A month from 31 January is the end of February, not 3 March.
  if (/\bmonths?\b/.test(words) && !found[0].start.isCertain('day') && noon.getDate() > 28 && date.getDate() <= 3) {
    date.setDate(0)
  }
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`
}

/** The deadline of a task or spark page, as written; null without one, or on any other page. */
function deadlineOf(content: string): string | null {
  const props = parsePage(content).page_properties
  const get = (key: string) => props.find(([k]) => k.toLowerCase() === key)?.[1]
  return /^(task|spark)$/i.test(get('type') ?? '') ? get('deadline') || null : null
}

/** Follows the deadline being typed, to turn it into a date. */
export class TypedDeadline {
  #value: string | null = null
  #at = new Date()

  /** `text` (the page, or its properties) was edited. */
  typed(text: string) {
    const value = deadlineOf(text)
    if (value === this.#value) return
    this.#value = value
    this.#at = new Date()
  }

  /**
   * `content` with its deadline as a date, if it was typed in words since
   * `before`. One that was there already isn't touched: it's unknown when it
   * was written, and so what it means.
   */
  resolve(content: string, before: string): string {
    const value = deadlineOf(content)
    if (value === null || value === deadlineOf(before) || hasConflict(content)) return content
    const date = dateInWords(value, this.#at)
    // Page properties come first in the file, possibly in its first bullet.
    return date ? content.replace(/^([ \t]*(?:- )?deadline:: *).*$/im, `$1${date}`) : content
  }
}
