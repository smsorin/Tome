import { beforeEach, describe, expect, it } from 'vitest'
import { forgetCycles, nextMarker, rememberCycle } from './cycle'
import { withMarks } from './spelling'

/** The text after `n` clicks on its marker. */
function click(text: string, n = 1): string {
  for (let i = 0; i < n; i++) {
    const next = nextMarker(text)!
    rememberCycle(text)
    text = next + text.slice(text.split(/[ \n]/)[0].length)
  }
  return text
}

beforeEach(forgetCycles)

describe('nextMarker', () => {
  it('goes through done and back to where it started', () => {
    expect([1, 2, 3].map((n) => click('TODO x', n))).toEqual(['DOING x', 'DONE x', 'TODO x'])
    expect([1, 2, 3].map((n) => click('LATER x', n))).toEqual(['NOW x', 'DONE x', 'LATER x'])
    // The same text in the other naming, later on.
    expect(click('DOING x', 2)).toBe('TODO x')
  })

  it('goes to TODO when it is not known what it was', () => {
    expect(nextMarker('DONE x')).toBe('TODO')
    click('NOW x')
    expect(nextMarker('DONE y')).toBe('TODO')
    expect(nextMarker('DONE x')).toBe('LATER')
    forgetCycles()
    expect(nextMarker('DONE x')).toBe('TODO')
  })

  it('knows a block by its first line, whether or not words in it are marked', () => {
    click('NOW teh book\nmore')
    const marks = [{ start: 5, end: 8, suggestions: ['the'], was: null }]
    expect(nextMarker(withMarks({ text: 'DONE teh book\nother', marks }))).toBe('LATER')
  })

  it('leaves other markers and plain text alone', () => {
    expect(['WAITING x', 'CANCELED x', 'CANCELLED x', 'x', 'DONEx', ''].map(nextMarker)).toEqual([null, null, null, null, null, null])
  })
})
