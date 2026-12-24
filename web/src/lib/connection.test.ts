import { afterEach, describe, expect, it, vi } from 'vitest'
import { connection, retryWhileOffline } from './connection.svelte'

afterEach(() => vi.useRealTimers())

describe('retryWhileOffline', () => {
  it('pings while offline: on a timer, when the browser is back online, and when the app is shown', async () => {
    vi.useFakeTimers()
    const ping = vi.fn().mockRejectedValue(new Error('still down'))
    const stop = retryWhileOffline(ping, 1000)

    vi.advanceTimersByTime(1000)
    expect(ping).not.toHaveBeenCalled() // online: nothing to do

    connection.online = false
    vi.advanceTimersByTime(1000)
    expect(ping).toHaveBeenCalledTimes(1)
    window.dispatchEvent(new Event('online'))
    expect(ping).toHaveBeenCalledTimes(2)
    document.dispatchEvent(new Event('visibilitychange'))
    expect(ping).toHaveBeenCalledTimes(3)

    stop()
    vi.advanceTimersByTime(5000)
    window.dispatchEvent(new Event('online'))
    expect(ping).toHaveBeenCalledTimes(3)
  })

  it('checks again after coming back online, for requests that were still failing then', () => {
    vi.useFakeTimers()
    const ping = vi.fn().mockResolvedValue(undefined)
    const stop = retryWhileOffline(ping)
    // The browser is back online before the app noticed it was offline.
    window.dispatchEvent(new Event('online'))
    expect(ping).not.toHaveBeenCalled()
    connection.online = false
    vi.advanceTimersByTime(1000)
    expect(ping).toHaveBeenCalledTimes(1)
    stop()
  })

  it("doesn't ping while the app is hidden", () => {
    vi.useFakeTimers()
    const ping = vi.fn().mockResolvedValue(undefined)
    const stop = retryWhileOffline(ping, 1000)
    connection.online = false
    const hidden = vi.spyOn(document, 'visibilityState', 'get').mockReturnValue('hidden')
    vi.advanceTimersByTime(3000)
    expect(ping).not.toHaveBeenCalled()
    hidden.mockRestore()
    stop()
  })
})
