import { describe, expect, it } from 'vitest'
import { md } from './markdown'
import { correct, replaceWord, showMarks, withMarks, wordOf } from './spelling'

const at = (text: string, word: string, obvious: boolean, suggestions: string[]) => {
  const start = text.indexOf(word)
  return { start, end: start + word.length, suggestions, obvious }
}

describe('spelling', () => {
  const text = 'teh **quuxle** wierd'
  const found = [at(text, 'teh', true, ['the']), at(text, 'quuxle', false, []), at(text, 'wierd', true, ['weird'])]

  it('corrects the obvious mistakes, and knows where the marks are then', () => {
    const marked = correct('I saw ' + text, found.map((m) => ({ ...m, start: m.start + 6, end: m.end + 6 })))
    expect(marked.text).toBe('I saw the **quuxle** weird')
    expect(marked.marks.map((m) => [wordOf(marked.text, m), m.was])).toEqual([
      ['the', 'teh'],
      ['quuxle', null],
      ['weird', 'wierd'],
    ])
  })

  it('replaces a word everywhere it is marked for the same reason', () => {
    const twice = correct('abc x abc y', [
      { start: 0, end: 3, suggestions: ['abcde'], obvious: false },
      { start: 6, end: 9, suggestions: ['abcde'], obvious: false },
      { start: 10, end: 11, suggestions: [], obvious: false },
    ])
    const { text, marks } = replaceWord(twice, twice.marks[1], 'abcde')
    expect(text).toBe('abcde x abcde y')
    expect(marks.map((m) => wordOf(text, m))).toEqual(['y'])
  })

  it('shows the marks in the rendered text', () => {
    const html = showMarks(md.renderInline(withMarks(correct(text, found))))
    const el = document.createElement('div')
    el.innerHTML = html
    expect(el.textContent).toBe('the quuxle weird')
    expect([...el.querySelectorAll('.corrected')].map((e) => e.textContent)).toEqual(['the', 'weird'])
    expect(el.querySelector('strong > .misspelt')!.textContent).toBe('quuxle')
  })
})
