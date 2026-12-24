import '@testing-library/jest-dom/vitest'
import { cleanup } from '@testing-library/svelte'
import { IDBFactory } from 'fake-indexeddb'
import { afterEach, beforeEach, vi } from 'vitest'
import { connection } from './lib/connection.svelte'
import { allSettled } from './lib/inflight'
import { resetStore } from './lib/offline'
import { resetOutbox } from './lib/outbox.svelte'

// Each test starts online, with a fresh IndexedDB: no copies, an empty
// outbox. (A fresh database rather than a cleared one: a page unmounted at
// the end of a test may still be saving into the old one.)
beforeEach(() => {
  globalThis.indexedDB = new IDBFactory()
  resetStore()
  resetOutbox()
})
// Unmounting a page saves its edits: let that finish within the test that
// made them, not in the next one (where it would hit that test's fetch mock).
afterEach(async () => {
  cleanup()
  await allSettled()
  connection.online = true
  connection.denied = null
})

// jsdom doesn't implement scrolling.
window.scrollTo = vi.fn() as unknown as typeof window.scrollTo

// jsdom has no layout; CodeMirror measures text ranges.
const noRects = () => Object.assign([], { item: () => null }) as unknown as DOMRectList
Range.prototype.getClientRects = noRects
Range.prototype.getBoundingClientRect = () => new DOMRect()
