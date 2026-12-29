// Background sync (D-049): Chrome wakes the service worker to send edits
// waiting in the outbox, even when the app is closed. The app asks for it
// when it goes to the background; while it's shown, it sends them itself.
// Browsers without these APIs (Safari, Firefox) sync when the app is shown.
import type { SaveResult } from './bindings/SaveResult'
import type { PageData } from './bindings/PageData'
import { pagePath, rememberPage, UNREACHABLE, updateCopy } from './offline'
import { acknowledge, allPending, locked, pendingFor, putReceipt } from './outbox-store'

export const SYNC_TAG = 'tracker-outbox'
/** How long to wait for the server: without the VPN on, there may be no answer at all. */
export const TIMEOUT_MS = 10_000
/** The shortest time between periodic syncs. Chrome picks the actual one, and allows no less than this. */
export const PERIOD_MS = 12 * 60 * 60 * 1000

// Not in TypeScript's DOM types.
type SyncRegistration = {
  sync?: { register(tag: string): Promise<void> }
  periodicSync?: { register(tag: string, options: { minInterval: number }): Promise<void>; getTags(): Promise<string[]> }
}
const registration = async () => (await navigator.serviceWorker?.ready) as SyncRegistration | undefined

/** Asks the browser to wake the worker once there's a connection. */
export async function requestSync(): Promise<void> {
  try {
    await (await registration())?.sync?.register(SYNC_TAG)
  } catch {
    // Not allowed (e.g. switched off in Chrome): the app syncs when it's next shown.
  }
}

/** Asks for a regular wake-up too, for when the server couldn't be reached. Installed apps only. */
export async function requestPeriodicSync(): Promise<void> {
  try {
    const periodic = (await registration())?.periodicSync
    if (periodic && !(await periodic.getTags()).includes(SYNC_TAG)) await periodic.register(SYNC_TAG, { minInterval: PERIOD_MS })
  } catch {
    // As above.
  }
}

/**
 * In the worker: sends what's waiting. Rejects if the server can't be
 * reached, so that the browser tries again later. Edits the server refuses
 * stay in the outbox; the app reports them when it's opened. Stops when the
 * app is `shown`.
 */
export async function sendWaiting(shown: () => Promise<boolean>): Promise<void> {
  for (const { title } of await allPending()) {
    if (await shown()) return
    if (!(await locked(title, () => send(title), TIMEOUT_MS))) return
  }
}

const request = (path: string, init: RequestInit = {}) =>
  fetch(path, {
    ...init,
    headers: { Accept: 'application/json', 'Content-Type': 'application/json' },
    signal: AbortSignal.timeout(TIMEOUT_MS),
  })

/** Sends the page's entry. False if this device isn't approved or has no token (D-034): the rest would be refused too. */
async function send(title: string): Promise<boolean> {
  const e = await pendingFor(title) // the app may have sent it meanwhile
  if (!e) return true
  const resp = await request(pagePath(e.title), {
    method: 'PUT',
    body: JSON.stringify({ content: e.content, base_version: e.base, base_content: e.baseContent }),
  })
  if (UNREACHABLE.has(resp.status)) throw new Error(`can't reach the server: HTTP ${resp.status}`)
  if (!resp.ok) return resp.status !== 403 && resp.status !== 401
  const result = (await resp.json()) as SaveResult
  // The receipt first: if the worker is stopped in between, the entry is sent
  // again, which changes nothing.
  await putReceipt({ title: e.title, content: e.content, at: e.at, lineage: e.lineage, result, reported: false })
  await acknowledge(e, result)
  // The copy for reading offline: without it, the edit would seem lost there.
  if (!(await updateCopy(e.title, result))) await fetchCopy(result.renamed_to ?? e.title)
  return true
}

/** Best effort: the edit itself is on the server already. */
async function fetchCopy(title: string): Promise<void> {
  try {
    const resp = await request(pagePath(title))
    if (resp.ok) await rememberPage((await resp.json()) as PageData)
  } catch {
    // The app fetches it when it's next opened with a connection.
  }
}
