// Keeps copies of the recent journals on this device, so they're readable
// offline even if they weren't opened here (O4).
import { api, type PageSummary } from './api'
import { shiftDay } from './calendar'
import { connection } from './connection.svelte'

/** Journal days fetched, counting back from today. */
export const RECENT_DAYS = 14

/** Fetches the journals of the last `RECENT_DAYS` days, newest first, one at a time. */
export async function prefetchJournals(pages: PageSummary[], today: string): Promise<void> {
  const from = shiftDay(today, 1 - RECENT_DAYS)
  const recent = pages
    .filter((p) => p.journal_date !== null && p.journal_date >= from && p.journal_date <= today)
    .sort((a, b) => b.journal_date!.localeCompare(a.journal_date!))
  for (const p of recent) {
    if (!connection.online) return
    await api.page(p.title).catch(() => {})
  }
}
