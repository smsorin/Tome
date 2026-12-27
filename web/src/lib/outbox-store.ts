// What the app and its service worker share of the outbox (O5): the entries
// waiting to be sent, receipts for what the worker sent while the app was in
// the background (D-049), and a lock so only one of them sends a page at a
// time. No Svelte here, so the worker stays small.
import { createStore, del, entries, get, set, values, type UseStore } from 'idb-keyval'
import type { SaveResult } from './bindings/SaveResult'

/**
 * `lineage`: the same for all saves an editor made from `base`, each containing the ones before.
 * `baseContent`: the text it started from, if that isn't the file at `base` (see Saver).
 */
export type Pending = { title: string; content: string; base: string; baseContent?: string; at: number; lineage: number }

/** The worker sent `content`. An editor of the same lineage goes on from `result`. */
export type Receipt = { title: string; content: string; at: number; lineage: number; result: SaveResult; reported: boolean }

/** Receipts are normally picked up when the app is next shown; older ones are dropped. */
export const RECEIPT_DAYS = 7

// Separate databases: idb-keyval keeps one store per database.
let outboxStore: UseStore | null = null
let receiptStore: UseStore | null = null
// The project's former name, here and in the lock below: under another one,
// edits still waiting on a device would be lost (D-067).
const outbox = () => (outboxStore ??= createStore('tracker-outbox', 'outbox'))
const receipts = () => (receiptStore ??= createStore('tracker-receipts', 'receipts'))
/** Page names are case-insensitive. */
export const pageId = (title: string) => title.toLowerCase()

export const putPending = (p: Pending) => set(pageId(p.title), p, outbox())
export const pendingFor = (title: string) => get<Pending>(pageId(title), outbox())
/** Everything waiting, oldest first. */
export const allPending = async () => (await values<Pending>(outbox())).sort((a, b) => a.at - b.at)

/**
 * The server acknowledged `sent`: drops it, unless a later save replaced it.
 * With `result`, a later save of the same lineage is then an edit of `sent`;
 * from the old base it would conflict with `sent` itself.
 * In one transaction, as the app and the worker may both be writing.
 */
export function acknowledge(sent: Pick<Pending, 'title' | 'at'> & Partial<Pending>, result?: SaveResult): Promise<void> {
  const id = pageId(sent.title)
  return outbox()(
    'readwrite',
    (s) =>
      new Promise<void>((resolve, reject) => {
        s.transaction.oncomplete = () => resolve()
        s.transaction.onabort = () => reject(s.transaction.error)
        const read = s.get(id)
        read.onsuccess = () => {
          const now = read.result as Pending | undefined
          if (now?.at === sent.at) s.delete(id)
          else if (now && result && now.lineage === sent.lineage && now.base === sent.base) {
            // Renamed meanwhile: there, `result.version` has nothing by the old name.
            const title = result.renamed_to ?? now.title
            const baseContent = result.content === sent.content ? undefined : sent.content
            s.delete(id)
            s.put({ ...now, title, base: result.version, baseContent }, pageId(title))
          }
        }
      }),
  )
}

export const putReceipt = (r: Receipt) => set(pageId(r.title), r, receipts())

/** Takes the receipt for a save of this editor, if the worker left one. */
export async function takeReceipt(title: string, lineage: number): Promise<Receipt | undefined> {
  const r = await get<Receipt>(pageId(title), receipts())
  if (r?.lineage !== lineage) return undefined
  await del(pageId(title), receipts())
  return r
}

/** Conflicts in what the worker sent, each returned once. `skip`: pages that show it themselves. */
export async function newConflicts(skip: (id: string) => boolean): Promise<string[]> {
  const found: string[] = []
  for (const [id, r] of await entries<string, Receipt>(receipts())) {
    if (Date.now() - r.at > RECEIPT_DAYS * 86_400_000) await del(id, receipts())
    else if (r.result.conflict && !r.reported && !skip(id)) {
      await putReceipt({ ...r, reported: true })
      found.push(r.result.renamed_to ?? r.title)
    }
  }
  return found
}

/**
 * Runs `work` while nobody else, in the app or the worker, sends this page.
 * `wait`: fail if that takes longer (ms). Browsers without locks (or without
 * HTTPS) have no background sync either, so nothing needs locking there.
 */
export function locked<T>(title: string, work: () => Promise<T>, wait?: number): Promise<T> {
  if (!navigator.locks) return work()
  const signal = wait === undefined ? undefined : AbortSignal.timeout(wait)
  return navigator.locks.request(`tracker-save:${pageId(title)}`, { signal }, work) as Promise<T>
}

/** Forgets the open stores, so the next call opens them again (tests). */
export function resetOutboxStore(): void {
  outboxStore = null
  receiptStore = null
}
