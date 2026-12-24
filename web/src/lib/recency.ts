// Ordering pages by recency: the later of the day the file was last edited
// and the latest journal that mentions the page.
import type { PageSummary } from './api'
import { localToday } from './calendar'

/** The page's most recent day (`YYYY-MM-DD`), or '' if nothing is known. */
export function lastActive(p: PageSummary): string {
  const edited = p.edited === null ? '' : localToday(new Date(p.edited * 1000))
  const mentioned = p.mentioned ?? ''
  return edited > mentioned ? edited : mentioned
}

/** Most recent first; same day: latest edit first, then by name. */
export function byRecency(a: PageSummary, b: PageSummary): number {
  return (
    lastActive(b).localeCompare(lastActive(a)) ||
    (b.edited ?? 0) - (a.edited ?? 0) ||
    a.title.toLowerCase().localeCompare(b.title.toLowerCase())
  )
}
