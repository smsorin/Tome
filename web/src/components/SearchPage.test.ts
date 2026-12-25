import { fireEvent, render, screen, waitFor } from '@testing-library/svelte'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { SearchResults } from '../lib/api'
import { asked } from '../lib/ask.svelte'
import { connection } from '../lib/connection.svelte'
import { privacy } from '../lib/privacy.svelte'
import { location } from '../lib/router.svelte'
import { mockFetch } from '../test/fetch'
import SearchPage from './SearchPage.svelte'

const results: SearchResults = {
  pages: [
    { title: 'Plan trip', lines: [{ line: 2, text: 'next:: Wait for [[Bob]]' }, { line: 5, text: '\t- bob called' }] },
    { title: '2026/12/20', lines: [{ line: 1, text: '- Met Bob' }] },
  ],
  more: false,
}

beforeEach(() => {
  location.path = '/search'
  location.search = ''
})
afterEach(() => {
  vi.unstubAllGlobals()
  connection.online = true
  privacy.on = false
  asked.last = null
})

describe('SearchPage', () => {
  it('lists pages with their matching lines, highlighted', async () => {
    mockFetch({ '/api/search?q=bob': results })
    const { container } = render(SearchPage, { query: 'bob' })
    const link = await screen.findByRole('link', { name: /Plan trip/ })
    expect(link).toHaveAttribute('href', '/page/Plan%20trip')
    expect([...container.querySelectorAll('.search-line')].map((l) => l.textContent)).toEqual([
      'next:: Wait for [[Bob]]',
      'bob called',
      'Met Bob',
    ])
    expect([...container.querySelectorAll('mark')].map((m) => m.textContent)).toEqual(['Bob', 'bob', 'Bob'])
    expect(screen.queryByText(/Only the first/)).toBeNull()
    // With results to look at, the box doesn't take the focus.
    expect(screen.getByRole('searchbox')).not.toHaveFocus()
    expect(document.title).toBe('Search · Tracker')
  })

  it('waits for typing to pause, and says when there is nothing or more', async () => {
    const fetch = mockFetch({
      '/api/search?q=no%20such': { pages: [], more: false },
      '/api/search?q=bob': { ...results, more: true },
    })
    const { rerender } = render(SearchPage, { query: '' })
    const box = screen.getByRole('searchbox')
    expect(box).toHaveFocus()
    await fireEvent.input(box, { target: { value: 'no' } })
    expect(location.search).toBe('?q=no')
    await rerender({ query: 'no' })
    await rerender({ query: 'no such ' })
    expect(await screen.findByText('Nothing found for “no such”.')).toBeInTheDocument()
    expect(fetch.mock.calls.filter(([url]) => url.startsWith('/api/search'))).toHaveLength(1)

    await rerender({ query: 'bob' })
    expect(await screen.findByText('Only the first 2 pages are shown.')).toBeInTheDocument()
    await rerender({ query: ' ' })
    expect(screen.queryByRole('link')).toBeNull()
  })

  it('ignores answers to an earlier query', async () => {
    let answer = (_: Response) => {}
    const slow = new Promise<Response>((resolve) => (answer = resolve))
    const fetch = vi.fn((url: string) =>
      url.endsWith('q=old') ? slow : Promise.resolve(new Response(JSON.stringify(results))),
    )
    vi.stubGlobal('fetch', fetch)
    const { rerender } = render(SearchPage, { query: 'old' })
    await waitFor(() => expect(fetch).toHaveBeenCalled())
    await rerender({ query: 'bob' })
    await screen.findByRole('link', { name: /Plan trip/ })
    answer(new Response(JSON.stringify({ pages: [], more: false })))
    await new Promise((resolve) => setTimeout(resolve, 20))
    expect(screen.getByRole('link', { name: /Plan trip/ })).toBeInTheDocument()
  })

  it('shows errors, and searches again once back online', async () => {
    mockFetch({ '/api/search?q=bob': 500 })
    const { rerender } = render(SearchPage, { query: 'bob' })
    expect(await screen.findByText(/HTTP 500/)).toBeInTheDocument()

    vi.stubGlobal('fetch', vi.fn().mockRejectedValue(new TypeError('Failed to fetch')))
    await rerender({ query: 'bo' })
    expect(await screen.findByText(/Search needs the server/)).toBeInTheDocument()

    mockFetch({ '/api/search?q=bo': results })
    connection.online = true
    expect(await screen.findByRole('link', { name: /Plan trip/ })).toBeInTheDocument()
    expect(screen.queryByText(/Search needs the server/)).toBeNull()
  })

  it('blurs the lines in privacy mode, but not the titles', async () => {
    privacy.on = true
    mockFetch({ '/api/search?q=bob': results })
    const { container } = render(SearchPage, { query: 'bob' })
    await screen.findByRole('link', { name: /Plan trip/ })
    expect(container.querySelectorAll('[data-veiled] .search-line')).toHaveLength(3)
    expect(container.querySelector('[data-veiled] .search-title')).toBeNull()
  })
})

describe('SearchPage with AI', () => {
  const both = { assistant: true, embeddings: true }
  const similar = [
    { title: '2026/12/01', text: 'Robert came by' },
    { title: 'Robert', text: 'Robert' },
  ]
  const answer = { text: 'Bob is on [[Plan trip]]. ![x](https://x.org/?notes)', truncated: false, model: 'some-model' }
  const askButton = () => screen.findByRole('button', { name: 'Ask AI' })

  it('also lists pages close in meaning', async () => {
    mockFetch({ '/api/ai': both, '/api/search?q=bob': results, '/api/similar?q=bob': similar })
    const { container, rerender } = render(SearchPage, { query: 'bob' })
    const link = await screen.findByRole('link', { name: /Robert came by/ })
    expect(link).toHaveAttribute('href', '/page/2026%2F12%2F01')
    // The sentence is left out where it's only the title.
    expect(container.querySelectorAll('.similar .search-line')).toHaveLength(1)
    expect(screen.getByRole('heading', { name: 'With this text' })).toBeInTheDocument()

    mockFetch({ '/api/search?q=x': results, '/api/similar?q=x': [] })
    await rerender({ query: 'x' })
    expect(await screen.findByText('Nothing close to “x”.')).toBeInTheDocument()
    await rerender({ query: '' })
    expect(screen.queryByText('Close in meaning')).toBeNull()
  })

  it('shows each kind of result without waiting for the others', async () => {
    let finish = (_: Response) => {}
    const slow = new Promise<Response>((resolve) => (finish = resolve))
    const respond = (body: unknown) => new Response(JSON.stringify(body))
    vi.stubGlobal(
      'fetch',
      vi.fn(async (url: string) => {
        if (url === '/api/ai') return respond(both)
        if (url === '/api/ask') return respond(answer)
        return url.startsWith('/api/similar') ? respond(similar) : slow
      }),
    )
    render(SearchPage, { query: 'bob' })
    await fireEvent.click(await askButton())
    expect(await screen.findByText(/By some-model/)).toBeInTheDocument()
    expect(await screen.findByText('Robert came by')).toBeInTheDocument()
    expect(screen.queryByText('With this text')).toBeNull()
    finish(respond(results))
    expect(await screen.findByText('With this text')).toBeInTheDocument()
  })

  it('a failing search by meaning leaves the text search alone', async () => {
    mockFetch({ '/api/ai': both, '/api/search?q=bob': results, '/api/similar?q=bob': 500 })
    render(SearchPage, { query: 'bob' })
    expect(await screen.findByText(/HTTP 500/)).toBeInTheDocument()
    expect(screen.getByRole('link', { name: /Plan trip/ })).toBeInTheDocument()
  })

  it('asks only when told to, and keeps the answer', async () => {
    const asks: unknown[] = []
    const fetch = mockFetch({
      '/api/ai': both,
      '/api/search?q=where%20is%20bob': results,
      '/api/similar?q=where%20is%20bob': similar,
      '/api/search?q=other': results,
      '/api/similar?q=other': [],
      'POST /api/ask': (body: unknown) => {
        asks.push(body)
        return answer
      },
    })
    const { container, rerender, unmount } = render(SearchPage, { query: 'where is bob ' })
    await screen.findByText('Robert came by')
    expect(asks).toEqual([])
    const form = container.querySelector('form')!
    fireEvent.submit(form)
    await fireEvent.submit(form) // while waiting: not sent twice
    expect(await screen.findByText(/By some-model, from all your notes/)).toBeInTheDocument()
    expect(asks).toEqual([{ question: 'where is bob' }])
    expect(container.querySelector('.answer a.ref')).toHaveAttribute('href', '/page/Plan%20trip')
    // Never loads anything from elsewhere.
    expect(container.querySelector('.answer img')).toBeNull()

    await rerender({ query: 'other' })
    expect(container.querySelector('.answer')).toBeNull()
    unmount()
    const back = render(SearchPage, { query: 'where is bob' })
    expect(back.container.querySelector('.answer-text')).toHaveTextContent('Bob is on Plan trip.')
    expect(asks).toHaveLength(1)
    expect(fetch).toHaveBeenCalled()
  })

  it('says that it is reading, why it failed, and when the answer is cut off', async () => {
    let reply: unknown = 500
    mockFetch({ '/api/ai': { assistant: true, embeddings: false }, '/api/search?q=bob': results })
    const others = globalThis.fetch
    let finish = () => {}
    vi.stubGlobal('fetch', async (url: string, init?: RequestInit) => {
      if (url !== '/api/ask') return others(url, init)
      await new Promise<void>((resolve) => (finish = resolve))
      return reply === 500
        ? new Response(JSON.stringify({ error: 'the AI provider is unavailable' }), { status: 500 })
        : new Response(JSON.stringify(reply))
    })
    render(SearchPage, { query: 'bob' })
    const button = await askButton()
    await fireEvent.click(button)
    expect(screen.getByText(/Reading all your notes/)).toBeInTheDocument()
    expect(button).toBeDisabled()
    finish()
    expect(await screen.findByText(/the AI provider is unavailable/)).toBeInTheDocument()

    reply = { ...answer, truncated: true }
    await fireEvent.click(button)
    finish()
    expect(await screen.findByText(/Cut off/)).toBeInTheDocument()
  })

  it('has nothing to ask without an assistant, a question or the server', async () => {
    const fetch = mockFetch({ '/api/ai': { assistant: false, embeddings: false }, '/api/search?q=bob': results })
    const { container, rerender } = render(SearchPage, { query: 'bob' })
    await screen.findByRole('link', { name: /Plan trip/ })
    expect(screen.queryByRole('button', { name: 'Ask AI' })).toBeNull()
    expect(screen.queryByRole('heading', { level: 2 })).toBeNull()
    await fireEvent.submit(container.querySelector('form')!)
    expect(fetch).not.toHaveBeenCalledWith('/api/ask', expect.anything())

    connection.online = false
    mockFetch({ '/api/ai': both, '/api/search?q=bob': results, '/api/similar?q=bob': [] })
    connection.online = true
    await rerender({ query: '' })
    expect(await askButton()).toBeDisabled()
    await rerender({ query: 'bob' })
    expect(await askButton()).toBeEnabled()
    connection.online = false
    await waitFor(() => expect(screen.getByRole('button', { name: 'Ask AI' })).toBeDisabled())
  })

  it('blurs answers and sentences in privacy mode', async () => {
    privacy.on = true
    asked.last = { question: 'bob', answer, error: null }
    mockFetch({ '/api/ai': both, '/api/search?q=bob': results, '/api/similar?q=bob': similar })
    const { container } = render(SearchPage, { query: 'bob' })
    await screen.findByText('Robert came by')
    expect(container.querySelector('.answer-text')).toHaveAttribute('data-veiled', 'answer')
    expect(container.querySelector('.similar .search-line')).toHaveAttribute('data-veiled', 'search:2026/12/01')
  })
})
