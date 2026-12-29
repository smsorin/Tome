import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { mockFetch } from '../test/fetch'
import { PERIOD_MS, requestPeriodicSync, requestSync, sendWaiting, SYNC_TAG } from './background'
import { recall, remember } from './offline'
import { pendingFor, queue } from './outbox.svelte'
import { acknowledge, allPending, locked, newConflicts, putReceipt, RECEIPT_DAYS, takeReceipt } from './outbox-store'

afterEach(() => vi.unstubAllGlobals())

const closed = async () => false
const saved = (content: string, over = {}) => ({ version: 'v2', content, path: 'pages/A.md', merged: false, conflict: false, task: null, color: null, ...over })
const accept = (body: unknown) => saved((body as { content: string }).content)
const urls = (fetch: ReturnType<typeof mockFetch>) => fetch.mock.calls.map(([url, init]) => `${init?.method ?? 'GET'} ${url}`)

describe('sendWaiting', () => {
  it('sends what waits, leaves a receipt, and updates the copies for reading offline', async () => {
    await remember('/api/pages/a', { title: 'A', content: 'old', version: 'v1' })
    const at = await queue('A', 'a1', 'v1')
    await queue('B', 'b1', 'v1')
    const fetch = mockFetch({
      'PUT /api/pages/A': accept,
      'PUT /api/pages/B': accept,
      '/api/pages/B': { title: 'B', content: 'b1', version: 'v2' },
    })
    await sendWaiting(closed)
    // B had no copy: it's fetched.
    expect(urls(fetch)).toEqual(['PUT /api/pages/A', 'PUT /api/pages/B', 'GET /api/pages/B'])
    expect(JSON.parse(fetch.mock.calls[0][1]!.body as string)).toEqual({ content: 'a1', base_version: 'v1' })
    expect(await allPending()).toEqual([])
    expect(await recall('/api/pages/a')).toMatchObject({ content: 'a1', version: 'v2' })
    expect(await recall('/api/pages/b')).toMatchObject({ content: 'b1' })

    expect(await takeReceipt('a', at + 100)).toBeUndefined() // another editor's
    expect(await takeReceipt('a', at)).toMatchObject({ content: 'a1', result: { version: 'v2' } })
    expect(await takeReceipt('a', at)).toBeUndefined() // taken
  })

  it('uses no network when nothing waits, or while the app is shown', async () => {
    const fetch = mockFetch({})
    await sendWaiting(closed)
    await queue('A', 'a', 'v1')
    await sendWaiting(async () => true)
    expect(fetch).not.toHaveBeenCalled()
    expect(await pendingFor('A')).toBeDefined()
  })

  it('fails when the server is unreachable, so that the browser tries again', async () => {
    await queue('A', 'a', 'v1')
    await queue('B', 'b', 'v1')
    const fetch = mockFetch({ 'PUT /api/pages/A': 502 })
    await expect(sendWaiting(closed)).rejects.toThrow('HTTP 502')
    expect(fetch).toHaveBeenCalledTimes(1)
    vi.stubGlobal('fetch', vi.fn().mockRejectedValue(new TypeError('Failed to fetch')))
    await expect(sendWaiting(closed)).rejects.toThrow('Failed to fetch')
    expect(await allPending()).toHaveLength(2)
  })

  it('keeps what the server refuses, and goes on; stops if the device is not approved', async () => {
    await queue('A', 'a', 'gone')
    await queue('B', 'b', 'v1')
    let fetch = mockFetch({ 'PUT /api/pages/A': 403 })
    await sendWaiting(closed)
    expect(fetch).toHaveBeenCalledTimes(1)
    fetch = mockFetch({ 'PUT /api/pages/A': 401 }) // no token
    await sendWaiting(closed)
    expect(fetch).toHaveBeenCalledTimes(1)
    expect(await allPending()).toHaveLength(2)
    fetch = mockFetch({ 'PUT /api/pages/A': 409, 'PUT /api/pages/B': accept, '/api/pages/B': 500 })
    await sendWaiting(closed)
    expect((await allPending()).map((p) => p.title)).toEqual(['A'])
    expect(await recall('/api/pages/b')).toBeUndefined()
  })

  it('survives losing the connection right after a save', async () => {
    await queue('A', 'a', 'v1')
    vi.stubGlobal('fetch', vi.fn().mockResolvedValueOnce(new Response(JSON.stringify(saved('a')))).mockRejectedValue(new TypeError('Failed to fetch')))
    await sendWaiting(closed)
    expect(await allPending()).toEqual([])
  })

  it('skips a page the app sent meanwhile', async () => {
    const at = await queue('A', 'a', 'v1')
    const fetch = mockFetch({})
    await sendWaiting(async () => {
      await acknowledge({ title: 'A', at })
      return false
    })
    expect(fetch).not.toHaveBeenCalled()
  })

  it('bases an edit made while it was sending on what it sent, if it is from the same editor', async () => {
    const first = await queue('A', 'a', 'v1')
    /** Answers a save with `result`, after another edit was queued. */
    const wait = (result: object, lineage?: number) =>
      vi.stubGlobal('fetch', async (_: string, init?: RequestInit) => {
        if (init?.method !== 'PUT') return new Response('', { status: 500 })
        await queue('A', 'a b', 'v1', lineage)
        return new Response(JSON.stringify(result))
      })
    wait(saved('a'), first)
    await sendWaiting(closed)
    expect(await pendingFor('A')).toMatchObject({ content: 'a b', base: 'v2', lineage: first })

    // If the server merged, the edit started from what was sent, not from the file.
    await acknowledge((await pendingFor('A'))!)
    wait(saved('a+theirs', { merged: true }), await queue('A', 'a', 'v1'))
    await sendWaiting(closed)
    expect(await pendingFor('A')).toMatchObject({ content: 'a b', base: 'v2', baseContent: 'a' })
    const put = vi.fn(async () => new Response(JSON.stringify(saved('a b+theirs'))))
    vi.stubGlobal('fetch', put)
    await sendWaiting(closed)
    expect(JSON.parse((put.mock.calls[0] as unknown as [string, RequestInit])[1].body as string)).toEqual({
      content: 'a b',
      base_version: 'v2',
      base_content: 'a',
    })

    // Renamed meanwhile: the rest goes to the new name.
    wait(saved('a', { renamed_to: 'B' }), await queue('A', 'a', 'v1'))
    await sendWaiting(closed)
    expect(await pendingFor('A')).toBeUndefined()
    expect(await pendingFor('B')).toMatchObject({ title: 'B', content: 'a b', base: 'v2' })
    await acknowledge((await pendingFor('B'))!)

    // Not if it's from another editor.
    await queue('A', 'a', 'v1')
    wait(saved('a'))
    await sendWaiting(closed)
    expect(await pendingFor('A')).toMatchObject({ content: 'a b', base: 'v1' })
  })
})

describe('receipts', () => {
  it('report a conflict once, except on open pages, and are dropped after a while', async () => {
    const receipt = (title: string, conflict: boolean, at = Date.now()) =>
      putReceipt({ title, content: 'x', at, lineage: 1, result: saved('x', { conflict }), reported: false })
    await receipt('Conflicted', true)
    await receipt('Open', true)
    await receipt('Fine', false)
    await receipt('Old', true, Date.now() - (RECEIPT_DAYS + 1) * 86_400_000)
    expect(await newConflicts((id) => id === 'open')).toEqual(['Conflicted'])
    expect(await newConflicts((id) => id === 'open')).toEqual([])
    expect(await takeReceipt('Old', 1)).toBeUndefined()
    expect(await takeReceipt('Open', 1)).toBeDefined()
  })
})

describe('locked', () => {
  it('uses a lock per page where there are locks, and can give up waiting', async () => {
    expect(await locked('A', async () => 1)).toBe(1) // jsdom has none
    const request = vi.fn((_name: string, _options: LockOptions, work: () => unknown) => work())
    vi.stubGlobal('navigator', { locks: { request } })
    expect(await locked('Plan', async () => 2)).toBe(2)
    expect(request.mock.lastCall!.slice(0, 2)).toEqual(['tracker-save:plan', { signal: undefined }])
    await locked('Plan', async () => 3, 1000)
    expect(request.mock.lastCall![1].signal).toBeInstanceOf(AbortSignal)
  })
})

describe('asking the browser to wake the worker', () => {
  const sync = { register: vi.fn(async () => {}) }
  const periodicSync = { register: vi.fn(async () => {}), getTags: vi.fn(async () => [] as string[]) }
  const worker = (registration: object) => vi.stubGlobal('navigator', { serviceWorker: { ready: Promise.resolve(registration) } })
  beforeEach(() => vi.clearAllMocks())

  it('registers once for the regular one', async () => {
    worker({ sync, periodicSync })
    await requestSync()
    expect(sync.register).toHaveBeenCalledWith(SYNC_TAG)
    await requestPeriodicSync()
    expect(periodicSync.register).toHaveBeenCalledWith(SYNC_TAG, { minInterval: PERIOD_MS })
    periodicSync.getTags.mockResolvedValueOnce([SYNC_TAG])
    await requestPeriodicSync()
    expect(periodicSync.register).toHaveBeenCalledTimes(1)
  })

  it("does without where it's missing or not allowed", async () => {
    for (const setup of [() => vi.stubGlobal('navigator', {}), () => worker({})]) {
      setup()
      await requestSync()
      await requestPeriodicSync()
    }
    worker({ sync, periodicSync })
    sync.register.mockRejectedValueOnce(new Error('denied'))
    periodicSync.register.mockRejectedValueOnce(new Error('denied'))
    await requestSync()
    await requestPeriodicSync()
  })
})
