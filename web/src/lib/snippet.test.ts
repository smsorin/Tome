import { describe, expect, it } from 'vitest'
import { snippet } from './snippet'

/** The snippet with its hits in «». */
const show = (line: string, query: string) =>
  snippet(line, query)
    .map((p) => (p.hit ? `«${p.text}»` : p.text))
    .join('')

describe('snippet', () => {
  it('marks every match, ignoring case, without the bullet', () => {
    expect(show('\t- Bob and bob', 'BOB')).toBe('«Bob» and «bob»')
    expect(show('- un ÉCLAIR', ' éclair ')).toBe('un «ÉCLAIR»')
    expect(show('- nothing', 'x')).toBe('nothing')
  })

  it('takes the query as plain text', () => {
    expect(show('a.c abc (x)* [[P/Q]] $5 \\n {2}', 'a.c')).toBe('«a.c» abc (x)* [[P/Q]] $5 \\n {2}')
    for (const q of ['(x)*', '[[P/Q]]', '$5', '\\n', '{2}', 'x-y', '^|?+']) {
      expect(show(`a ${q} b`, q)).toBe(`a «${q}» b`)
    }
  })

  it('cuts long lines around the first match', () => {
    const cut = snippet(`${'a'.repeat(500)}needle${'b'.repeat(500)}`, 'needle')
    expect(cut.map((p) => p.text)).toEqual([`…${'a'.repeat(60)}`, 'needle', `${'b'.repeat(133)}…`])
  })
})
