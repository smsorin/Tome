// Autosave (E5): debounced saves of a page's full content, one request at a
// time, each carrying the version the content is based on.
import { api, type SaveResult } from './api'

export type SaveStatus = 'idle' | 'dirty' | 'saving' | 'saved' | 'error'

export type SaverOptions = {
  title: string
  version: string
  /** The content to save (called when a save starts). */
  content: () => string
  /** A save finished. `adopt` is false if there were edits since it was sent. */
  saved: (result: SaveResult, sent: string, adopt: boolean) => void
  delay?: number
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

  constructor(opts: SaverOptions) {
    this.#opts = opts
    this.#version = opts.version
  }

  get version() {
    return this.#version
  }

  /** The content changed: save it after a pause in typing. */
  change() {
    this.#dirty = true
    if (this.status !== 'saving') this.status = 'dirty'
    if (this.#timer) clearTimeout(this.#timer)
    this.#timer = setTimeout(() => void this.flush(), this.#opts.delay ?? 1000)
  }

  /** Saves now if there are unsaved changes; resolves when everything is saved (or failed). */
  async flush(keepalive = false): Promise<void> {
    if (this.#timer) clearTimeout(this.#timer)
    this.#timer = null
    while (this.#inflight) await this.#inflight
    if (!this.#dirty) return
    this.#dirty = false
    const sent = this.#opts.content()
    this.status = 'saving'
    this.#inflight = api.save(this.#opts.title, sent, this.#version, keepalive).then(
      (result) => {
        // With edits made meanwhile, keep the old base: the next save then
        // merges them against it, together with whatever this one merged.
        const adopt = !this.#dirty
        if (adopt || result.content === sent) this.#version = result.version
        this.merged = result.merged
        this.conflict = result.conflict
        this.error = null
        this.#opts.saved(result, sent, adopt)
        this.status = this.#dirty ? 'dirty' : 'saved'
      },
      (e: unknown) => {
        this.#dirty = true
        this.error = e instanceof Error ? e.message : String(e)
        this.status = 'error'
      },
    )
    await this.#inflight
    this.#inflight = null
    if (this.#dirty && (this.status as SaveStatus) === 'dirty') await this.flush(keepalive)
  }
}
