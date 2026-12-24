import { describe, expect, it } from 'vitest'
import { refCompletions } from './complete'

const titles = ['Project Alpha', 'Books/Fiction', 'alpha-tag', 'Deep Work']

describe('refCompletions', () => {
  it('completes [[ links, prefix matches first, closing the brackets', () => {
    expect(refCompletions('see [[al', '', titles)).toEqual({
      from: 6,
      options: [
        { label: 'alpha-tag', apply: 'alpha-tag]]' },
        { label: 'Project Alpha', apply: 'Project Alpha]]' },
      ],
    })
    // Brackets already closed after the cursor.
    expect(refCompletions('[[', ']] tail', titles)!.options[0]).toEqual({ label: 'Project Alpha', apply: 'Project Alpha' })
  })

  it('completes #tags, bracketing names that need it', () => {
    expect(refCompletions('#deep', '', titles)).toEqual({ from: 1, options: [{ label: 'Deep Work', apply: '[[Deep Work]]' }] })
    expect(refCompletions('x (#alpha-', '', titles)!.options).toEqual([{ label: 'alpha-tag', apply: 'alpha-tag' }])
    expect(refCompletions('#', '', titles)!.options).toHaveLength(4)
  })

  it('stays quiet outside references', () => {
    expect(refCompletions('plain text', '', titles)).toBeNull()
    expect(refCompletions('[[done]] then', '', titles)).toBeNull()
    expect(refCompletions('a#b', '', titles)).toBeNull()
    expect(refCompletions('## heading', '', titles)).toBeNull()
  })

  it('limits the number of options', () => {
    expect(refCompletions('[[', '', titles, 2)!.options).toHaveLength(2)
  })
})
