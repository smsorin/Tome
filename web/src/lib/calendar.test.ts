import { describe, expect, it } from 'vitest'
import { localToday, monthDays, monthLabel, monthOf, shiftDay, shiftMonth, todayIn } from './calendar'

describe('calendar', () => {
  it('moves between months across years', () => {
    expect(monthOf('2026-12-24')).toBe('2026-12')
    expect(shiftMonth('2026-12', 1)).toBe('2027-01')
    expect(shiftMonth('2027-01', -1)).toBe('2026-12')
    expect(shiftMonth('2026-03', -15)).toBe('2024-12')
    expect(monthLabel('2026-12')).toBe('December 2026')
    expect(monthLabel('2027-01')).toBe('January 2027')
  })

  it('lays out a month from Monday', () => {
    // 1 December 2026 is a Tuesday.
    const dec = monthDays('2026-12')
    expect(dec.slice(0, 2)).toEqual([null, '2026-12-01'])
    expect(dec).toHaveLength(1 + 31)
    expect(dec.at(-1)).toBe('2026-12-31')
    // 1 February 2026 is a Sunday; 2024 is a leap year; 1 June 2026 a Monday.
    expect(monthDays('2026-02').indexOf('2026-02-01')).toBe(6)
    expect(monthDays('2024-02').at(-1)).toBe('2024-02-29')
    expect(monthDays('2026-06')[0]).toBe('2026-06-01')
  })

  it("formats the browser's local date", () => {
    expect(localToday(new Date(2026, 0, 5, 23, 30))).toBe('2026-01-05')
  })
})

describe('shiftDay', () => {
  it('moves across months and years', () => {
    expect(shiftDay('2026-12-24', -13)).toBe('2026-12-11')
    expect(shiftDay('2026-12-31', 1)).toBe('2027-01-01')
    expect(shiftDay('2026-03-01', -1)).toBe('2026-02-28')
  })
})

describe('todayIn', () => {
  it("gives the date in a time zone, or the browser's for unknown zones", () => {
    const now = new Date('2026-12-24T23:30:00Z')
    expect(todayIn('UTC', now)).toBe('2026-12-24')
    expect(todayIn('Europe/Zurich', now)).toBe('2026-12-25')
    expect(todayIn('America/Los_Angeles', now)).toBe('2026-12-24')
    expect(todayIn('Not/AZone', now)).toBe(localToday(now))
    expect(todayIn(null, now)).toBe(localToday(now))
  })
})
