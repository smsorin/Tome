import { afterEach, describe, expect, it, vi } from 'vitest'
import { api } from './api'

afterEach(() => vi.unstubAllGlobals())

describe('api.pages', () => {
  it('fetches the page list as JSON', async () => {
    const pages = [{ id: 'a', title: 'A', kind: 'page', path: 'pages/A.md', journal_date: null }]
    const fetch = vi.fn().mockResolvedValue(new Response(JSON.stringify(pages), { status: 200 }))
    vi.stubGlobal('fetch', fetch)

    await expect(api.pages()).resolves.toEqual(pages)
    expect(fetch).toHaveBeenCalledWith('/api/pages', { headers: { Accept: 'application/json' } })
  })

  it('rejects on HTTP errors', async () => {
    vi.stubGlobal('fetch', vi.fn().mockResolvedValue(new Response('nope', { status: 500 })))
    await expect(api.pages()).rejects.toThrow('/api/pages: HTTP 500')
  })
})
