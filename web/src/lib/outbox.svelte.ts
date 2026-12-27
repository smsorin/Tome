// The outbox (O5, N2): every save is written here first, then sent. An entry
// is deleted only once the server has acknowledged that exact save, so text
// survives a closed tab, a crash or a lost connection. Offline, entries wait;
// back online, an open page re-sends its own (see Saver) and `syncAll` sends
// the rest. Re-sending is safe: the server merges against the entry's base
// version, so content it already has merges to itself.
// One entry per page (the latest content and the base it was edited from):
// a later save replaces an earlier one, since it contains it.
import { api } from './api'
import { connection } from './connection.svelte'
import { track } from './inflight'
import { updateCopy } from './offline'
import { acknowledge, allPending, locked, newConflicts, pageId, pendingFor, putPending, resetOutboxStore } from './outbox-store'

export { pendingFor }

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

let last = 0
let persisted = false

/**
 * Keeps `content` of `title`, edited from `base`. Returns the entry's id, for
 * `done`. `lineage`: the id of the editor's first save from `base`, if this isn't it.
 * `baseContent`: see Pending.
 */
export async function queue(title: string, content: string, base: string, lineage?: number, baseContent?: string): Promise<number> {
  const at = Math.max(Date.now(), last + 1)
  last = at
  await putPending({ title, content, base, baseContent, at, lineage: lineage ?? at })
  if (!persisted) {
    persisted = true
    // Ask the browser not to evict our storage (best effort).
    void navigator.storage?.persist?.()
  }
  await count()
  return at
}

/** The save `at` was acknowledged: drop its entry, unless a later save replaced it. */
export async function done(title: string, at: number): Promise<void> {
  await acknowledge({ title, at })
  await count()
}

export async function count(): Promise<void> {
  sync.pending = (await allPending()).length
}

let running: Promise<number> | null = null

/** Sends the entries of pages that aren't open, oldest first. Resolves to how many were synced. */
export function syncAll(): Promise<number> {
  running ??= track(sendAll().finally(() => (running = null)))
  return running
}

async function sendAll(): Promise<number> {
  let synced = 0
  for (const { title } of await allPending()) {
    if (openPages.has(pageId(title))) continue
    if (!connection.online) break
    if (await syncPage(title)) synced++
  }
  await count()
  return synced
}

/** Sends the entry of `title`, if any; false if there was none, or it has to wait. */
export async function syncPage(title: string): Promise<boolean> {
  try {
    return await locked(title, () => send(title))
  } catch (err) {
    if (connection.online) {
      const error = err instanceof Error ? err.message : String(err)
      sync.failed = [...sync.failed.filter((f) => f.title !== title), { title, error }]
    }
    return false
  }
}

async function send(title: string): Promise<boolean> {
  const e = await pendingFor(title)
  if (!e) return false // the service worker just sent it
  const result = await api.save(e.title, e.content, e.base, false, e.baseContent)
  await done(e.title, e.at)
  await updateCopy(e.title, result)
  if (result.conflict) reportConflict(result.renamed_to ?? e.title)
  return true
}

function reportConflict(title: string) {
  if (!sync.conflicts.includes(title)) sync.conflicts.push(title)
}

/** Reports conflicts in what the service worker sent while the app was in the background. */
export async function reportBackground(): Promise<void> {
  for (const title of await newConflicts((id) => openPages.has(id))) reportConflict(title)
}

/** Forgets the open store and all state, so the next call opens the store again (tests). */
export function resetOutbox(): void {
  resetOutboxStore()
  openPages.clear()
  Object.assign(sync, { pending: 0, conflicts: [], failed: [] })
}
