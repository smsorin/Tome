import { expect, it, vi } from 'vitest'
import { sendWaiting } from './lib/background'

vi.mock('workbox-precaching', () => ({ precacheAndRoute: vi.fn(), cleanupOutdatedCaches: vi.fn(), createHandlerBoundToURL: vi.fn() }))
vi.mock('workbox-routing', () => ({ NavigationRoute: vi.fn(), registerRoute: vi.fn() }))
vi.mock('./lib/background', () => ({ SYNC_TAG: 'tracker-outbox', sendWaiting: vi.fn(async () => {}) }))

it('sends waiting edits when woken, and updates only when told to', async () => {
  // jsdom's window stands in for the worker's global scope.
  const skipWaiting = vi.fn(async () => {})
  const matchAll = vi.fn(async () => [{ visibilityState: 'hidden' }])
  Object.assign(self, { skipWaiting, clients: { matchAll } })
  await import('./sw')

  const waitUntil = vi.fn()
  const wake = (type: string, tag: string) => self.dispatchEvent(Object.assign(new Event(type), { tag, waitUntil }))
  wake('sync', 'something else')
  expect(waitUntil).not.toHaveBeenCalled()
  wake('sync', 'tracker-outbox')
  wake('periodicsync', 'tracker-outbox')
  expect(waitUntil).toHaveBeenCalledTimes(2)

  // An app in the background doesn't count as shown.
  const shown = vi.mocked(sendWaiting).mock.calls[0][0]
  expect(await shown()).toBe(false)
  matchAll.mockResolvedValue([{ visibilityState: 'hidden' }, { visibilityState: 'visible' }])
  expect(await shown()).toBe(true)

  self.dispatchEvent(new MessageEvent('message', { data: { type: 'other' } }))
  expect(skipWaiting).not.toHaveBeenCalled()
  self.dispatchEvent(new MessageEvent('message', { data: { type: 'SKIP_WAITING' } }))
  expect(skipWaiting).toHaveBeenCalled()
})
