import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { api, type SaveResult } from './api'
import { connection } from './connection.svelte'
import * as outbox from './outbox.svelte'
import { takeReceipt, type Receipt } from './outbox-store'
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

vi.mock('./outbox-store', () => ({
  takeReceipt: vi.fn(async () => undefined),
  locked: (_: string, work: () => Promise<unknown>) => work(),
}))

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
    expect(save).toHaveBeenCalledExactlyOnceWith('A', 'c1', 'v1', false, undefined)
    expect(saved).toHaveBeenCalledWith(result())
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
    expect(save).toHaveBeenCalledWith('A', 'c1', 'v1', true, undefined)
    expect(saver.merged).toBe(true)
    expect(saver.conflict).toBe(true)
  })

  it('sends edits made during a save next, as an edit of what was sent, if the server merged', async () => {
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
    expect(saved.mock.calls[0]).toEqual([result({ content: 'c1+theirs', merged: true })])
    expect(save.mock.calls[1]).toEqual(['A', 'c2', 'v2', false, 'c1'])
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
    expect(save.mock.calls[1]).toEqual(['A', 'c2', 'v2', false, undefined])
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
    expect(outbox.queue).toHaveBeenCalledWith('A', 'c1', 'v1', undefined, undefined)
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
    // Of the same lineage as the first.
    expect(outbox.queue).toHaveBeenLastCalledWith('A', 'c2', 'v1', await vi.mocked(outbox.queue).mock.results[0].value, undefined)
    expect(saver.status).toBe('queued')

    // Back online.
    connection.online = true
    save.mockResolvedValue(result({ content: 'c2', version: 'v5' }))
    saver.retry()
    await settle()
    expect(save).toHaveBeenLastCalledWith('A', 'c2', 'v1', false, undefined)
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

  describe('when the service worker sent a save in the background', () => {
    const receipt = (content: string, over: Partial<SaveResult> = {}): Receipt => ({ title: 'A', content, at: 1, lineage: 1, result: result({ content, ...over }), reported: false })
    /** A saver with 'c1' waiting, from offline. */
    async function waiting() {
      let text = 'c1'
      connection.online = false
      const s = setup(() => text)
      s.saver.change()
      await s.saver.flush()
      expect(s.saver.status).toBe('queued')
      expect(s.saver.clean).toBe(false)
      return { ...s, edit: (t: string) => ((text = t), s.saver.change()) }
    }

    it('takes its result instead of sending again', async () => {
      const save = vi.spyOn(api, 'save')
      const { saver, saved } = await waiting()
      vi.mocked(takeReceipt).mockResolvedValueOnce(receipt('c1'))
      connection.online = true
      await saver.retry()
      expect(save).not.toHaveBeenCalled()
      expect(saver.status).toBe('saved')
      expect(saver.version).toBe('v2')
      expect(saver.clean).toBe(true)
      expect(saved).toHaveBeenCalledWith(result())
    })

    it('sends later edits from the version it saved, not from the old one', async () => {
      const save = vi.spyOn(api, 'save').mockResolvedValue(result({ version: 'v3', content: 'c2' }))
      const { saver, edit } = await waiting()
      vi.mocked(takeReceipt).mockResolvedValueOnce(receipt('c1'))
      connection.online = true
      edit('c2')
      await saver.flush()
      expect(save.mock.calls).toEqual([['A', 'c2', 'v2', false, undefined]])
      // The entry in the outbox has the new base too.
      expect(vi.mocked(outbox.queue).mock.lastCall!.slice(0, 3)).toEqual(['A', 'c2', 'v2'])
      expect(saver.version).toBe('v3')
    })

    it('sends later edits as edits of what it sent, if that was merged', async () => {
      const save = vi.spyOn(api, 'save').mockResolvedValue(result({ version: 'v3' }))
      const { saver, edit } = await waiting()
      vi.mocked(takeReceipt).mockResolvedValueOnce({ ...receipt('c1'), result: result({ content: 'c1+theirs', merged: true }) })
      connection.online = true
      edit('c2')
      await saver.flush()
      expect(save.mock.calls).toEqual([['A', 'c2', 'v2', false, 'c1']])
    })
  })

  describe('holding a merged result back', () => {
    const marked = '<<<<<<< your edit\na:: 1\n=======\na:: 2\n>>>>>>> saved version\n'

    it('goes on from what was sent until it is shown, and then from the result', async () => {
      const save = vi.spyOn(api, 'save').mockResolvedValue(result({ content: 'c1+theirs', merged: true, conflict: true }))
      let text = 'c1'
      const { saver } = setup(() => text)
      saver.change()
      await saver.flush()
      expect(saver.held?.content).toBe('c1+theirs')

      // The outbox has what it's an edit of too. What isn't shown yet is still reported.
      save.mockResolvedValue(result({ version: 'v3', content: 'c2+theirs' }))
      text = 'c2'
      saver.change()
      await saver.flush()
      expect(save).toHaveBeenLastCalledWith('A', 'c2', 'v2', false, 'c1')
      expect(vi.mocked(outbox.queue).mock.lastCall).toEqual(['A', 'c2', 'v2', undefined, 'c1'])
      expect(saver.held?.content).toBe('c2+theirs')
      expect([saver.merged, saver.conflict]).toEqual([true, true])

      saver.shown()
      expect(saver.held).toBeNull()
      text = 'c3'
      saver.change()
      await saver.flush()
      expect(save).toHaveBeenLastCalledWith('A', 'c3', 'v3', false, undefined)
      expect(saver.conflict).toBe(false)
    })

    it('sends nothing more while typing if it has conflict markers', async () => {
      const save = vi.spyOn(api, 'save').mockResolvedValue(result({ content: marked, merged: true, conflict: true }))
      let typing = true
      const saver = new Saver({ title: 'A', version: 'v1', content: () => 'c1', saved: () => {}, typing: () => typing })
      saver.change()
      await saver.flush()
      saver.change()
      await saver.flush()
      expect(save).toHaveBeenCalledTimes(1)
      expect(outbox.queue).toHaveBeenCalledTimes(2)
      expect(saver.status).toBe('queued')
      typing = false
      await saver.retry()
      expect(save).toHaveBeenCalledTimes(2)
    })
  })

  it('asks for a background sync when saving while hidden', async () => {
    const register = vi.fn(async () => {})
    vi.stubGlobal('navigator', { serviceWorker: { ready: Promise.resolve({ sync: { register } }) } })
    const hidden = vi.spyOn(document, 'visibilityState', 'get').mockReturnValue('hidden')
    vi.spyOn(api, 'save').mockResolvedValue(result())
    const { saver } = setup()
    saver.change()
    await saver.flush()
    await settle()
    expect(register).toHaveBeenCalledTimes(1)
    hidden.mockReturnValue('visible')
    saver.change()
    await saver.flush()
    await settle()
    expect(register).toHaveBeenCalledTimes(1)
    vi.unstubAllGlobals()
  })
})
