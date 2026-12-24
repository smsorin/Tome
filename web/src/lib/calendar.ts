// Month arithmetic for the sidebar calendar. Months are `YYYY-MM` strings,
// days ISO dates (`YYYY-MM-DD`). Weeks start on Monday. English names, so
// the calendar doesn't depend on the browser's locale.

const MONTHS = [
  'January', 'February', 'March', 'April', 'May', 'June',
  'July', 'August', 'September', 'October', 'November', 'December',
]
export const WEEKDAYS = ['Mo', 'Tu', 'We', 'Th', 'Fr', 'Sa', 'Su']

const pad = (n: number) => String(n).padStart(2, '0')
const parts = (month: string) => month.split('-').map(Number) as [number, number]

/** The month of an ISO date. */
export const monthOf = (date: string) => date.slice(0, 7)

/** The month `delta` months after `month`. */
export function shiftMonth(month: string, delta: number): string {
  const [y, m] = parts(month)
  const index = y * 12 + (m - 1) + delta
  return `${Math.floor(index / 12)}-${pad((index % 12) + 1)}`
}

export function monthLabel(month: string): string {
  const [y, m] = parts(month)
  return `${MONTHS[m - 1]} ${y}`
}

/** The month's days as ISO dates, after `null`s for the weekdays before the 1st. */
export function monthDays(month: string): (string | null)[] {
  const [y, m] = parts(month)
  const first = new Date(Date.UTC(y, m - 1, 1)).getUTCDay() // 0 = Sunday
  const count = new Date(Date.UTC(y, m, 0)).getUTCDate()
  const blanks: null[] = Array((first + 6) % 7).fill(null)
  return [...blanks, ...Array.from({ length: count }, (_, i) => `${month}-${pad(i + 1)}`)]
}

/** Today in the browser's time zone (used until the server's date arrives). */
export function localToday(now = new Date()): string {
  return `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}`
}

/** The ISO date `delta` days after `date`. */
export function shiftDay(date: string, delta: number): string {
  const [y, m, d] = date.split('-').map(Number)
  return new Date(Date.UTC(y, m - 1, d + delta)).toISOString().slice(0, 10)
}

/**
 * Today in `timeZone` (the server's, D-009), so a device in another time
 * zone or offline agrees with the server. The browser's own date if the
 * zone is unknown or not one the browser knows.
 */
export function todayIn(timeZone: string | null, now = new Date()): string {
  if (timeZone) {
    try {
      const parts = new Intl.DateTimeFormat('en-US', { timeZone, year: 'numeric', month: '2-digit', day: '2-digit' }).formatToParts(now)
      const part = (type: string) => parts.find((p) => p.type === type)!.value
      return `${part('year')}-${part('month')}-${part('day')}`
    } catch {
      // An unknown zone: fall back to the browser's.
    }
  }
  return localToday(now)
}
