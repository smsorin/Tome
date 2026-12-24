// The outbox (O5, N2): every save is written here first, then sent. An entry
// is deleted only once the server has acknowledged that exact save, so text
// survives a closed tab, a crash or a lost connection. Offline, entries wait;
// back online, an open page re-sends its own (see Saver) and `syncAll` sends
// the rest. Re-sending is safe: the server merges against the entry's base
// version, so content it already has merges to itself.
// One entry per page (the latest content and the base it was edited from):
// a later save replaces an earlier one, since it contains it.
import { createStore, del, get, keys, set, values, type UseStore } from 'idb-keyval'
import { api, updateCopy } from './api'
import { connection } from './connection.svelte'
import { track } from './inflight'

export type Pending = { title: string; content: string; base: string; at: number }

/** For the UI: pages waiting to sync, and problems from background syncs. */
export const sync = $state({
  pending: 0,
  /** Pages whose synced edit conflicted with changes made elsewhere. */
  conflicts: [] as string[],
  /** Pages the server refused (e.g. an unknown base version), with why. */
  failed: [] as { title: string; error: string }[],
})

/** Pages open in an editor: their Saver sends their entry. */
export const openPages = new Set<string>()

// Separate database: idb-keyval keeps one store per database.
let store: UseStore | null = null
const db = () => (store ??= createStore('tracker-outbox', 'outbox'))
const key = (title: string) => title.toLowerCase()
let last = 0
let persisted = false

/** Keeps `content` of `title`, edited from `base`. Returns the entry's id, for `done`. */
export async function queue(title: string, content: string, base: string): Promise<number> {
  const at = Math.max(Date.now(), last + 1)
  last = at
  await set(key(title), { title, content, base, at } satisfies Pending, db())
  if (!persisted) {
    persisted = true
    // Ask the browser not to evict our storage (best effort).
    void navigator.storage?.persist?.()
  }
  await count()
  return at
}

export const pendingFor = (title: string) => get<Pending>(key(title), db())

/** The save `at` was acknowledged: drop its entry, unless a later save replaced it. */
export async function done(title: string, at: number): Promise<void> {
  if ((await pendingFor(title))?.at === at) await del(key(title), db())
  await count()
}

export async function count(): Promise<void> {
  sync.pending = (await keys(db())).length
}

let running: Promise<number> | null = null

/** Sends the entries of pages that aren't open, oldest first. Resolves to how many were synced. */
export function syncAll(): Promise<number> {
  running ??= track(sendAll().finally(() => (running = null)))
  return running
}

async function sendAll(): Promise<number> {
  const entries = (await values<Pending>(db())).sort((a, b) => a.at - b.at)
  let synced = 0
  for (const e of entries) {
    if (openPages.has(key(e.title))) continue
    if (!connection.online) break
    try {
      const result = await api.save(e.title, e.content, e.base)
      await done(e.title, e.at)
      await updateCopy(e.title, result)
      if (result.conflict && !sync.conflicts.includes(e.title)) sync.conflicts.push(e.title)
      synced++
    } catch (err) {
      if (!connection.online) break
      const error = err instanceof Error ? err.message : String(err)
      sync.failed = [...sync.failed.filter((f) => f.title !== e.title), { title: e.title, error }]
    }
  }
  await count()
  return synced
}

/** Forgets the open store and all state, so the next call opens the store again (tests). */
export function resetOutbox(): void {
  store = null
  openPages.clear()
  Object.assign(sync, { pending: 0, conflicts: [], failed: [] })
}
