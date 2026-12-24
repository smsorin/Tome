import { describe, expect, it } from 'vitest'
import type { PageSummary } from './api'
import { byRecency, lastActive } from './recency'

// Noon UTC, so the local date is the same in any time zone within ±11h.
const at = (date: string) => Date.parse(`${date}T12:00:00Z`) / 1000

const page = (title: string, edited: string | null, mentioned: string | null = null): PageSummary => ({
  id: title.toLowerCase(),
  title,
  kind: 'page',
  path: `pages/${title}.md`,
  journal_date: null,
  color: null,
  edited: edited === null ? null : at(edited),
  mentioned,
})

describe('recency', () => {
  it('is the later of the last edit and the latest journal mention', () => {
    expect(lastActive(page('A', '2026-12-01', '2026-12-20'))).toBe('2026-12-20')
    expect(lastActive(page('A', '2026-12-21', '2026-12-20'))).toBe('2026-12-21')
    expect(lastActive(page('A', null, '2026-12-20'))).toBe('2026-12-20')
    expect(lastActive(page('A', '2026-12-02'))).toBe('2026-12-02')
    expect(lastActive(page('A', null))).toBe('')
  })

  it('sorts most recent first, then by edit time, then by name', () => {
    const later = { ...page('Same day, later edit', '2026-12-05'), edited: at('2026-12-05') + 60 }
    const pages = [
      page('nothing known', null),
      page('Old', '2026-11-01'),
      page('Mentioned', '2026-11-01', '2026-12-20'),
      page('beta', '2026-12-05'),
      page('Alpha', '2026-12-05'),
      later,
      page('Also nothing', null),
    ]
    expect(pages.sort(byRecency).map((p) => p.title)).toEqual([
      'Mentioned',
      'Same day, later edit',
      'Alpha',
      'beta',
      'Old',
      'Also nothing',
      'nothing known',
    ])
  })
})
