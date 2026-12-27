// What clicking a task marker switches it to (M7, D-064): not started, in
// progress, done, and back to the start. There are two namings, which both end
// in DONE, so the file doesn't say which one a finished block had. It's
// remembered here until another page is opened.
import { SvelteSet } from 'svelte/reactivity'
import { splitMarker } from './outline'
import { withoutMarks } from './spelling'

const NEXT: Record<string, string> = { TODO: 'DOING', DOING: 'DONE', LATER: 'NOW', NOW: 'DONE' }

/** Blocks (see `blockId`) that were NOW before they were done. */
const wereNow = new SvelteSet<string>()

/** Blocks have no ids, and their position changes: known by their first line, without the marker. */
const blockId = (text: string) => withoutMarks(splitMarker(text).text).split('\n')[0]

/** The marker that clicking the one of the block `text` switches to; null if it has none that switches. */
export function nextMarker(text: string): string | null {
  const { marker } = splitMarker(text)
  if (marker === 'DONE') return wereNow.has(blockId(text)) ? 'LATER' : 'TODO'
  return (marker && NEXT[marker]) || null
}

/** The marker after a click on the block `text`, which is remembered; null if it has none that switches. */
export function clickMarker(text: string): string | null {
  const next = nextMarker(text)
  if (next === 'DONE') {
    if (splitMarker(text).marker === 'NOW') wereNow.add(blockId(text))
    else wereNow.delete(blockId(text))
  }
  return next
}

/** Another page was opened. */
export function forgetCycles(): void {
  wereNow.clear()
}
