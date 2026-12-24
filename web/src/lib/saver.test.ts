import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { api, type SaveResult } from './api'
import { connection } from './connection.svelte'
import * as outbox from './outbox.svelte'
import { Saver } from './saver.svelte'

// An in-memory outbox: IndexedDB doesn't run under fake timers. The real one
// is tested in outbox.test.ts.
vi.mock('./outbox.svelte', () => {
  let n = 0
  return {
    queue: vi.fn(async () => ++n),
    done: vi.fn(async () => {}),
    openPages: new Set<string>(),
    resetOutbox: () => {}, // used by test-setup.ts
  }
})

/** Lets pending promises (the outbox write before each request) settle. */
const settle = () => vi.advanceTimersByTimeAsync(0)

const result = (over: Partial<SaveResult> = {}): SaveResult => ({
  version: 'v2',
  content: 'c1',
  path: 'pages/A.md',
  merged: false,
  conflict: false,
  task: null,
  color: null,
  ...over,
})

beforeEach(() => vi.useFakeTimers())
afterEach(() => {
  vi.useRealTimers()
  vi.restoreAllMocks()
  vi.mocked(outbox.queue).mockClear()
  vi.mocked(outbox.done).mockClear()
  outbox.openPages.clear()
  connection.online = true
})

function setup(content = () => 'c1') {
  const saved = vi.fn()
  const saver = new Saver({ title: 'A', version: 'v1', content, saved })
  return { saver, saved }
}

describe('Saver', () => {
  it('saves a second after the last change, with the base version', async () => {
    const save = vi.spyOn(api, 'save').mockResolvedValue(result())
    const { saver, saved } = setup()
    expect(saver.status).toBe('idle')
    saver.change()
    await vi.advanceTimersByTimeAsync(500)
    saver.change()
    expect(saver.status).toBe('dirty')
    await vi.advanceTimersByTimeAsync(999)
    expect(save).not.toHaveBeenCalled()
    await vi.advanceTimersByTimeAsync(1)
    expect(save).toHaveBeenCalledExactlyOnceWith('A', 'c1', 'v1', false)
    expect(saved).toHaveBeenCalledWith(result(), 'c1', true)
    expect(saver.status).toBe('saved')
    expect(saver.version).toBe('v2')
    expect(saver.merged).toBe(false)
  })

  it('does nothing without changes, and flushes immediately on demand', async () => {
    const save = vi.spyOn(api, 'save').mockResolvedValue(result({ merged: true, conflict: true }))
    const { saver } = setup()
    await saver.flush()
    expect(save).not.toHaveBeenCalled()
    saver.change()
    await saver.flush(true)
    expect(save).toHaveBeenCalledWith('A', 'c1', 'v1', true)
    expect(saver.merged).toBe(true)
    expect(saver.conflict).toBe(true)
  })

  it('sends edits made during a save next, keeping the old base if the server merged', async () => {
    let resolve!: (r: SaveResult) => void
    const save = vi
      .spyOn(api, 'save')
      .mockImplementationOnce(() => new Promise((r) => (resolve = r)))
      .mockResolvedValueOnce(result({ version: 'v3', content: 'c2+theirs' }))
    let text = 'c1'
    const { saver, saved } = setup(() => text)
    saver.change()
    const first = saver.flush()
    expect(saver.status).toBe('saving')
    text = 'c2'
    saver.change()
    expect(saver.status).toBe('saving')
    // A second flush waits for the request in flight.
    const second = saver.flush()
    await settle()
    resolve(result({ content: 'c1+theirs', merged: true }))
    await first
    await second
    expect(saved.mock.calls[0]).toEqual([result({ content: 'c1+theirs', merged: true }), 'c1', false])
    expect(save.mock.calls[1]).toEqual(['A', 'c2', 'v1', false])
    expect(saver.version).toBe('v3')
    expect(saver.status).toBe('saved')
  })

  it('keeps the new base when the server took the content as sent', async () => {
    let resolve!: (r: SaveResult) => void
    const save = vi
      .spyOn(api, 'save')
      .mockImplementationOnce(() => new Promise((r) => (resolve = r)))
      .mockResolvedValueOnce(result({ version: 'v3', content: 'c2' }))
    let text = 'c1'
    const { saver } = setup(() => text)
    saver.change()
    const first = saver.flush()
    text = 'c2'
    saver.change()
    await settle()
    resolve(result())
    await first
    expect(save.mock.calls[1]).toEqual(['A', 'c2', 'v2', false])
  })

  it('reports errors and retries on the next flush', async () => {
    vi.spyOn(api, 'save').mockRejectedValueOnce(new Error('offline')).mockRejectedValueOnce('weird').mockResolvedValueOnce(result())
    const { saver } = setup()
    saver.change()
    await saver.flush()
    expect(saver.status).toBe('error')
    expect(saver.error).toBe('offline')
    await saver.flush()
    expect(saver.error).toBe('weird')
    await saver.flush()
    expect(saver.status).toBe('saved')
    expect(saver.error).toBeNull()
  })

  it('keeps every save in the outbox first, and acknowledges it once sent', async () => {
    vi.spyOn(api, 'save').mockResolvedValue(result())
    const { saver } = setup()
    expect(outbox.openPages.has('a')).toBe(true)
    saver.change()
    await saver.flush()
    expect(outbox.queue).toHaveBeenCalledWith('A', 'c1', 'v1')
    const at = await vi.mocked(outbox.queue).mock.results[0].value
    expect(outbox.done).toHaveBeenCalledWith('A', at)
    saver.dispose()
    expect(outbox.openPages.has('a')).toBe(false)
  })

  it('offline, leaves saves queued in the outbox, and sends them on retry', async () => {
    const save = vi.spyOn(api, 'save').mockImplementation(async () => {
      connection.online = false
      throw new TypeError('Failed to fetch')
    })
    let text = 'c1'
    const { saver } = setup(() => text)
    saver.retry() // nothing queued: nothing to do
    saver.change()
    await saver.flush()
    expect(saver.status).toBe('queued')
    expect(saver.error).toBeNull()
    expect(outbox.done).not.toHaveBeenCalled()

    // Known to be offline: no request at all, just the outbox.
    text = 'c2'
    saver.change()
    await saver.flush()
    expect(save).toHaveBeenCalledTimes(1)
    expect(outbox.queue).toHaveBeenLastCalledWith('A', 'c2', 'v1')
    expect(saver.status).toBe('queued')

    // Back online.
    connection.online = true
    save.mockResolvedValue(result({ content: 'c2', version: 'v5' }))
    saver.retry()
    await settle()
    expect(save).toHaveBeenLastCalledWith('A', 'c2', 'v1', false)
    expect(saver.status).toBe('saved')
    expect(saver.version).toBe('v5')
  })

  it('reports when the device cannot keep the save, and sends nothing', async () => {
    const save = vi.spyOn(api, 'save')
    vi.mocked(outbox.queue).mockRejectedValueOnce(new Error('QuotaExceededError')).mockRejectedValueOnce('odd')
    const { saver } = setup()
    saver.change()
    await saver.flush()
    expect(saver.status).toBe('error')
    expect(saver.error).toBe("can't keep it on this device (QuotaExceededError)")
    await saver.flush()
    expect(saver.error).toBe("can't keep it on this device (odd)")
    expect(save).not.toHaveBeenCalled()
  })
})
