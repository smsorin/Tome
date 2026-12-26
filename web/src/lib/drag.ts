// Moving a block by dragging its dot (D-062): where it goes for a place on the screen.

/** A block that isn't being moved, as it's shown: its own text, without the blocks under it. */
export type Row = { segment: number; depth: number; top: number; bottom: number }

/** Put it before segment `before`, at `depth`. `y` is where to show that. */
export type Drop = { before: number; depth: number; y: number }

/**
 * Where a block dragged to `y` goes. The place decides between which rows, and
 * `depth` how deep, as far as that's possible there: at most under the row
 * above, and not so little that the row below would end up under it.
 */
export function dropAt(rows: Row[], y: number, depth: number, end: number): Drop | null {
  if (rows.length === 0) return null
  const at = rows.findIndex((r) => y < (r.top + r.bottom) / 2)
  const below = at < 0 ? undefined : rows[at]
  const above = at < 0 ? rows[rows.length - 1] : rows[at - 1]
  const [least, most] = [below?.depth ?? 0, above ? above.depth + 1 : 0]
  return {
    before: below?.segment ?? end,
    depth: Math.max(least, Math.min(most, depth)),
    y: above?.bottom ?? below!.top,
  }
}

/** How far to scroll for a pointer at `y` near the top or bottom of a window `height` high. */
export function scrollStep(y: number, height: number, edge = 60): number {
  if (y < edge) return -Math.ceil((edge - y) / 4)
  return y > height - edge ? Math.ceil((y - height + edge) / 4) : 0
}
