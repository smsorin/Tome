// The service worker: serves the app's files offline (O3) and sends waiting
// edits when the browser wakes it (D-049, lib/background.ts). It leaves /api
// requests alone; the app keeps its own copies (lib/offline.ts).
import { cleanupOutdatedCaches, createHandlerBoundToURL, precacheAndRoute, type PrecacheEntry } from 'workbox-precaching'
import { NavigationRoute, registerRoute } from 'workbox-routing'
import { sendWaiting, SYNC_TAG } from './lib/background'

// The parts used here: TypeScript's worker types clash with the DOM's.
type WakeEvent = Event & { tag: string; waitUntil(work: Promise<unknown>): void }
declare const self: {
  __WB_MANIFEST: (string | PrecacheEntry)[]
  skipWaiting(): Promise<void>
  clients: { matchAll(options: { type: 'window' }): Promise<{ visibilityState: string }[]> }
  addEventListener(type: 'message', listener: (event: MessageEvent) => void): void
  addEventListener(type: 'sync' | 'periodicsync', listener: (event: WakeEvent) => void): void
}

precacheAndRoute(self.__WB_MANIFEST)
cleanupOutdatedCaches()
registerRoute(new NavigationRoute(createHandlerBoundToURL('/index.html'), { denylist: [/^\/api\//] }))

// A new version waits until the user clicks "Reload" (lib/update.svelte.ts).
self.addEventListener('message', (event) => {
  if (event.data?.type === 'SKIP_WAITING') void self.skipWaiting()
})

const appShown = async () => (await self.clients.matchAll({ type: 'window' })).some((c) => c.visibilityState === 'visible')
const wake = (event: WakeEvent) => {
  if (event.tag === SYNC_TAG) event.waitUntil(sendWaiting(appShown))
}
self.addEventListener('sync', wake)
self.addEventListener('periodicsync', wake)
