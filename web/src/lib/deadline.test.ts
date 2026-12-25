import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { dateInWords, TypedDeadline } from './deadline'

const THURSDAY = new Date(2026, 11, 24, 23, 30)

describe('dateInWords', () => {
  it.each([
    ['today', '2026-12-24'],
    ['Tomorrow', '2026-12-25'],
    ['day after tomorrow', '2026-12-26'],
    ['in 20 days', '2027-01-13'],
    ['20 days', '2027-01-13'],
    ['in  three   weeks', '2027-01-14'],
    ['2 weeks from now', '2027-01-07'],
    ['next week', '2026-12-31'],
    ['monday next week', '2026-12-28'],
    ['this week', '2026-12-27'],
    ['end of the week', '2026-12-27'],
    ['end of next week', '2027-01-03'],
    ['this weekend', '2026-12-26'],
    ['thursday', '2026-12-24'],
    ['by Friday', '2026-12-25'],
    ['next friday', '2027-01-01'],
    ['last friday', '2026-12-18'],
    ['next month', '2027-01-24'],
    ['end of month', '2026-12-31'],
    ['end of next month', '2027-01-31'],
    ['3 jan', '2027-01-03'],
    ['28 December 2026', '2026-12-28'],
    ['Jan 3rd', '2027-01-03'],
  ])('%s is %s', (text, date) => expect(dateInWords(text, THURSDAY)).toBe(date))

  it.each([
    '', 'soon', '5', '2027', '31 feb',
    // Numeric dates are the server's, and never month first.
    '2026-12-28', '28/12/2026', '12/28/2026', '28.12.', 'monday 12/28/2026', '12 / 28 / 2026',
    // Only partly a date, more than one day, or a time that would be lost.
    'call Bob friday', 'friday or saturday', 'fri - sat', 'friday at 5pm', 'in 3 hours',
  ])('%s is left alone', (text) => expect(dateInWords(text, THURSDAY)).toBeNull())

  it('stays in the month meant when that has fewer days', () => {
    expect(dateInWords('next month', new Date(2027, 0, 31))).toBe('2027-02-28')
    expect(dateInWords('in 3 months', new Date(2026, 10, 30))).toBe('2027-02-28')
    expect(dateInWords('in 2 months', new Date(2027, 0, 31))).toBe('2027-03-31')
    expect(dateInWords('end of next month', new Date(2027, 0, 31))).toBe('2027-02-28')
  })

  it('counts days across the change to summer time', () => {
    expect(dateInWords('in 7 days', new Date(2027, 2, 25, 0, 5))).toBe('2027-04-01')
  })
})

describe('TypedDeadline', () => {
  beforeEach(() => void vi.useFakeTimers({ now: THURSDAY }))
  afterEach(() => void vi.useRealTimers())

  const resolve = (content: string, before = '') => {
    const deadline = new TypedDeadline()
    deadline.typed(content)
    return deadline.resolve(content, before)
  }

  it('replaces only the deadline', () => {
    expect(resolve('type:: task\r\nDeadline:: next week\r\nnext:: x\r\n\r\n- deadline:: tomorrow\r\n')).toBe(
      'type:: task\r\nDeadline:: 2026-12-31\r\nnext:: x\r\n\r\n- deadline:: tomorrow\r\n',
    )
    expect(resolve('- type:: spark\n  deadline:: tomorrow\n- x\n')).toBe('- type:: spark\n  deadline:: 2026-12-25\n- x\n')
    expect(resolve('- deadline:: tomorrow\n  type:: spark\n')).toBe('- deadline:: 2026-12-25\n  type:: spark\n')
  })

  it.each([
    'type:: task\ndeadline:: 28/12/2026\n',
    'type:: task\ndeadline:: soon\n',
    'type:: task\ndeadline::\n',
    'type:: project\ndeadline:: tomorrow\n',
    'deadline:: tomorrow\n',
    'type:: task\n\n- deadline:: tomorrow\n',
    'type:: task\ndeadline:: tomorrow\n\n<<<<<<< your edit\n- a\n=======\n- b\n>>>>>>> saved version\n',
  ])('leaves %j alone', (content) => expect(resolve(content)).toBe(content))

  it("leaves one that was there already: it's unknown when it was written", () => {
    const before = 'type:: task\ndeadline:: tomorrow\n'
    expect(resolve(`${before}next:: x\n`, before)).toBe(`${before}next:: x\n`)
  })

  it('counts from when it was typed, however long the editor stays open', () => {
    const deadline = new TypedDeadline()
    const content = 'type:: task\ndeadline:: tomorrow\n'
    deadline.typed(content)
    vi.setSystemTime(new Date(2026, 11, 26))
    deadline.typed(`${content}next:: x\n`)
    expect(deadline.resolve(content, '')).toContain('2026-12-25')
    deadline.typed(content.replace('tomorrow', 'today'))
    expect(deadline.resolve(content.replace('tomorrow', 'today'), '')).toContain('2026-12-26')
  })
})
