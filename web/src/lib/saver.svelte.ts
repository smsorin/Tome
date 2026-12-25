// Autosave (E5): debounced saves of a page's full content, one request at a
// time, each carrying the version the content is based on. Each save goes
// into the outbox first (O5, N2); offline it waits there ('queued') until
// `retry` sends it.
import { api, type SaveResult } from './api'
import { requestSync } from './background'
import { connection } from './connection.svelte'
import { track } from './inflight'
import { done, openPages, queue } from './outbox.svelte'
import { locked, takeReceipt, type Pending } from './outbox-store'

/** `queued`: kept on this device, waiting to be sent. */
export type SaveStatus = 'idle' | 'dirty' | 'saving' | 'saved' | 'queued' | 'error'

export type SaverOptions = {
  title: string
  version: string
  /** The content to save (called when a save starts). */
  content: () => string
  /** A save finished. `adopt` is false if there were edits since it was sent. */
  saved: (result: SaveResult, sent: string, adopt: boolean) => void
  delay?: number
  /** The save restored from the outbox that the content is from: `retry` sends it. */
  queued?: Pending
}

export class Saver {
  status = $state<SaveStatus>('idle')
  error = $state<string | null>(null)
  merged = $state(false)
  conflict = $state(false)
  #opts: SaverOptions
  #version: string
  #timer: ReturnType<typeof setTimeout> | null = null
  #inflight: Promise<void> | null = null
  #dirty = false

  /** The outbox has a save of ours that the server hasn't acknowledged. */
  #queued = false
  /** The first save made from `#version` that isn't acknowledged (see Pending). */
  #lineage: number | undefined

  constructor(opts: SaverOptions) {
    this.#opts = opts
    this.#version = opts.version
    this.#queued = !!opts.queued
    this.#lineage = opts.queued?.lineage
    openPages.add(opts.title.toLowerCase())
  }

  /** The page was closed: unsent saves are left to the outbox's background sync. */
  dispose() {
    openPages.delete(this.#opts.title.toLowerCase())
  }

  get version() {
    return this.#version
  }

  /** Everything is on the server. */
  get clean() {
    return !this.#dirty && !this.#inflight && !this.#queued
  }

  /** The page was loaded again while `clean`: its content is now based on `version`. */
  rebase(version: string) {
    this.#version = version
  }

  /** The content changed: save it after a pause in typing. */
  change() {
    this.#dirty = true
    if (this.status !== 'saving') this.status = 'dirty'
    if (this.#timer) clearTimeout(this.#timer)
    this.#timer = setTimeout(() => void this.flush(), this.#opts.delay ?? 1000)
  }

  /** Sends what's waiting in the outbox (e.g. back online), or a save restored from it. */
  async retry(): Promise<void> {
    // One being sent already is only waited for.
    if (this.#queued && !this.#inflight) this.#dirty = true
    await this.flush()
  }

  /** Saves now if there are unsaved changes; resolves when everything is saved, queued or failed. */
  async flush(keepalive = false): Promise<void> {
    if (this.#timer) clearTimeout(this.#timer)
    this.#timer = null
    while (this.#inflight) await this.#inflight
    if (!this.#dirty) return
    this.#dirty = false
    this.status = 'saving'
    this.#inflight = track(this.#deliver(this.#opts.content(), keepalive))
    await this.#inflight
    this.#inflight = null
    if (this.#dirty && (this.status as SaveStatus) === 'dirty') await this.flush(keepalive)
  }

  /** Edits were made meanwhile ('dirty'), or this status. */
  #settle(status: SaveStatus) {
    this.status = this.#dirty ? 'dirty' : status
  }

  #fail(e: unknown) {
    this.#dirty = true
    this.error = e instanceof Error ? e.message : String(e)
    this.status = 'error'
  }

  async #deliver(sent: string, keepalive: boolean): Promise<void> {
    const title = this.#opts.title
    let at: number
    try {
      at = await queue(title, sent, this.#version, this.#lineage)
    } catch (e) {
      this.#fail(new Error(`can't keep it on this device (${e instanceof Error ? e.message : String(e)})`))
      return
    }
    this.#lineage ??= at
    this.#queued = true
    // The browser may stop the app before this is sent; the service worker then sends it.
    if (document.visibilityState === 'hidden') void requestSync()

    /** What the service worker sent for us while the app was in the background, if anything. */
    const collect = async (): Promise<SaveResult | undefined> => {
      const receipt = await takeReceipt(title, this.#lineage!)
      if (!receipt) return undefined
      if (receipt.content === sent) return receipt.result
      // Edited since: go on from what the server has, or that would conflict with itself.
      if (receipt.result.content === receipt.content) {
        this.#version = receipt.result.version
        at = await queue(title, sent, this.#version, this.#lineage)
      }
      return undefined
    }
    let result: SaveResult | undefined
    try {
      result = connection.online
        ? await locked(title, async () => (await collect()) ?? (await api.save(title, sent, this.#version, keepalive)))
        : await collect()
    } catch (e) {
      if (!connection.online) return this.#settle('queued')
      return this.#fail(e)
    }
    if (!result) return this.#settle('queued')
    this.#queued = false
    this.#lineage = undefined
    await done(title, at)
    // With edits made meanwhile, keep the old base: the next save then
    // merges them against it, together with whatever this one merged.
    const adopt = !this.#dirty
    if (adopt || result.content === sent) this.#version = result.version
    this.merged = result.merged
    this.conflict = result.conflict
    this.error = null
    this.#opts.saved(result, sent, adopt)
    this.#settle('saved')
  }
}
