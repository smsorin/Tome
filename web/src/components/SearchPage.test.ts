import { fireEvent, render, screen, waitFor } from '@testing-library/svelte'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { SearchResults } from '../lib/api'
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
    expect(fetch).toHaveBeenCalledTimes(1)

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
