import { afterEach, describe, expect, it, vi } from 'vitest'
import type { PageSummary } from './api'
import { connection } from './connection.svelte'
import { recall } from './offline'
import { prefetchJournals } from './prefetch'
import { mockFetch } from '../test/fetch'

afterEach(() => vi.unstubAllGlobals())

const journal = (date: string | null, title = date ?? 'Odd'): PageSummary => ({
  id: title,
  title,
  kind: date ? 'journal' : 'page',
  path: `journals/${title}.md`,
  journal_date: date,
  color: null,
  edited: null,
  mentioned: null,
})

describe('prefetchJournals', () => {
  it("fetches the last 14 days' journals, newest first, and keeps copies", async () => {
    const fetch = mockFetch({ '/api/pages/2026-12-24': { title: '2026-12-24' } })
    const pages = ['2026-12-10', '2026-12-11', '2026-12-24', '2026-12-20', '2026-12-25'].map((d) => journal(d))
    await prefetchJournals([...pages, journal(null)], '2026-12-24')
    expect(fetch.mock.calls.map(([url]) => url)).toEqual(['/api/pages/2026-12-24', '/api/pages/2026-12-20', '/api/pages/2026-12-11'])
    expect(await recall('/api/pages/2026-12-24')).toEqual({ title: '2026-12-24' })
  })

  it('stops when the server goes away', async () => {
    const fetch = vi.fn(async () => {
      throw new TypeError('Failed to fetch')
    })
    vi.stubGlobal('fetch', fetch)
    await prefetchJournals([journal('2026-12-24'), journal('2026-12-23')], '2026-12-24')
    expect(fetch).toHaveBeenCalledTimes(1)
    expect(connection.online).toBe(false)
  })
})
