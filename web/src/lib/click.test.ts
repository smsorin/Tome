import { afterEach, describe, expect, it, vi } from 'vitest'
import { clickToEdit, sourceOffset, textBefore } from './click'
import { md } from './markdown'

/** Renders `source` as a block does and returns the offset for a click after `rendered`. */
function roundTrip(source: string, rendered: string): number {
  const div = document.createElement('div')
  div.innerHTML = md.render(source)
  const text = div.textContent!
  expect(text).toContain(rendered)
  return sourceOffset(source, text.slice(0, text.indexOf(rendered) + rendered.length))
}

describe('sourceOffset', () => {
  it('maps plain text one to one', () => {
    expect(sourceOffset('hello world', 'hello')).toBe(5)
    expect(sourceOffset('hello world', '')).toBe(0)
    expect(sourceOffset('hello world', 'hello world')).toBe(11)
  })

  it('skips markup that does not render', () => {
    const src = 'see [[Project Alpha]] and **bold** text'
    expect(roundTrip(src, 'see Project')).toBe('see [[Project'.length)
    expect(roundTrip(src, 'Alpha and bo')).toBe('see [[Project Alpha]] and **bo'.length)
    expect(roundTrip(src, 'bold')).toBe('see [[Project Alpha]] and **bold'.length)
    expect(roundTrip('a [link](http://x.y/z) b', 'link b')).toBe('a [link](http://x.y/z) b'.length)
    expect(roundTrip('Tom &amp; Jerry', 'Tom & J')).toBe('Tom &amp; J'.length)
  })

  it('lands after spaces when the click was after one', () => {
    expect(sourceOffset('one  two', 'one ')).toBe(5)
    expect(sourceOffset('one\ntwo', 'one\n')).toBe(3)
    expect(sourceOffset('one\n  two', 'one\ntw')).toBe('one\n  tw'.length)
  })

  it('skips rendered characters the source lacks', () => {
    expect(sourceOffset('ab', 'a•b')).toBe(2)
    expect(sourceOffset('ab', 'xyz')).toBe(0)
  })

  it('handles properties and markers', () => {
    const src = 'TODO call Bob\nowner:: [[Ann]]'
    expect(sourceOffset(src, 'TODOcall Bob\nownerAn')).toBe('TODO call Bob\nowner:: [[An'.length)
  })
})

describe('click to edit', () => {
  afterEach(() => {
    vi.unstubAllGlobals()
    delete (document as Partial<Document>).caretPositionFromPoint
    delete (document as Partial<Document>).caretRangeFromPoint
  })

  function setup(html: string) {
    const div = document.createElement('div')
    div.innerHTML = html
    document.body.append(div)
    return div
  }

  const click = (target: Element, currentTarget: Element) =>
    ({ target, currentTarget, clientX: 1, clientY: 2 }) as unknown as MouseEvent

  it('passes the text before the caret (standard API)', () => {
    const div = setup('<p>see <strong>bold</strong> text</p>')
    const bold = div.querySelector('strong')!.firstChild!
    document.caretPositionFromPoint = vi.fn(() => ({ offsetNode: bold, offset: 2 }) as unknown as CaretPosition)
    const edit = vi.fn()
    clickToEdit(click(div.querySelector('p')!, div), edit)
    expect(edit).toHaveBeenCalledWith('see bo')
    expect(document.caretPositionFromPoint).toHaveBeenCalledWith(1, 2)
    div.remove()
  })

  it('passes the text before the caret (older API)', () => {
    const div = setup('<p>hello</p>')
    const range = document.createRange()
    range.setStart(div.querySelector('p')!.firstChild!, 3)
    document.caretRangeFromPoint = vi.fn(() => range)
    expect(textBefore(click(div, div), div)).toBe('hel')
    div.remove()
  })

  it('passes null when the caret is unknown or outside the block', () => {
    const div = setup('<p>hello</p>')
    const edit = vi.fn()
    clickToEdit(click(div, div), edit)
    expect(edit).toHaveBeenLastCalledWith(null)
    document.caretPositionFromPoint = vi.fn(() => null)
    expect(textBefore(click(div, div), div)).toBeNull()
    document.caretPositionFromPoint = vi.fn(() => ({ offsetNode: document.body, offset: 0 }) as unknown as CaretPosition)
    expect(textBefore(click(div, div), div)).toBeNull()
    delete (document as Partial<Document>).caretPositionFromPoint
    document.caretRangeFromPoint = vi.fn(() => null)
    expect(textBefore(click(div, div), div)).toBeNull()
    div.remove()
  })

  it('ignores clicks on links and buttons and after selecting text', () => {
    const div = setup('<p><a href="/x">x</a> <button>b</button> y</p>')
    const edit = vi.fn()
    clickToEdit(click(div.querySelector('a')!, div), edit)
    clickToEdit(click(div.querySelector('button')!, div), edit)
    vi.stubGlobal('getSelection', () => ({ toString: () => 'y' }))
    clickToEdit(click(div.querySelector('p')!, div), edit)
    expect(edit).not.toHaveBeenCalled()
  })
})
