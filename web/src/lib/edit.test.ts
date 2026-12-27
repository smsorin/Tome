import tidyCases from '../../../tests/fixtures/tidy.json'
import { describe, expect, it } from 'vitest'
import {
  appendBlock,
  hasConflict,
  indentBlock,
  indentUnit,
  mergeDown,
  mergeUp,
  moveBlock,
  outdentBlock,
  segments,
  segmentText,
  segmentTexts,
  setSegmentText,
  splitBlock,
  switchMarker,
  tidy,
} from './edit'

const page = [
  'alias:: A',
  'tags:: x',
  '',
  '- one',
  '\t- child **b**',
  '\t  key:: v',
  '\t  more text',
  '',
  '- two',
  '-',
  '',
].join('\n')

describe('segments', () => {
  it('cuts a page into header and blocks with line ranges', () => {
    const segs = segments(page)
    expect(segs.map((s) => [s.kind, s.start, s.end, s.next, s.depth, s.parent])).toEqual([
      ['props', 0, 2, 3, 0, null],
      ['block', 3, 4, 4, 0, null],
      ['block', 4, 7, 8, 1, 1],
      ['block', 8, 9, 9, 0, null],
      ['block', 9, 10, 10, 0, null],
    ])
    expect(segs[2].indent).toBe('\t')
  })

  it('handles preambles, empty files and first-block properties', () => {
    expect(segments('')).toEqual([])
    expect(segments('# Title\n\ntext\n').map((s) => [s.kind, s.start, s.end])).toEqual([['preamble', 0, 3]])
    expect(segments('- a:: 1\n- b\n').map((s) => [s.kind, s.start, s.end, s.next])).toEqual([
      ['props', 0, 1, 1],
      ['block', 1, 2, 2],
    ])
  })

  it('gives the editor text without bullet and indentation', () => {
    expect(segmentText(page, 0)).toBe('alias:: A\ntags:: x')
    expect(segmentText(page, 1)).toBe('one')
    expect(segmentText(page, 2)).toBe('child **b**\nkey:: v\nmore text')
    expect(segmentText(page, 4)).toBe('')
    expect(segmentText('Intro\n  indented\n', 0)).toBe('Intro\n  indented')
  })
})

describe('setSegmentText', () => {
  it('splices only the edited block back in', () => {
    const next = setSegmentText(page, 2, 'child edited\nkey:: v\nmore text\nnew line')
    expect(next).toBe(page.replace('\t- child **b**', '\t- child edited').replace('more text\n', 'more text\n\t  new line\n'))
  })

  it('keeps unchanged lines byte for byte', () => {
    // An odd continuation indent (two tabs) is kept when that line isn't edited.
    const odd = '- a\n\t\tcontinued\n- b'
    expect(setSegmentText(odd, 0, 'a!\ncontinued')).toBe('- a!\n\t\tcontinued\n- b')
    expect(setSegmentText(odd, 0, 'a\ncontinued')).toBe(odd)
  })

  it('writes empty blocks as a bare bullet and keeps blank lines unindented', () => {
    expect(setSegmentText('- a\n', 0, '')).toBe('-\n')
    expect(setSegmentText('\t- a\n', 0, 'x\n\ny')).toBe('\t- x\n\n\t  y\n')
  })

  it('edits headers and preambles as raw lines', () => {
    expect(setSegmentText(page, 0, 'alias:: B')).toBe(page.replace('alias:: A\ntags:: x', 'alias:: B'))
    expect(setSegmentText('Intro\n- a\n', 0, '')).toBe('- a\n')
  })

  it('preserves CRLF line endings and a missing trailing newline', () => {
    expect(setSegmentText('- a\r\n- b\r\n', 1, 'c')).toBe('- a\r\n- c\r\n')
    expect(setSegmentText('- a\n- b', 1, 'c')).toBe('- a\n- c')
  })
})

describe('splitBlock (Enter)', () => {
  it('moves the text after the cursor into a new sibling', () => {
    expect(splitBlock('- hello world\n- next\n', 0, 'hello world', 5)).toEqual({
      content: '- hello\n-  world\n- next\n',
      focus: 1,
      cursor: 0,
    })
    expect(splitBlock('\t- a\n', 0, 'a', 1).content).toBe('\t- a\n\t-\n')
  })

  it('makes the new block the first child of a block with children', () => {
    const edit = splitBlock('- p\n\t- c\n', 0, 'p', 1)
    expect(edit.content).toBe('- p\n\t-\n\t- c\n')
    expect(edit.focus).toBe(1)
  })

  it('drops the newline right at the split point and keeps trailing blank lines after the new block', () => {
    expect(splitBlock('- a\n  b\n\n- c\n', 0, 'a\nb', 1).content).toBe('- a\n- b\n\n- c\n')
  })
})

describe('indentBlock (Tab)', () => {
  it('makes the block and its children a child of the previous sibling', () => {
    const edit = indentBlock('- a\n- b\n  more\n\t- c\n\n- d\n', 1, 'b\nmore', 2)
    expect(edit).toEqual({ content: '- a\n\t- b\n\t  more\n\t\t- c\n\n- d\n', focus: 1, cursor: 2 })
  })

  it("follows the previous sibling's child indentation, or the file's unit", () => {
    expect(indentBlock('- a\n  - x\n- b\n', 2, 'b', 0)!.content).toBe('- a\n  - x\n  - b\n')
    expect(indentBlock('- a\n- b\n', 1, 'b', 0)!.content).toBe('- a\n\t- b\n')
    expect(indentBlock('- a\n  - x\n  - b\n', 2, 'b', 0)!.content).toBe('- a\n  - x\n    - b\n')
  })

  it('needs a previous sibling', () => {
    expect(indentBlock('- a\n', 0, 'a', 0)).toBeNull()
    expect(indentBlock('- a\n\t- b\n', 1, 'b', 0)).toBeNull()
    expect(indentBlock('Intro\n- a\n', 1, 'a', 0)).toBeNull()
  })
})

describe('outdentBlock (Shift-Tab)', () => {
  it('moves the block up a level; following siblings become its children', () => {
    const edit = outdentBlock('- p\n\t- a\n\t\t- a1\n\t- b\n', 1, 'a', 1)
    expect(edit).toEqual({ content: '- p\n- a\n\t- a1\n\t- b\n', focus: 1, cursor: 1 })
    expect(outdentBlock('- p\n    - a\n      x\n', 1, 'a\nx', 0)!.content).toBe('- p\n- a\n  x\n')
  })

  it('does nothing at the top level', () => {
    expect(outdentBlock('- a\n', 0, 'a', 0)).toBeNull()
  })
})

describe('mergeUp (Backspace at start)', () => {
  it("appends the block's text to the previous block", () => {
    expect(mergeUp('- one\n- two\n- three\n', 1, 'two')).toEqual({ content: '- onetwo\n- three\n', focus: 0, cursor: 3 })
    // The previous block in file order, which may be a deeper child.
    expect(mergeUp('- a\n\t- a1\n- b\n', 2, '')).toEqual({ content: '- a\n\t- a1\n', focus: 1, cursor: 2 })
  })

  it('only merges into blocks', () => {
    expect(mergeUp('- a\n', 0, 'a')).toBeNull()
    expect(mergeUp('title:: x\n\n- a\n', 1, 'a')).toBeNull()
  })
})

describe('mergeDown (Delete at the end)', () => {
  it('appends the next block to this one', () => {
    expect(mergeDown('- one\n- two\n- three\n', 0, 'one')).toEqual({ content: '- onetwo\n- three\n', focus: 0, cursor: 3 })
    // With what was typed since.
    expect(mergeDown('- one\n- two\n', 0, 'one!')).toEqual({ content: '- one!two\n', focus: 0, cursor: 4 })
  })

  it('on an empty block, moves the next one up with its children', () => {
    expect(mergeDown('- a\n-\n- b\n\t- b1\n', 1, '')).toEqual({ content: '- a\n- b\n\t- b1\n', focus: 1, cursor: 0 })
    expect(mergeDown('-\n\t- child\n', 0, '')).toEqual({ content: '- child\n', focus: 0, cursor: 0 })
    expect(mergeDown('- a\n-\n', 0, 'a')).toEqual({ content: '- a\n', focus: 0, cursor: 1 })
  })

  it('does nothing in the last block', () => {
    expect(mergeDown('- a\n', 0, 'a')).toBeNull()
  })
})

describe('moveBlock', () => {
  const page = '- a\n\t- a1\n\t  more\n\t\t- a2\n- b\n- c\n'
  const move = (content: string, i: number, before: number, depth: number) => moveBlock(content, i, before, depth)?.content ?? null

  it('takes along what is under it', () => {
    expect(moveBlock(page, 1, 5, 0)).toEqual({ content: '- a\n- b\n- c\n- a1\n  more\n\t- a2\n', index: 3 })
    expect(moveBlock(page, 0, 5, 1)).toEqual({ content: '- b\n- c\n\t- a\n\t\t- a1\n\t\t  more\n\t\t\t- a2\n', index: 2 })
    expect(moveBlock(page, 4, 0, 0)).toEqual({ content: '- c\n- a\n\t- a1\n\t  more\n\t\t- a2\n- b\n', index: 0 })
  })

  it('changes only the depth in the same place', () => {
    expect(move(page, 3, 4, 1)).toBe(page.replace('- b', '\t- b'))
    expect(move(page, 3, 3, 2)).toBe(page.replace('- b', '\t\t- b'))
    expect(move(page, 1, 2, 1)).toBe(page)
  })

  it('keeps the indentation, line endings and end of the file', () => {
    expect(move('- a\r\n  - b\r\n- c', 2, 1, 1)).toBe('- a\r\n  - c\r\n  - b')
    expect(move('tags:: x\n\nHello\n\n- a\n\n- b\n', 3, 2, 0)).toBe('tags:: x\n\nHello\n\n- b\n- a\n\n')
  })

  it('refuses what would change other blocks', () => {
    expect(move('- a\n- ```\n  open\n', 1, 0, 0)).toBeNull() // would take in the one below
    expect(move('- a\n- key:: value\n', 1, 0, 0)).toBeNull() // would be the page's properties
    expect(move('- a\n- b\n', 0, 0, 1)).toBeNull() // under nothing
  })

  it('moves any block anywhere, and changes nothing else', () => {
    // Every move on a page with some of everything.
    const page = 'Intro\n- a\n  k:: v\n\t- b\n\n\t\t- c\n- ```\n  - code\n  ```\n\t- d\n- e\n'
    const texts = segmentTexts(page)
    let moves = 0
    for (let i = 1; i < texts.length; i++) {
      for (let before = 1; before <= texts.length; before++) {
        for (let depth = 0; depth < 4; depth++) {
          const moved = moveBlock(page, i, before, depth)
          if (!moved) continue
          moves++
          expect(segmentTexts(moved.content)[moved.index]).toBe(texts[i])
          expect(segments(moved.content)[moved.index].depth).toBe(depth)
          expect(segmentTexts(moved.content).sort()).toEqual([...texts].sort())
          expect(moved.content.length - moved.content.replaceAll('\t', '').length).toBeLessThan(20)
          expect(moved.content.replaceAll('\t', '').split('\n').sort()).toEqual(page.replaceAll('\t', '').split('\n').sort())
        }
      }
    }
    expect(moves).toBeGreaterThan(40)
  })
})

describe('tidy', () => {
  it('removes empty bullets, wherever they are', () => {
    expect(tidy('-\n- a\n\t-\n\t- a1\n- \n-   \n- b\n-\n')).toBe('- a\n\t- a1\n- b\n')
    expect(tidy('type:: task\n\n-\n')).toBe('type:: task\n\n')
    expect(tidy('-\n')).toBe('')
  })

  it('removes an empty bullet with only empty ones under it, but not one with text', () => {
    expect(tidy('- a\n-\n\t-\n\t\t-\n')).toBe('- a\n')
    expect(tidy('-\n\t- child\n\t-\n')).toBe('-\n\t- child\n')
  })

  it('leaves everything else as it is', () => {
    const same = [
      '',
      '- a\r\n\r\n    -  odd  \r\n- b',
      '- ```\n  -\n  ```\n',
      '- \n  key:: value\n- b\n',
      'Some text\n\n- a\n\n\n',
    ]
    for (const content of same) expect(tidy(content)).toBe(content)
    expect(tidy('- a\r\n-\r\n\r\n- b')).toBe('- a\r\n\r\n- b')
  })

  it('agrees with the server', () => {
    for (const { name, before, after } of tidyCases) expect(tidy(before), name).toBe(after)
  })

  it('leaves a page with a conflict alone', () => {
    const conflict = '<<<<<<< your edit\n-\n=======\n- b\n>>>>>>> saved version\n'
    expect(tidy(conflict)).toBe(conflict)
  })
})

describe('appendBlock', () => {
  it('adds an empty top-level block at the end', () => {
    expect(appendBlock('- a\n\t- b\n')).toEqual({ content: '- a\n\t- b\n-\n', focus: 2, cursor: 0 })
    expect(appendBlock('')).toEqual({ content: '-\n', focus: 0, cursor: 0 })
    expect(appendBlock('alias:: x\n')).toEqual({ content: 'alias:: x\n-\n', focus: 1, cursor: 0 })
    expect(appendBlock('- a')).toEqual({ content: '- a\n-', focus: 1, cursor: 0 })
  })

  it('reuses an empty last block', () => {
    expect(appendBlock('- a\n-\n')).toEqual({ content: '- a\n-\n', focus: 1, cursor: 0 })
    expect(appendBlock('- a\n\t-\n').content).toBe('- a\n\t-\n-\n')
  })
})

describe('helpers', () => {
  it('detects the indentation unit', () => {
    expect(indentUnit('- a\n')).toBe('\t')
    expect(indentUnit('- a\n\t- b\n')).toBe('\t')
    expect(indentUnit('- a\n    - b\n  - c\n')).toBe('  ')
  })

  it('detects conflict markers', () => {
    expect(hasConflict('<<<<<<< your edit\na\n=======\nb\n>>>>>>> saved version\n')).toBe(true)
    expect(hasConflict('<<<<<<<\n>>>>>>>\n')).toBe(true)
    expect(hasConflict('- <<<<<<< not at line start\n')).toBe(false)
    expect(hasConflict('<<<<<<< only one side\n')).toBe(false)
  })
})

describe('switchMarker', () => {
  it('switches through done and back, changing only the marker', () => {
    const before = 'a:: b\r\n\r\n- LATER read  NOW\r\n\t- TODO x\r\n\t   odd indent\r\n\r\n- DOING'
    const now = switchMarker(before, 1)!
    expect(now).toBe(before.replace('LATER', 'NOW'))
    const read = switchMarker(now, 1)!
    expect(read).toBe(before.replace('LATER', 'DONE'))
    expect(switchMarker(read, 1)).toBe(before)
    const doing = switchMarker(before, 2)!
    expect(doing).toBe(before.replace('TODO', 'DOING'))
    const done = switchMarker(doing, 2)!
    expect(done).toBe(before.replace('TODO', 'DONE'))
    expect(switchMarker(done, 2)).toBe(before)
    expect(switchMarker(before, 3)).toBe(before.replace('- DOING', '- DONE'))
  })

  it('finds the marker after properties and in text before the first bullet', () => {
    expect(switchMarker('- k:: v\n  TODO x\n', 0)).toBe('- k:: v\n  DOING x\n')
    expect(switchMarker('TODO x\n\n- y\n', 0)).toBe('DOING x\n\n- y\n')
  })

  it('leaves other blocks alone', () => {
    const c = 'p:: v\n\n- WAITING a\n- plain TODO\n- LATERAL\n- x\n  TODO second line\n'
    for (const i of segments(c).keys()) expect(switchMarker(c, i)).toBeNull()
  })
})
