import { fireEvent, render, screen, waitFor } from '@testing-library/svelte'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import type { BacklinkGroup } from '../lib/api'
import { mockFetch } from '../test/fetch'
import Fragments from './Fragments.svelte'

const group = (title: string, text: string): BacklinkGroup => ({
  title,
  kind: 'page',
  journal_date: null,
  blocks: [{ line: 1, breadcrumbs: ['Above'], text, properties: [] }],
})
const zoo = group('Zoo', 'Giraffes eat leaves')
const trip = group('Trip', 'Saw a **giraffe**')
const all = { assistant: false, embeddings: true, fragments: true, ranking: true }
const block = (text: string, key = 1) => ({ key, text, parents: ['Animals'] })

let resize = () => {}
const screenIs = { matches: true }
beforeEach(() => {
  vi.useFakeTimers()
  screenIs.matches = true
  const add = (_: string, f: () => void) => (resize = f)
  vi.stubGlobal('matchMedia', () => Object.assign(screenIs, { addEventListener: add, removeEventListener: () => {} }))
})
afterEach(() => {
  vi.useRealTimers()
  vi.unstubAllGlobals()
})

const pause = () => vi.advanceTimersByTimeAsync(1100)
const sent = (fetch: ReturnType<typeof mockFetch>, path: string) =>
  fetch.mock.calls.filter(([url]) => url === path).map(([, init]) => JSON.parse(init!.body as string))
const titles = () => screen.queryAllByRole('heading').map((h) => h.textContent)

it('shows what is related, and then the most relevant on top', async () => {
  let ranked = (_: number[]) => {}
  const fetch = mockFetch({
    '/api/ai': all,
    'POST /api/fragments': [zoo, trip],
    'POST /api/ranking': [1],
  })
  const answer = new Promise<number[]>((r) => (ranked = r))
  vi.stubGlobal('fetch', async (url: string, init?: RequestInit) => {
    if (url === '/api/ranking') await answer
    return fetch(url, init)
  })
  const { rerender } = render(Fragments, { title: 'Here', writing: null })
  await pause()
  await rerender({ writing: block('What do') })
  await pause()
  expect(sent(fetch, '/api/fragments')).toEqual([]) // too little yet
  await rerender({ writing: block('What do giraffes eat') })
  await pause()
  const text = 'What do giraffes eat'
  expect(sent(fetch, '/api/fragments')).toEqual([{ title: 'Here', text, parents: ['Animals'] }])
  expect(titles()).toEqual(['Related', 'Zoo', 'Trip'])

  // Not while the mouse is there.
  await fireEvent.mouseEnter(screen.getByRole('complementary'))
  ranked([1])
  await pause()
  expect(titles()).toEqual(['Related', 'Zoo', 'Trip'])
  await fireEvent.mouseLeave(screen.getByRole('complementary'))
  expect(titles()).toEqual(['Most relevant', 'Trip', 'Related', 'Zoo'])
  const fragments = ['Zoo: Above › Giraffes eat leaves', 'Trip: Above › Saw a **giraffe**']
  expect(sent(fetch, '/api/ranking')).toEqual([{ text, parents: ['Animals'], fragments }])

  // They stay when nothing is written any more. A click opens the page.
  await rerender({ writing: null })
  const link = screen.getByRole('link', { name: 'Zoo' })
  const opened = vi.fn((e: Event) => e.preventDefault())
  link.addEventListener('click', opened)
  await fireEvent.click(screen.getByText('Giraffes eat leaves'))
  expect(opened).toHaveBeenCalledOnce()
  await fireEvent.click(link)
  expect(opened).toHaveBeenCalledTimes(2)
})

it('asks again only after enough has changed, and not for a while after an error', async () => {
  const routes: Record<string, unknown> = { '/api/ai': { ...all, ranking: false }, 'POST /api/fragments': [zoo] }
  const fetch = mockFetch(routes)
  const { rerender } = render(Fragments, { title: 'Here', writing: block('What do giraffes eat') })
  const asked = () => sent(fetch, '/api/fragments').length
  await pause()
  await pause()
  expect(asked()).toBe(1)
  await rerender({ writing: block('What do giraffes really eat') })
  await pause()
  expect(asked()).toBe(1)
  routes['POST /api/fragments'] = 500
  await rerender({ writing: block('What do giraffes really eat in the winter') })
  await pause()
  expect(asked()).toBe(2)
  expect(titles()).toEqual(['Related', 'Zoo'])
  await rerender({ writing: block('Something else entirely by now') })
  await pause()
  expect(asked()).toBe(2)
  await vi.advanceTimersByTimeAsync(120_000)
  routes['POST /api/fragments'] = []
  await rerender({ writing: block('And one more thing about the elephants') })
  await pause()
  expect(asked()).toBe(3)
  expect(titles()).toEqual(['Related', 'Zoo'])
})

it('drops an answer for a block that was left, and survives a failed ranking', async () => {
  let answer = () => {}
  const fetch = mockFetch({ '/api/ai': all, 'POST /api/fragments': [zoo, trip], 'POST /api/ranking': 500 })
  vi.stubGlobal('fetch', async (url: string, init?: RequestInit) => {
    if (url === '/api/fragments') await new Promise<void>((r) => (answer = r))
    return fetch(url, init)
  })
  const { rerender } = render(Fragments, { title: 'Here', writing: block('What do giraffes eat') })
  await pause()
  await rerender({ writing: block('Another block about elephants', 2) })
  answer()
  await vi.advanceTimersByTimeAsync(10)
  expect(titles()).toEqual([])
  await pause()
  answer()
  await vi.advanceTimersByTimeAsync(10)
  expect(titles()).toEqual(['Related', 'Zoo', 'Trip'])
})

it('is only there in a wide window', async () => {
  screenIs.matches = false
  const fetch = mockFetch({ '/api/ai': all, 'POST /api/fragments': [zoo] })
  render(Fragments, { title: 'Here', writing: block('What do giraffes eat') })
  await pause()
  expect(fetch).not.toHaveBeenCalled()
  screenIs.matches = true
  resize()
  await pause()
  await pause()
  vi.useRealTimers()
  await waitFor(() => expect(titles()).toEqual(['Related', 'Zoo']))
  screenIs.matches = false
  resize()
  await waitFor(() => expect(titles()).toEqual([]))
})
