// Copies of API responses kept on this device (IndexedDB), so pages that
// were viewed stay readable offline (O4). Not a mirror of the graph: only
// what was fetched, pruned to the most recently stored entries.
// Also used by the service worker, so no Svelte here.
import { clear, createStore, del, delMany, entries, get, set, type UseStore } from 'idb-keyval'
import type { PageData } from './bindings/PageData'
import type { SaveResult } from './bindings/SaveResult'

type Entry = { data: unknown; at: number }

/** Entries kept by `prune` (pages, the page list, tasks…). */
export const MAX_ENTRIES = 500

let store: UseStore | null = null
// Names stored in browsers keep the project's former name (D-067).
const db = () => (store ??= createStore('tracker', 'api'))

/** Stores `data` under `key`. Storage errors (e.g. no IndexedDB) only mean no offline copy. */
export async function remember(key: string, data: unknown, now = Date.now()): Promise<void> {
  try {
    await set(key, { data, at: now } satisfies Entry, db())
  } catch {
    // Nothing to do: the app works without copies.
  }
}

/** The copy stored under `key`, if any. */
export async function recall<T>(key: string): Promise<T | undefined> {
  try {
    return (await get<Entry>(key, db()))?.data as T | undefined
  } catch {
    return undefined
  }
}

// A reverse proxy answers these when the server behind it is down.
export const UNREACHABLE = new Set([502, 503, 504])

export const pagePath = (title: string) => `/api/pages/${encodeURIComponent(title)}`
// Page names are case-insensitive.
export const pageKey = (title: string) => pagePath(title.toLowerCase())

/** Keeps a copy of `page` for reading offline, e.g. after saving it. */
export async function rememberPage(page: PageData): Promise<void> {
  await remember(pageKey(page.title), page)
}

/** Drops the copy of a page that was renamed. */
export async function forgetPage(title: string): Promise<void> {
  await del(pageKey(title), db()).catch(() => {})
}

/** Brings the copy of `title` up to date with a save. False if there is none. */
export async function updateCopy(title: string, r: SaveResult): Promise<boolean> {
  const copy = await recall<PageData>(pageKey(title))
  if (!copy) return false
  const { version, content, path, task, color } = r
  if (r.renamed_to) await forgetPage(title)
  await rememberPage({ ...copy, title: r.renamed_to ?? copy.title, version, content, path, task, color })
  return true
}

/** Drops all but the `max` most recently stored entries. */
export async function prune(max = MAX_ENTRIES): Promise<void> {
  try {
    const all = await entries<string, Entry>(db())
    if (all.length <= max) return
    all.sort((a, b) => b[1].at - a[1].at)
    await delMany(
      all.slice(max).map(([key]) => key),
      db(),
    )
  } catch {
    // As in `remember`.
  }
}

/** Deletes every copy (when the device is refused, and in tests). */
export async function forgetAll(): Promise<void> {
  await clear(db())
}

/** Forgets the open store, so the next call opens it again (tests). */
export function resetStore(): void {
  store = null
}
