// Switching the to-dos on the Tasks page (T9, D-065): they're on other pages,
// which aren't open.
import { api } from './api'
import type { BacklinkBlock } from './bindings/BacklinkBlock'
import type { BacklinkGroup } from './bindings/BacklinkGroup'
import { connection } from './connection.svelte'
import { segments, setMarker } from './edit'
import { pendingFor, queue, syncPage } from './outbox.svelte'
import { locked } from './outbox-store'
import { parsePage, splitMarker } from './outline'

/** `clicked`: switched here, so it's shown as it was left, even once it's done. */
export type Todo = BacklinkBlock & { clicked?: boolean }
export type TodoGroup = Omit<BacklinkGroup, 'blocks'> & { blocks: Todo[] }

export const countBlocks = (groups: TodoGroup[]) => groups.reduce((n, g) => n + g.blocks.length, 0)

/**
 * Brings the to-dos `shown` up to date with `all` there are now, without moving
 * them: new ones go below, up to `limit` in total. The ones that are gone go,
 * except those clicked. Returns also how many more there are.
 */
export function update(shown: TodoGroup[], all: BacklinkGroup[], limit: number): { groups: TodoGroup[]; hidden: number } {
  const left: TodoGroup[] = all.map((g) => ({ ...g, blocks: [...g.blocks] }))
  const same = (a: TodoGroup) => (b: TodoGroup) => a.kind === b.kind && a.title === b.title
  const text = (t: Todo) => splitMarker(t.text).text

  const groups = shown.flatMap((group) => {
    const now = left.find(same(group))?.blocks ?? []
    const take = (fits: (t: Todo) => boolean): Todo | undefined => {
      const i = now.findIndex(fits)
      return i < 0 ? undefined : now.splice(i, 1)[0]
    }
    // Those still in their place first, as others may have the same text.
    const inPlace = group.blocks.map((old) => take((t) => t.line === old.line && text(t) === text(old)))
    const blocks = group.blocks.flatMap((old, i) => {
      const found = inPlace[i] ?? take((t) => text(t) === text(old))
      if (old.clicked) return Object.assign(old, found, { text: old.text })
      return found ?? []
    })
    return blocks.length ? { ...group, blocks } : []
  })

  let room = limit - countBlocks(groups)
  for (const group of left) {
    if (room <= 0) break
    const blocks = group.blocks.splice(0, room)
    if (!blocks.length) continue
    room -= blocks.length
    const there = groups.find(same(group))
    if (there) there.blocks.push(...blocks)
    else groups.push({ ...group, blocks })
  }
  return { groups, hidden: countBlocks(left) }
}

/** The segment with the block `todo`; null if it isn't there, or it's unclear which it is. */
function find(content: string, todo: { line: number; text: string }): number | null {
  const { blocks } = parsePage(content)
  const same = blocks.flatMap((b, i) => (b.text === todo.text ? i : []))
  const block = same.find((i) => blocks[i].line === todo.line) ?? (same.length === 1 ? same[0] : undefined)
  return block === undefined ? null : segments(content).findIndex((s) => s.kind === 'block' && s.block === block)
}

/** Changes the marker of `todo` on the page `title` to `marker`. Offline, that waits in the outbox. */
export async function switchTodo(title: string, todo: { line: number; text: string }, marker: string): Promise<void> {
  // An edit of the page that is still on its way, e.g. as it was just left.
  if (connection.online && (await pendingFor(title))) await syncPage(title)
  await locked(title, async () => {
    const waiting = await pendingFor(title)
    const page = waiting ? { content: waiting.content, version: waiting.base } : await api.page(title)
    const at = find(page.content, todo)
    if (at === null) throw new Error('it was changed or moved meanwhile')
    await queue(title, setMarker(page.content, at, marker)!, page.version, waiting?.lineage, waiting?.baseContent)
  })
  if (connection.online) await syncPage(title)
}
