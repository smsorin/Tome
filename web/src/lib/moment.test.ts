import { describe, expect, it } from 'vitest'
import { clock, relative } from './moment'

const now = new Date(2026, 11, 24, 10, 0, 0)
const at = (...t: [number, number, number, number, number]) => new Date(2026, ...t).getTime() / 1000

describe('moment', () => {
  it('leaves out the date of today', () => {
    expect(clock(at(11, 24, 9, 5, 3), now)).toBe('09:05:03')
    expect(clock(at(0, 2, 9, 5, 3), now)).toBe('2026-01-02 09:05:03')
  })

  it('says how far away it is', () => {
    const seconds = now.getTime() / 1000
    const cases: [number, string][] = [
      [-10, 'just now'],
      [10, 'in a moment'],
      [-60, '1 minute ago'],
      [300, 'in 5 minutes'],
      [-3 * 3600, '3 hours ago'],
      [-72 * 3600, '3 days ago'],
    ]
    for (const [away, text] of cases) expect(relative(seconds + away, now)).toBe(text)
  })
})
