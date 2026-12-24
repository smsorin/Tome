// Splits a page into page properties and an outline of blocks. Mirrors
// crates/graph/src/parse.rs (see that file for the rules); both are tested
// against tests/fixtures/parse/.
import type { Property } from './bindings/Property'
import { dedup, lines, propertyRefs, scanRefs, updateFence, type Fence } from './refs'

export type Block = {
  depth: number
  parent: number | null
  /** Text before the first bullet (not part of the outline; no bullet). */
  preamble: boolean
  /** 1-based line of the block's first line. */
  line: number
  text: string
  properties: Property[]
  refs: string[]
}

export type ParsedPage = {
  page_properties: Property[]
  page_refs: string[]
  blocks: Block[]
}

type RawBlock = {
  width: number
  indentChars: number
  line: number
  text: string[]
  properties: Property[]
  fence: Fence
  preamble: boolean
}

/** Parses `key:: value` (key: ASCII letters, digits, `_`, `-`). */
export function parseProperty(line: string): Property | null {
  const at = line.indexOf('::')
  if (at <= 0) return null
  const key = line.slice(0, at)
  const value = line.slice(at + 2)
  if (!/^[A-Za-z0-9_-]+$/.test(key)) return null
  if (value !== '' && !value.startsWith(' ')) return null
  return [key, value.trim()]
}

function bullet(line: string): { indent: string; content: string } | null {
  const indent = /^[ \t]*/.exec(line)![0]
  const rest = line.slice(indent.length)
  if (rest.startsWith('- ')) return { indent, content: rest.slice(2) }
  if (rest === '-') return { indent, content: '' }
  return null
}

function stripLeadingWs(line: string, max: number): string {
  let i = 0
  while (i < max && (line[i] === ' ' || line[i] === '\t')) i++
  return line.slice(i)
}

function newBlock(line: number, indent: string, preamble: boolean): RawBlock {
  let width = 0
  for (const c of indent) width += c === '\t' ? 4 : 1
  return { width, indentChars: indent.length, line, text: [], properties: [], fence: null, preamble }
}

function push(block: RawBlock, line: string) {
  const inFence = block.fence !== null
  block.fence = updateFence(block.fence, line)
  const prop = !inFence && !block.preamble ? parseProperty(line) : null
  if (prop) block.properties.push(prop)
  else block.text.push(line)
}

function finish(raw: RawBlock): Block {
  while (raw.text.length && raw.text[raw.text.length - 1].trim() === '') raw.text.pop()
  const text = raw.text.join('\n')
  const refs = [...scanRefs(text), ...raw.properties.flatMap(propertyRefs)]
  return {
    depth: 0,
    parent: null,
    preamble: raw.preamble,
    line: raw.line,
    text,
    properties: raw.properties,
    refs: dedup(refs),
  }
}

export function parsePage(content: string): ParsedPage {
  let pageProperties: Property[] = []
  const raw: RawBlock[] = []
  let inHeader = true

  lines(content).forEach((line, idx) => {
    const lineNo = idx + 1
    const current = raw[raw.length - 1]
    const b = current?.fence ? null : bullet(line)
    if (b) {
      inHeader = false
      const block = newBlock(lineNo, b.indent, false)
      push(block, b.content)
      raw.push(block)
      return
    }
    if (inHeader) {
      const prop = parseProperty(line)
      if (prop) {
        pageProperties.push(prop)
        return
      }
      if (line.trim() === '') return
      inHeader = false
      raw.push(newBlock(lineNo, '', true))
    }
    const block = raw[raw.length - 1]
    push(block, block.preamble ? line : stripLeadingWs(line, block.indentChars + 2))
  })

  const finished = raw.map((r) => ({ width: r.width, preamble: r.preamble, block: finish(r) }))

  // A first block made only of properties (and without children) holds page properties.
  const first = finished[0]
  if (
    pageProperties.length === 0 &&
    first &&
    !first.preamble &&
    first.block.text === '' &&
    first.block.properties.length > 0 &&
    (finished.length === 1 || finished[1].width <= first.width)
  ) {
    finished.shift()
    pageProperties = first.block.properties
  }

  const stack: { width: number; index: number }[] = []
  const blocks = finished.map(({ width, preamble, block }, index) => {
    if (!preamble) {
      while (stack.length && stack[stack.length - 1].width >= width) stack.pop()
      block.parent = stack.length ? stack[stack.length - 1].index : null
      block.depth = stack.length
      stack.push({ width, index })
    }
    return block
  })

  return {
    page_properties: pageProperties,
    page_refs: dedup(pageProperties.flatMap(propertyRefs)),
    blocks,
  }
}

export type BlockNode = { block: Block; index: number; children: BlockNode[] }

/** Turns the flat block list into a tree. */
export function blockTree(blocks: Block[]): BlockNode[] {
  const nodes = blocks.map((block, index) => ({ block, index, children: [] as BlockNode[] }))
  const roots: BlockNode[] = []
  for (const node of nodes) {
    const parent = node.block.parent
    if (parent === null) roots.push(node)
    else nodes[parent].children.push(node)
  }
  return roots
}

/** Index of the top-level block that contains block `index` (itself, if it's top-level). */
export function rootBlock(blocks: Block[], index: number): number {
  let root = index
  for (let parent = blocks[root]?.parent; parent != null; parent = blocks[root].parent) root = parent
  return root
}

const MARKER = /^(TODO|DOING|DONE|LATER|NOW|WAITING|CANCELED|CANCELLED)(?: |$)/

/** Splits a leading task marker (`TODO`, `DONE`, ...) off a block's text. */
export function splitMarker(text: string): { marker: string | null; text: string } {
  const m = MARKER.exec(text)
  return m ? { marker: m[1], text: text.slice(m[0].length) } : { marker: null, text }
}

/** What clicking a marker switches it to: not started <-> in progress, in either naming (M7). */
const SWITCH: Record<string, string> = { LATER: 'NOW', NOW: 'LATER', TODO: 'DOING', DOING: 'TODO' }

/** The marker that clicking `marker` switches to; null when it doesn't switch (`DONE`, ...). */
export function switchedMarker(marker: string | null): string | null {
  return (marker && SWITCH[marker]) || null
}
