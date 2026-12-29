import { afterEach, describe, expect, it, vi } from 'vitest'
import { api, DeniedError, OfflineError, type PageData } from './api'
import { recall, remember, rememberPage, updateCopy } from './offline'
import { connection } from './connection.svelte'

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

describe('offline', () => {
  const down = () =>
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => {
        throw new TypeError('Failed to fetch')
      }),
    )
  const serve = (body: unknown, status = 200) =>
    vi.stubGlobal('fetch', vi.fn().mockResolvedValue(new Response(JSON.stringify(body), { status })))

  it('keeps copies of what it fetched and returns them when the server is unreachable', async () => {
    serve([{ title: 'A' }])
    await api.pages()
    expect(connection.online).toBe(true)
    down()
    await expect(api.pages()).resolves.toEqual([{ title: 'A' }])
    expect(connection.online).toBe(false)
    await expect(api.tasks()).rejects.toThrow("isn't saved on this device yet")
  })

  it('treats proxy errors (502–504) as unreachable', async () => {
    serve({ error: 'bad gateway' }, 502)
    await expect(api.pages()).rejects.toBeInstanceOf(OfflineError)
    expect(connection.online).toBe(false)
    serve([])
    await api.pages()
    expect(connection.online).toBe(true)
  })

  it('finds pages by any capitalization of the name they were opened by, or their title', async () => {
    const page = { title: 'Project Alpha', content: '- a\n', version: 'v1' }
    serve(page)
    await api.page('project alpha')
    down()
    await expect(api.page('PROJECT ALPHA')).resolves.toEqual(page)
    await expect(api.page('Project Alpha')).resolves.toEqual(page)
    await expect(api.page('Elsewhere')).rejects.toBeInstanceOf(OfflineError)
    await rememberPage({ ...page, content: '- b\n' } as PageData)
    await expect(api.page('project alpha')).resolves.toMatchObject({ content: '- b\n' })
  })

  const info = {
    date: '2026-12-24',
    timezone: 'Pacific/Auckland',
    version: 'v9',
    journals: [
      { date: '2026-12-24', title: '2026/12/24' },
      { date: '2026-12-25', title: '2026/12/25' },
    ],
  }

  it("offline, works out today's date in the server's time zone", async () => {
    // 11:30 UTC on the 24th is already the 25th in Auckland.
    vi.useFakeTimers({ now: Date.parse('2026-12-24T11:30:00Z'), toFake: ['Date'] })
    down()
    await expect(api.todayDate()).rejects.toBeInstanceOf(OfflineError) // never asked online
    serve(info)
    await expect(api.todayDate()).resolves.toEqual(info)
    down()
    await expect(api.todayDate()).resolves.toEqual({ ...info, date: '2026-12-25' })
    vi.useRealTimers()
  })

  it("offline, opens today's journal: the copy if it's from today, else an empty page to write in", async () => {
    vi.useFakeTimers({ now: Date.parse('2026-12-24T09:00:00Z'), toFake: ['Date'] })
    serve(info)
    await api.todayDate()
    serve({ title: '2026/12/24', journal_date: '2026-12-24', content: '- a\n' })
    await api.today()
    down()
    await expect(api.today()).resolves.toMatchObject({ title: '2026/12/24', content: '- a\n' })
    await expect(api.page('2026/12/24')).resolves.toMatchObject({ content: '- a\n' })

    // The next day (in Auckland): no copy, so a new page, based on the last known version.
    vi.setSystemTime(Date.parse('2026-12-24T12:00:00Z'))
    await expect(api.today()).resolves.toEqual({
      title: '2026/12/25',
      kind: 'journal',
      path: null,
      journal_date: '2026-12-25',
      color: null,
      aliases: [],
      task: null, blocks: 0,
      content: '',
      backlinks: [],
      version: 'v9',
    })
    // Past the days the server named titles for: nothing to offer.
    vi.setSystemTime(Date.parse('2027-02-01T12:00:00Z'))
    await expect(api.today()).rejects.toBeInstanceOf(OfflineError)
    vi.useRealTimers()
  })

  it("can't open today's journal offline without having talked to the server", async () => {
    down()
    await expect(api.today()).rejects.toBeInstanceOf(OfflineError)
  })

  it('brings copies up to date with saves made elsewhere (the outbox)', async () => {
    const r = { version: 'v2', content: '- b\n', path: 'pages/A.md', merged: false, conflict: false, task: null, color: null }
    await updateCopy('A', r) // no copy: nothing to update
    serve({ title: 'A', content: '- a\n', version: 'v1', path: null })
    await api.page('A')
    await updateCopy('a', r)
    down()
    await expect(api.page('A')).resolves.toMatchObject({ content: '- b\n', version: 'v2', path: 'pages/A.md' })
  })

  it('pings to learn whether the server is back', async () => {
    down()
    await api.ping()
    expect(connection.online).toBe(false)
    serve({ status: 'ok' })
    await api.ping()
    expect(connection.online).toBe(true)
  })

  it('finds no related pages while offline or on errors, without complaining', async () => {
    serve(['Christmas'])
    await expect(api.related('gifts & co')).resolves.toEqual(['Christmas'])
    expect(fetch).toHaveBeenCalledWith('/api/related?q=gifts%20%26%20co', expect.anything())
    serve({ error: 'oops' }, 500)
    await expect(api.related('gifts')).resolves.toEqual([])
    down()
    await expect(api.related('gifts')).resolves.toEqual([])
    // Known to be offline: doesn't even ask.
    await expect(api.related('gifts')).resolves.toEqual([])
    expect(fetch).toHaveBeenCalledOnce()
    connection.online = true
  })

  it('search by meaning needs the server; without it there are no AI features', async () => {
    down()
    await expect(api.similar('a & b')).rejects.toThrow("back online")
    expect(fetch).toHaveBeenCalledWith('/api/similar?q=a%20%26%20b', expect.anything())
    await expect(api.ai()).resolves.toEqual({ assistant: false, embeddings: false, fragments: false, ranking: false })
    connection.online = true
  })

  it('marks saves that cannot reach the server as offline', async () => {
    down()
    await expect(api.save('A', 'x', 'v1')).rejects.toThrow('Failed to fetch')
    expect(connection.online).toBe(false)
    serve({ error: 'gateway timeout' }, 504)
    await expect(api.save('A', 'x', 'v1')).rejects.toThrow('gateway timeout')
    expect(connection.online).toBe(false)
  })
})

describe('a device the server refuses (D-034)', () => {
  const respond = (body: string, status: number) =>
    vi.stubGlobal('fetch', vi.fn(async () => new Response(body, { status })))
  const denied = () => respond(JSON.stringify({ error: 'device not allowed', code: 'K7QM3P' }), 403)

  it('throws DeniedError, remembers the code and drops the offline copies', async () => {
    await remember('/api/pages', [{ title: 'Secret' }])
    denied()
    const err = await api.pages().catch((e: unknown) => e)
    expect(err).toBeInstanceOf(DeniedError)
    expect((err as DeniedError).code).toBe('K7QM3P')
    expect(connection.denied).toBe('K7QM3P')
    expect(connection.online).toBe(true)
    expect(await recall('/api/pages')).toBeUndefined()

    // Later refusals don't clear again; saves are refused the same way.
    await remember('/api/tasks', [])
    await expect(api.save('A', 'x', 'v1')).rejects.toBeInstanceOf(DeniedError)
    expect(await recall('/api/tasks')).toEqual([])
  })

  it('treats other 403s as ordinary errors', async () => {
    respond(JSON.stringify({ error: 'forbidden' }), 403)
    await expect(api.pages()).rejects.toThrow('/api/pages: HTTP 403')
    respond('not json', 403)
    await expect(api.save('A', 'x', 'v1')).rejects.toThrow('HTTP 403')
    respond(JSON.stringify({ error: 'device not allowed' }), 403)
    await expect(api.tasks()).rejects.toThrow('HTTP 403')
    expect(connection.denied).toBeNull()
  })
})

describe('a device without a token (D-034)', () => {
  const noToken = () => new Response(JSON.stringify({ error: 'no device token' }), { status: 401 })
  /** A server that answers `/api/device` with a cookie, which the browser keeps if `keeps`. */
  function server(keeps = true) {
    let cookie = false
    const fetch = vi.fn(async (url: string, _init?: RequestInit) => {
      const sent = cookie
      await new Promise((r) => setTimeout(r))
      if (url !== '/api/device') return sent ? new Response('[]') : noToken()
      cookie = keeps
      return new Response(null, { status: 204 })
    })
    vi.stubGlobal('fetch', fetch)
    return () => fetch.mock.calls.filter(([url]) => url === '/api/device')
  }

  it('asks for one, once for all requests, and sends them again', async () => {
    const asked = server()
    await expect(Promise.all([api.pages(), api.unwritten(), api.addWord('x')])).resolves.toEqual([[], [], []])
    expect(asked()).toEqual([
      ['/api/device', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: '{}' }],
    ])
    expect(connection.denied).toBeNull()
  })

  it('says so if the browser does not keep the cookie, without trying forever', async () => {
    const asked = server(false)
    await expect(api.pages()).rejects.toThrow("this browser doesn't keep Tome's cookie")
    await expect(api.addWord('x')).rejects.toThrow("this browser doesn't keep Tome's cookie")
    expect(asked()).toHaveLength(2)
  })

  it('leaves a 401 from something else alone', async () => {
    const fetch = vi.fn(async () => new Response('login', { status: 401 }))
    vi.stubGlobal('fetch', fetch)
    await expect(api.pages()).rejects.toThrow('/api/pages: HTTP 401')
    expect(fetch).toHaveBeenCalledTimes(1)
  })
})
