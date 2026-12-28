import { describe, expect, it } from 'vitest'
import { nameMatches, refQuery, withRelated } from './complete'

const titles = ['Project Alpha', 'Books/Fiction', 'alpha-tag', 'Deep Work']
const complete = (before: string, after = '', limit?: number) => {
  const query = refQuery(before, after)
  return query && { from: query.from, options: nameMatches(query, titles, [], limit) }
}

describe('completing by name', () => {
  it('completes [[ links, prefix matches first, closing the brackets', () => {
    expect(complete('see [[al')).toEqual({
      from: 6,
      options: [
        { label: 'alpha-tag', apply: 'alpha-tag]]' },
        { label: 'Project Alpha', apply: 'Project Alpha]]' },
      ],
    })
    // Brackets already closed after the cursor.
    expect(complete('[[', ']] tail')!.options[0]).toEqual({ label: 'Project Alpha', apply: 'Project Alpha' })
  })

  it('completes #tags, bracketing names that need it', () => {
    expect(complete('#deep')).toEqual({ from: 1, options: [{ label: 'Deep Work', apply: '[[Deep Work]]' }] })
    expect(complete('x (#alpha-')!.options).toEqual([{ label: 'alpha-tag', apply: 'alpha-tag' }])
    expect(complete('#')!.options).toHaveLength(4)
  })

  it('stays quiet outside references', () => {
    expect(complete('plain text')).toBeNull()
    expect(complete('[[done]] then')).toBeNull()
    expect(complete('a#b')).toBeNull()
    expect(complete('## heading')).toBeNull()
  })

  it('offers names without a page too, after the pages that match as well', () => {
    const unwritten = ['Big Alps', 'Alps', 'Other']
    expect(nameMatches(refQuery('#al', '')!, titles, unwritten)).toEqual([
      { label: 'alpha-tag', apply: 'alpha-tag' },
      { label: 'Alps', apply: 'Alps', detail: 'no page yet' },
      { label: 'Project Alpha', apply: '[[Project Alpha]]' },
      { label: 'Big Alps', apply: '[[Big Alps]]', detail: 'no page yet' },
    ])
  })

  it('limits the number of options', () => {
    expect(complete('[[', '', 2)!.options).toHaveLength(2)
  })
})

describe('adding related pages', () => {
  const add = (before: string, related: string[]) => {
    const query = refQuery(before, '')!
    return withRelated(query, nameMatches(query, titles), related)
  }

  it('puts them after the matches by name, without repeating those', () => {
    expect(add('#deep', ['deep work', 'Focus Time'])).toEqual([
      { label: 'Deep Work', apply: '[[Deep Work]]' },
      { label: 'Focus Time', apply: '[[Focus Time]]', detail: 'related' },
    ])
  })

  it('offers what was typed first if no name matches', () => {
    expect(add('#gifts', ['Christmas'])).toEqual([
      { label: 'gifts', apply: 'gifts', detail: 'new page' },
      { label: 'Christmas', apply: 'Christmas', detail: 'related' },
    ])
    expect(add('[[gifts for', ['Christmas'])[0]).toEqual({
      label: 'gifts for',
      apply: 'gifts for]]',
      detail: 'new page',
    })
  })

  it('changes nothing without any', () => {
    expect(add('#gifts', [])).toEqual([])
    expect(add('#deep', ['Deep Work'])).toHaveLength(1)
  })
})
