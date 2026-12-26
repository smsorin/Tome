// Clicking rendered text to edit it, with the cursor where the click was.

/**
 * Starts editing on a click, unless it was on a link or button or ended a
 * text selection. `edit` gets the rendered text of `container` before the click
 * point (null when the browser can't tell), for `sourceOffset`.
 */
export function clickToEdit(event: MouseEvent, edit: (before: string | null) => void) {
  if ((event.target as Element).closest('a, button, .spelling')) return
  if (window.getSelection()?.toString()) return
  edit(textBefore(event, event.currentTarget as Element))
}

/** Text of `container` before the point clicked. */
export function textBefore(event: MouseEvent, container: Element): string | null {
  const point = caretAt(event.clientX, event.clientY)
  if (!point || !container.contains(point.node)) return null
  const range = document.createRange()
  range.setStart(container, 0)
  range.setEnd(point.node, point.offset)
  return range.toString()
}

type Caret = { node: Node; offset: number }

function caretAt(x: number, y: number): Caret | null {
  // Chromium and Firefox have the standard API; Safari only the older one.
  if (document.caretPositionFromPoint) {
    const p = document.caretPositionFromPoint(x, y)
    return p && { node: p.offsetNode, offset: p.offset }
  }
  if (document.caretRangeFromPoint) {
    const r = document.caretRangeFromPoint(x, y)
    return r && { node: r.startContainer, offset: r.startOffset }
  }
  return null
}

/**
 * Where in `source` the rendered text `before` ends. Rendering only drops
 * markup (`[[`, `**`, `::`, the URL of a link, …), so the rendered text is
 * matched against the source character by character, skipping source
 * characters that didn't render. Whitespace is ignored, as rendering
 * changes it; a rendered character missing from the source is skipped.
 */
export function sourceOffset(source: string, before: string): number {
  let pos = 0
  for (const ch of before) {
    if (/\s/.test(ch)) continue
    const at = source.indexOf(ch, pos)
    if (at >= 0) pos = at + ch.length
  }
  // A click after a space lands after the space(s) in the source too.
  if (/\s$/.test(before)) while (pos < source.length && / |\t/.test(source[pos])) pos++
  return pos
}
