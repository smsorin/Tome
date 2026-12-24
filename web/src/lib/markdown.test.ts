import { describe, expect, it } from 'vitest'
import { md, renderedRefs } from './markdown'

describe('markdown rendering', () => {
  it('renders page links and tags as escaped links', () => {
    expect(md.renderInline('see [[A & B]] and #tag and #[[Multi Word]]')).toBe(
      'see <a class="ref" href="/page/A%20%26%20B">A &amp; B</a> and ' +
        '<a class="ref tag" href="/page/tag">#tag</a> and ' +
        '<a class="ref tag" href="/page/Multi%20Word">#Multi Word</a>',
    )
  })

  it('leaves non-references as text', () => {
    expect(md.renderInline('[[]] #[[]] a#b # x')).toBe('[[]] #[[]] a#b # x')
  })

  it('uses LogSeq conventions: line breaks, no indented code, no raw HTML, linkified URLs', () => {
    expect(md.render('a\nb')).toBe('<p>a<br>\nb</p>\n')
    expect(md.render('x\n\n    not code')).toBe('<p>x</p>\n<p>not code</p>\n')
    expect(md.render('<b>x</b>')).toBe('<p>&lt;b&gt;x&lt;/b&gt;</p>\n')
    expect(md.renderInline('https://example.com/a#b')).toContain('href="https://example.com/a#b"')
  })

  it('finds references inside link labels (silent parsing)', () => {
    expect(renderedRefs('[see [[X]] and #y and #[[Z z]]](https://example.com)')).toEqual(['X', 'y', 'Z z'])
  })
})
