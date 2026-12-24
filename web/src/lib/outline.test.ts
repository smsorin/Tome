import { describe, expect, it } from 'vitest'
import { blockTree, parsePage, rootBlock, parseProperty, splitMarker, switchedMarker } from './outline'
import { dedup, lines, propertyRefs, scanRefs } from './refs'

// Edge cases mirrored from crates/graph/src/parse.rs unit tests.
describe('properties', () => {
  it('parses key:: value', () => {
    expect(parseProperty('key:: value')).toEqual(['key', 'value'])
    expect(parseProperty('empty::')).toEqual(['empty', ''])
    expect(parseProperty('no space::x')).toBeNull()
    expect(parseProperty('key::x')).toBeNull()
    expect(parseProperty(':: value')).toBeNull()
    expect(parseProperty('plain text')).toBeNull()
  })

  it('extracts refs by key', () => {
    expect(propertyRefs(['Tags', 'a, #b, [[C d]], , #[[e]]'])).toEqual(['a', 'b', 'C d', 'e'])
    expect(propertyRefs(['note', 'see [[X]] and #y'])).toEqual(['X', 'y'])
    expect(propertyRefs(['id', '6766a1b2-0000'])).toEqual([])
  })
})

describe('scanRefs', () => {
  it('treats unterminated inline code as literal', () => {
    expect(scanRefs('``open #tag')).toEqual(['tag'])
    expect(scanRefs('`a`` #x')).toEqual(['x'])
    expect(scanRefs('`` a ` b `` #y')).toEqual(['y'])
  })

  it('handles #[[ and # edge cases', () => {
    expect(scanRefs('#[[]] #[[x')).toEqual([])
    expect(scanRefs('trailing #')).toEqual([])
    expect(scanRefs('\\a #b')).toEqual(['b'])
    expect(scanRefs('~~~\n#in\n~~~\n#out')).toEqual(['out'])
  })

  it('dedups case-insensitively, keeping the first spelling', () => {
    expect(dedup(['A', 'a', 'B'])).toEqual(['A', 'B'])
  })
})

describe('parsePage', () => {
  it('handles CRLF and unicode', () => {
    const page = parsePage('- été #café\r\n\t- 子 [[ページ]]\r\n')
    expect(page.blocks[0].refs).toEqual(['café'])
    expect(page.blocks[1].refs).toEqual(['ページ'])
    expect(page.blocks[1].parent).toBe(0)
  })

  it('handles empty pages', () => {
    const empty = { page_properties: [], page_refs: [], blocks: [] }
    expect(parsePage('')).toEqual(empty)
    expect(parsePage('\n\n')).toEqual(empty)
    expect(lines('')).toEqual([])
  })

  it('keeps a first property block that has children', () => {
    const page = parsePage('- tags:: x\n\t- child\n')
    expect(page.page_properties).toEqual([])
    expect(page.blocks).toHaveLength(2)
    expect(page.blocks[0].refs).toEqual(['x'])
  })

  it('builds a tree', () => {
    const tree = blockTree(parsePage('- a\n\t- b\n\t\t- c\n- d\n').blocks)
    expect(tree.map((n) => n.block.text)).toEqual(['a', 'd'])
    expect(tree[0].children[0].children[0].block.text).toBe('c')
  })
})

describe('rootBlock', () => {
  it('finds the top-level block', () => {
    const { blocks } = parsePage('- a\n\t- b\n\t\t- c\n- d\n\t- e\n')
    expect([0, 1, 2, 3, 4].map((i) => rootBlock(blocks, i))).toEqual([0, 0, 0, 3, 3])
  })
})

describe('splitMarker', () => {
  it('splits task markers', () => {
    expect(splitMarker('TODO write tests')).toEqual({ marker: 'TODO', text: 'write tests' })
    expect(splitMarker('DONE')).toEqual({ marker: 'DONE', text: '' })
    expect(splitMarker('TODOS are not markers')).toEqual({ marker: null, text: 'TODOS are not markers' })
  })
})

describe('switchedMarker', () => {
  it('switches between not started and in progress, keeping the naming', () => {
    expect(['LATER', 'NOW', 'TODO', 'DOING'].map(switchedMarker)).toEqual(['NOW', 'LATER', 'DOING', 'TODO'])
    expect(['DONE', 'WAITING', 'CANCELED', 'CANCELLED', null].map(switchedMarker)).toEqual([null, null, null, null, null])
  })
})
