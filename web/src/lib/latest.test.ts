import { expect, it } from 'vitest'
import { latest, wordsChanged } from './latest'

it('does one thing at a time, and skips what is outdated', async () => {
  const done: number[] = []
  let finish = () => {}
  const run = latest(async (n: number) => {
    done.push(n)
    await new Promise<void>((r) => (finish = r))
  })
  const all = run(1)
  void run(2)
  void run(3)
  expect(done).toEqual([1])
  finish()
  await new Promise((r) => setTimeout(r))
  expect(done).toEqual([1, 3])
  finish()
  await all
})

it('counts changed words', () => {
  expect(wordsChanged('', 'Feed the giraffes')).toBe(3)
  expect(wordsChanged('feed the giraffes', 'Feed the, the zebras')).toBe(3)
  expect(wordsChanged('a b', 'b a')).toBe(0)
})
