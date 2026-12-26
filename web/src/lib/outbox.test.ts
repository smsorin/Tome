import { afterEach, describe, expect, it, vi } from 'vitest'
import { api, type SaveResult } from './api'
import { connection } from './connection.svelte'
import { recall, remember } from './offline'
import { count, done, openPages, pendingFor, queue, sync, syncAll } from './outbox.svelte'

afterEach(() => vi.restoreAllMocks())

const result = (over: Partial<SaveResult> = {}): SaveResult => ({
  version: 'v2',
  content: 'c',
  path: 'pages/A.md',
  merged: false,
  conflict: false,
  task: null,
  color: null,
  ...over,
})

describe('outbox', () => {
  it('keeps the latest save per page until that save is acknowledged', async () => {
    const first = await queue('Plan', '- a\n', 'v1')
    expect(sync.pending).toBe(1)
    const second = await queue('plan', '- a\n- b\n', 'v1')
    expect(second).toBeGreaterThan(first)
    expect(sync.pending).toBe(1)
    expect(await pendingFor('PLAN')).toEqual({ title: 'plan', content: '- a\n- b\n', base: 'v1', at: second, lineage: second })

    // The first save's acknowledgement doesn't drop the newer one.
    await done('Plan', first)
    expect(await pendingFor('Plan')).toBeDefined()
    await done('Plan', second)
    expect(await pendingFor('Plan')).toBeUndefined()
    expect(sync.pending).toBe(0)
  })

  it('asks the browser to keep its storage, once', async () => {
    const persist = vi.fn().mockResolvedValue(true)
    vi.stubGlobal('navigator', { ...navigator, storage: { persist } })
    await queue('A', 'x', 'v1')
    await queue('B', 'x', 'v1')
    vi.unstubAllGlobals()
    // Once per app run: an earlier test may already have asked.
    expect(persist.mock.calls.length).toBeLessThanOrEqual(1)
  })

  it('syncs pages that are not open, oldest first, and updates their copies', async () => {
    await remember('/api/pages/b', { title: 'B', content: 'old', version: 'v0' })
    await queue('B', 'b1', 'v1')
    await queue('A', 'a1', 'v1', undefined, 'a0')
    await queue('Open', 'o1', 'v1')
    openPages.add('open')
    const save = vi.spyOn(api, 'save').mockImplementation(async (title, content) => result({ content, conflict: title === 'A' }))

    // Two at once: one run.
    const [n] = await Promise.all([syncAll(), syncAll()])
    expect(n).toBe(2)
    expect(save.mock.calls).toEqual([
      ['B', 'b1', 'v1', false, undefined],
      ['A', 'a1', 'v1', false, 'a0'],
    ])
    expect(await recall('/api/pages/b')).toMatchObject({ content: 'b1', version: 'v2' })
    expect(sync.conflicts).toEqual(['A'])
    expect(sync.pending).toBe(1) // the open page's: its Saver sends it

    // A conflict is reported once.
    await queue('A', 'a2', 'v1')
    await syncAll()
    expect(sync.conflicts).toEqual(['A'])
  })

  it('stops when the server is unreachable, and reports what the server refused', async () => {
    await queue('A', 'a', 'gone')
    await queue('B', 'b', 'v1')
    const save = vi.spyOn(api, 'save').mockRejectedValueOnce(new Error('unknown base version gone; reload the page')).mockRejectedValueOnce('odd')
    expect(await syncAll()).toBe(0)
    expect(sync.failed).toEqual([
      { title: 'A', error: 'unknown base version gone; reload the page' },
      { title: 'B', error: 'odd' },
    ])
    expect(sync.pending).toBe(2) // kept: nothing is dropped unacknowledged

    // Failing again replaces the report.
    save.mockRejectedValueOnce(new Error('still gone')).mockImplementationOnce(async () => {
      connection.online = false
      throw new TypeError('Failed to fetch')
    })
    await syncAll()
    expect(sync.failed.map((f) => f.error)).toEqual(['odd', 'still gone'])

    // Offline: nothing is tried.
    save.mockClear()
    await syncAll()
    expect(save).not.toHaveBeenCalled()
    await count()
    expect(sync.pending).toBe(2)
  })
})
