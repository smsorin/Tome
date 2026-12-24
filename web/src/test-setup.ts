import '@testing-library/jest-dom/vitest'
import 'fake-indexeddb/auto'
import { afterEach, vi } from 'vitest'
import { connection } from './lib/connection.svelte'
import { forgetAll } from './lib/offline'

// Each test starts online, with no copies saved on the device.
afterEach(async () => {
  connection.online = true
  await forgetAll()
})

// jsdom doesn't implement scrolling.
window.scrollTo = vi.fn() as unknown as typeof window.scrollTo

// jsdom has no layout; CodeMirror measures text ranges.
const noRects = () => Object.assign([], { item: () => null }) as unknown as DOMRectList
Range.prototype.getClientRects = noRects
Range.prototype.getBoundingClientRect = () => new DOMRect()
