import { afterEach, describe, expect, it, vi } from 'vitest'
import { api, type PageData, type SaveResult } from './api'
import { connection } from './connection.svelte'
import { pendingFor, queue, sync, syncAll } from './outbox.svelte'
import { switchTodo, update, type Todo, type TodoGroup } from './todos'

afterEach(() => vi.restoreAllMocks())

const group = (title: string, ...blocks: [line: number, text: string, clicked?: boolean][]): TodoGroup => ({
  title,
  kind: 'page',
  journal_date: null,
  blocks: blocks.map(([line, text, clicked]): Todo => ({ line, text, breadcrumbs: [], properties: [], ...(clicked && { clicked }) })),
})
const rows = (groups: TodoGroup[]) => groups.map((g) => [g.title, ...g.blocks.map((b) => `${b.line} ${b.text}`)])

describe('update', () => {
  it('drops what is gone, unless it was clicked, and follows what moved', () => {
    const shown = [group('A', [1, 'TODO a'], [2, 'DONE b', true], [3, 'TODO c']), group('B', [1, 'TODO x'])]
    const { groups, hidden } = update(shown, [group('A', [7, 'DOING c'])], 15)
    expect(rows(groups)).toEqual([['A', '2 DONE b', '7 DOING c']])
    expect(hidden).toBe(0)
  })

  it('tells to-dos with the same text apart by their line', () => {
    const shown = [group('A', [1, 'DONE x', true], [2, 'TODO x'])]
    expect(rows(update(shown, [group('A', [2, 'TODO x'])], 15).groups)).toEqual([['A', '1 DONE x', '2 TODO x']])
  })

  it('adds new ones below, up to the limit', () => {
    const all = [group('New', [1, 'TODO n'], [2, 'TODO o']), group('A', [1, 'TODO a'], [2, 'TODO b'])]
    const { groups, hidden } = update([group('A', [1, 'TODO a'])], all, 2)
    expect(rows(groups)).toEqual([['A', '1 TODO a'], ['New', '1 TODO n']])
    expect(hidden).toBe(2)
    expect(rows(update(groups, all, 4).groups)).toEqual([['A', '1 TODO a', '2 TODO b'], ['New', '1 TODO n', '2 TODO o']])
  })
})

describe('switchTodo', () => {
  const page = (content: string) => vi.spyOn(api, 'page').mockResolvedValue({ title: 'P', content, version: 'v1' } as PageData)
  const save = () =>
    vi.spyOn(api, 'save').mockImplementation(async (_t, content) => ({ version: 'v2', content, path: 'p', merged: false, conflict: false, task: null, color: null }) as SaveResult)

  it('changes only the marker of that block, wherever it is by now', async () => {
    page('k:: v\n\nTODO before\n\n- new\n- id:: 1\n  TODO x\n  more\n')
    const saved = save()
    await switchTodo('P', { line: 1, text: 'TODO x\nmore' }, 'DOING')
    expect(saved).toHaveBeenCalledExactlyOnceWith('P', 'k:: v\n\nTODO before\n\n- new\n- id:: 1\n  DOING x\n  more\n', 'v1', false, undefined)
    expect(await pendingFor('P')).toBeUndefined()
  })

  it('takes the one in the same place if others have the same text, else none', async () => {
    page('- TODO x\n- TODO x\n')
    const saved = save()
    await switchTodo('P', { line: 2, text: 'TODO x' }, 'DOING')
    expect(saved.mock.calls[0][1]).toBe('- TODO x\n- DOING x\n')
    await expect(switchTodo('P', { line: 5, text: 'TODO x' }, 'DOING')).rejects.toThrow('changed or moved')
    expect(saved).toHaveBeenCalledOnce()
  })

  it('waits in the outbox while offline, on top of what is there', async () => {
    connection.online = false
    const load = page('')
    const saved = save()
    const lineage = await queue('P', '- typed\n- TODO x\n', 'v0', undefined, 'base')
    await switchTodo('P', { line: 2, text: 'TODO x' }, 'DOING')
    await switchTodo('P', { line: 2, text: 'DOING x' }, 'DONE')
    expect(await pendingFor('P')).toMatchObject({ content: '- typed\n- DONE x\n', base: 'v0', baseContent: 'base', lineage })
    expect(load).not.toHaveBeenCalled()
    expect(saved).not.toHaveBeenCalled()
    connection.online = true
    expect(await syncAll()).toBe(1)
  })

  it('first sends an edit that is still waiting', async () => {
    page('- typed\n- TODO x\n')
    const saved = save()
    await queue('P', '- typed\n- TODO x\n', 'v0')
    await switchTodo('P', { line: 2, text: 'TODO x' }, 'DOING')
    expect(saved.mock.calls.map((c) => [c[1], c[2]])).toEqual([['- typed\n- TODO x\n', 'v0'], ['- typed\n- DOING x\n', 'v1']])
  })

  it('reports it like other edits if the server refuses it', async () => {
    page('- TODO x\n')
    vi.spyOn(api, 'save').mockRejectedValue(new Error('no'))
    await switchTodo('P', { line: 1, text: 'TODO x' }, 'DOING')
    expect(sync.failed).toEqual([{ title: 'P', error: 'no' }])
  })
})
