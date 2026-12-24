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

describe('api.save', () => {
  it('PUTs the content with its base version', async () => {
    const result = { version: 'v2', content: '- a\n', path: 'pages/A.md', merged: false, conflict: false, task: null, color: null }
    const fetch = vi.fn(async (_url: string, _init: RequestInit) => new Response(JSON.stringify(result)))
    vi.stubGlobal('fetch', fetch)

    await expect(api.save('A/B', '- a\n', 'v1')).resolves.toEqual(result)
    const [url, init] = fetch.mock.calls[0]
    expect(url).toBe('/api/pages/A%2FB')
    expect(init.method).toBe('PUT')
    expect(init.keepalive).toBe(false)
    expect(JSON.parse(init.body as string)).toEqual({ content: '- a\n', base_version: 'v1' })
    await api.save('A', 'x', 'v1', true)
    expect(fetch.mock.calls[1][1].keepalive).toBe(true)
  })

  it("rejects with the server's error message, or the status", async () => {
    const body = JSON.stringify({ error: 'unknown base version v1; reload the page' })
    vi.stubGlobal('fetch', vi.fn().mockResolvedValue(new Response(body, { status: 409 })))
    await expect(api.save('A', 'x', 'v1')).rejects.toThrow('unknown base version v1; reload the page')
    vi.stubGlobal('fetch', vi.fn().mockResolvedValue(new Response('oops', { status: 502 })))
    await expect(api.save('A', 'x', 'v1')).rejects.toThrow('HTTP 502')
  })
})

describe('api.today', () => {
  it("fetches today's journal", async () => {
    const fetch = vi.fn().mockResolvedValue(new Response('{"title":"2026/12/24"}'))
    vi.stubGlobal('fetch', fetch)
    await expect(api.today()).resolves.toEqual({ title: '2026/12/24' })
    expect(fetch.mock.calls[0][0]).toBe('/api/journals/today')
  })
})
