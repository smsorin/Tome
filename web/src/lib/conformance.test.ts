// Runs the shared parser fixtures (tests/fixtures/parse) against the
// TypeScript outline parser AND the markdown renderer, so both agree with the
// Rust parser.
import { describe, expect, it } from 'vitest'
import { renderedRefs } from './markdown'
import { parsePage, type ParsedPage } from './outline'
import { dedup, scanRefs } from './refs'

const sources = import.meta.glob<string>('../../../tests/fixtures/parse/*.md', {
  query: '?raw',
  import: 'default',
  eager: true,
})
const expectations = import.meta.glob<ParsedPage>('../../../tests/fixtures/parse/*.json', {
  import: 'default',
  eager: true,
})
const names = Object.keys(sources)
  .filter((path) => !path.endsWith('/README.md'))
  .map((path) => path.slice(0, -3))

describe('parser conformance fixtures', () => {
  it('finds the fixture set', () => expect(names.length).toBeGreaterThanOrEqual(8))

  for (const name of names) {
    const content = sources[`${name}.md`]
    const expected = expectations[`${name}.json`]

    const label = name.split('/').pop()
    it(`${label}: outline matches`, () => {
      expect(parsePage(content)).toEqual(expected)
    })

    it(`${label}: renderer finds the same references as the scanner`, () => {
      // parsePage (checked above) already proves scanRefs matches Rust.
      for (const block of expected.blocks) {
        expect(dedup(renderedRefs(block.text)), block.text).toEqual(dedup(scanRefs(block.text)))
      }
    })
  }
})
