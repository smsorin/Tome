import { expect, it } from 'vitest'
import { dropAt, scrollStep, type Row } from './drag'

// a, its child b, and c; what's dragged was segment 3, between b and c.
const rows: Row[] = [
  { segment: 1, depth: 0, top: 0, bottom: 20 },
  { segment: 2, depth: 1, top: 20, bottom: 40 },
  { segment: 4, depth: 0, top: 60, bottom: 80 },
]

it('finds the place, and a depth that is possible there', () => {
  expect(dropAt(rows, -5, 3, 5)).toEqual({ before: 1, depth: 0, y: 0 })
  // Between a and its child: only as another child.
  expect(dropAt(rows, 15, 0, 5)).toEqual({ before: 2, depth: 1, y: 20 })
  for (const [depth, expected] of [[-1, 0], [0, 0], [1, 1], [2, 2], [7, 2]]) {
    expect(dropAt(rows, 45, depth, 5)).toEqual({ before: 4, depth: expected, y: 40 })
  }
  expect(dropAt(rows, 500, 1, 5)).toEqual({ before: 5, depth: 1, y: 80 })
  expect(dropAt([], 0, 0, 1)).toBeNull()
})

it('scrolls near the edges', () => {
  expect([10, 300, 595].map((y) => Math.sign(scrollStep(y, 600)))).toEqual([-1, 0, 1])
})
