import { fireEvent, render, screen, within } from '@testing-library/svelte'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { api, type TaskList, type TodoList } from '../lib/api'
import type { TaskInfo } from '../lib/bindings/TaskInfo'
import { changes } from '../lib/changes.svelte'
import { mockFetch } from '../test/fetch'
import TasksPage from './TasksPage.svelte'

const list: TaskList = {
  attention: [
    {
      title: 'Renew passport',
      blocks: 0,
      task: {
        kind: 'task',
        state: 'attention',
        next: 'Book at [[City Hall]]',
        blocker: null,
        deadline: '2026-12-20',
        days_left: -4,
        reasons: ['deadline_passed'],
      },
    },
    {
      title: 'Fix bike',
      blocks: 0,
      task: { kind: 'task', state: 'attention', next: null, blocker: null, deadline: null, days_left: null, reasons: ['no_next_step', 'no_deadline'] },
    },
  ],
  waiting: [
    {
      title: 'Plan trip',
      blocks: 0,
      task: { kind: 'task', state: 'waiting', next: 'Wait for Bob', blocker: null, deadline: '2027-01-10', days_left: 17, reasons: [] },
    },
  ],
  blocked: [
    {
      title: 'Paint',
      blocks: 3,
      task: { kind: 'task', state: 'blocked', next: 'Pick a color', blocker: '[[Bob]] has the ladder', deadline: null, days_left: null, reasons: [] },
    },
  ],
  sparks: [
    { title: 'Treehouse', blocks: 0, task: { kind: 'spark', state: 'idea', next: null, blocker: null, deadline: null, days_left: null, reasons: [] } },
  ],
}

/** `n` to-dos out of `total`, on two pages. */
const todos = (n: number, total: number): TodoList => ({
  groups: [
    { title: '2026/12/24', kind: 'journal', journal_date: '2026-12-24', blocks: [{ line: 1, breadcrumbs: ['Trip'], text: 'LATER pack for [[Rome]]', properties: [] }] },
    {
      title: 'Errands', kind: 'page', journal_date: null,
      blocks: Array.from({ length: n - 1 }, (_, i) => ({ line: i + 1, breadcrumbs: [], text: `TODO errand ${i + 1}`, properties: [] })),
    },
  ],
  total,
})

afterEach(() => vi.unstubAllGlobals())

describe('TasksPage', () => {
  it('splits tasks into needs attention and waiting', async () => {
    mockFetch({ '/api/tasks': list })
    render(TasksPage)

    const attention = (await screen.findByRole('heading', { name: /Needs attention/ })).closest('section')!
    expect(within(attention).getByText('2')).toBeInTheDocument()
    expect(within(attention).getByRole('link', { name: 'Renew passport' })).toHaveAttribute(
      'href',
      '/page/Renew%20passport',
    )
    expect(attention.querySelector('.task-deadline')).toHaveTextContent('2026-12-20 · 4 days overdue')
    expect(within(attention).getByRole('link', { name: 'City Hall' })).toBeInTheDocument()
    expect(within(attention).getByText('Deadline passed')).toBeInTheDocument()
    expect(within(attention).getByText('No next step')).toBeInTheDocument()
    expect(within(attention).getByText('No deadline')).toBeInTheDocument()

    const waiting = screen.getByRole('heading', { name: /Waiting/ }).closest('section')!
    expect(waiting.querySelector('.task-deadline')).toHaveTextContent('2027-01-10 · in 17 days')

    const blocked = screen.getByRole('heading', { name: /Blocked/ }).closest('section')!
    expect(blocked).toHaveTextContent('Blocked by Bob has the ladder')
    expect(blocked).toHaveTextContent('Pick a color')
    expect(within(blocked).getByText('Blocks 3 others')).toBeInTheDocument()
    expect(document.querySelectorAll('.task-blocks')).toHaveLength(1)
    expect(within(blocked).getByRole('link', { name: 'Bob' })).toBeInTheDocument()

    const sparks = screen.getByRole('heading', { name: /Sparks/ }).closest('section')!
    expect(within(sparks).getByRole('link', { name: 'Treehouse' })).toBeInTheDocument()
    expect(within(sparks).queryByText('SPARK')).toBeNull()
    expect(document.title).toBe('Tasks · Tracker')
  })

  it('labels sparks listed among the tasks that need attention', async () => {
    const late: TaskInfo = { ...list.sparks[0].task, state: 'attention', deadline: '2026-12-20', days_left: -4, reasons: ['deadline_passed'] }
    mockFetch({ '/api/tasks': { ...list, attention: [{ title: 'Treehouse', blocks: 0, task: late }], sparks: [] } })
    render(TasksPage)
    const attention = (await screen.findByRole('heading', { name: /Needs attention/ })).closest('section')!
    expect(within(attention).getByText('SPARK')).toBeInTheDocument()
  })

  it('shows friendly empty states', async () => {
    // As in offline copies from before there were blockers and sparks.
    mockFetch({ '/api/tasks': { attention: [], waiting: [] } })
    render(TasksPage)
    expect(await screen.findByText(/Nothing needs attention/)).toBeInTheDocument()
    expect(screen.getByText('No tasks are waiting.')).toBeInTheDocument()
    expect(screen.getByText('No tasks are blocked.')).toBeInTheDocument()
    expect(screen.getByText(/No sparks yet/)).toBeInTheDocument()
  })

  it('lists a task whose save finishes after the page was opened', async () => {
    const saved = { version: 'v2', content: '', path: 'pages/Fix bike.md', merged: false, conflict: false, task: null, color: null }
    const routes: Record<string, unknown> = {
      '/api/tasks': { ...list, attention: [] },
      'PUT /api/pages/Fix%20bike': saved,
    }
    mockFetch(routes)
    render(TasksPage)
    await screen.findByText(/Nothing needs attention/)

    routes['/api/tasks'] = list
    await api.save('Fix bike', 'type:: task', 'v1')
    expect(await screen.findByRole('link', { name: 'Fix bike' })).toBeInTheDocument()
  })

  it('drops a task whose move to done finishes after the page was opened', async () => {
    const routes: Record<string, unknown> = { '/api/tasks': list, 'PUT /api/done/Fix%20bike': { title: 'Fix bike' } }
    mockFetch(routes)
    render(TasksPage)
    await screen.findByRole('link', { name: 'Fix bike' })

    routes['/api/tasks'] = { ...list, attention: [] }
    await api.moveTask('Fix bike', 'done')
    await screen.findByText(/Nothing needs attention/)
    expect(screen.queryByRole('link', { name: 'Fix bike' })).toBeNull()
  })

  it('ignores an older answer that arrives after a newer one', async () => {
    const answers: ((r: Response) => void)[] = []
    vi.stubGlobal('fetch', () => new Promise<Response>((resolve) => answers.push(resolve)))
    render(TasksPage)
    await vi.waitFor(() => expect(answers).toHaveLength(1))
    changes.count++
    await vi.waitFor(() => expect(answers).toHaveLength(2))

    answers[1](new Response(JSON.stringify(list)))
    await screen.findByRole('link', { name: 'Fix bike' })
    answers[0](new Response(JSON.stringify({ ...list, attention: [] })))
    await new Promise((resolve) => setTimeout(resolve, 50))
    expect(screen.getByRole('link', { name: 'Fix bike' })).toBeInTheDocument()
  })

  describe('to-dos in notes', () => {
    const section = async () => (await screen.findByRole('heading', { name: /To-dos in notes/ })).closest('section')!

    it('lists them under the page they are on, and more on request', async () => {
      const routes: Record<string, unknown> = { '/api/tasks': list, '/api/todos?limit=15': todos(15, 34) }
      mockFetch(routes)
      render(TasksPage)
      const s = await section()
      expect(await within(s).findByRole('link', { name: '2026/12/24' })).toHaveAttribute('href', '/page/2026%2F12%2F24')
      expect(s.querySelector('.count')).toHaveTextContent('34')
      expect(s.querySelectorAll('.backlink')).toHaveLength(15)
      expect(s.querySelector('.backlink')).toHaveTextContent(/Trip.*LATER.*pack for Rome/)

      // The ones shown stay when more can't be loaded.
      await fireEvent.click(within(s).getByRole('button', { name: 'Show 15 more' }))
      expect(await within(s).findByText(/HTTP 599/)).toBeInTheDocument()
      expect(s.querySelectorAll('.backlink')).toHaveLength(15)

      // Clicking again retries.
      routes['/api/todos?limit=30'] = todos(30, 34)
      await fireEvent.click(within(s).getByRole('button', { name: 'Show 15 more' }))
      await vi.waitFor(() => expect(s.querySelectorAll('.backlink')).toHaveLength(30))
      expect(within(s).queryByText(/HTTP 599/)).toBeNull()

      routes['/api/todos?limit=45'] = todos(34, 34)
      await fireEvent.click(within(s).getByRole('button', { name: 'Show 4 more' }))
      await vi.waitFor(() => expect(s.querySelectorAll('.backlink')).toHaveLength(34))
      expect(within(s).queryByRole('button', { name: /Show/ })).toBeNull()
    })

    describe('clicking a marker', () => {
      type Row = [page: string, line: number, text: string]
      const answer = (rows: Row[], total = rows.length): TodoList => {
        const groups: TodoList['groups'] = []
        for (const [title, line, text] of rows) {
          let group = groups.find((g) => g.title === title)
          if (!group) groups.push((group = { title, kind: 'page', journal_date: null, blocks: [] }))
          group.blocks.push({ line, breadcrumbs: [], text, properties: [] })
        }
        return { groups, total }
      }
      const texts = (s: HTMLElement) => [...s.querySelectorAll('.backlink')].map((b) => b.textContent!.replace(/\s+/g, ' ').trim())
      const marker = (s: HTMLElement, i: number) => s.querySelectorAll('.backlink')[i].querySelector('.marker') as HTMLElement
      /** Serves page B, which can be saved; `saves` is what was. */
      function serve(content: string, rows: Row[], total?: number) {
        const saves: string[] = []
        const page = { title: 'B', kind: 'page', version: 'v0', content }
        const routes: Record<string, unknown> = {
          '/api/tasks': list,
          '/api/todos?limit=15': answer(rows, total),
          '/api/todos?limit=1000000': answer(rows),
          '/api/pages/B': page,
          'PUT /api/pages/B': (body: { content: string }) => {
            saves.push(body.content)
            page.content = body.content
            page.version = `v${saves.length}`
            return { version: page.version, content: body.content, path: 'pages/B.md', merged: false, conflict: false, task: null, color: null }
          },
        }
        mockFetch(routes)
        render(TasksPage)
        return { saves, routes }
      }

      it('switches it on its page, and keeps it and the order once it is done', async () => {
        const { saves, routes } = serve('- LATER b\n', [['A', 1, 'TODO a'], ['B', 1, 'LATER b']])
        const s = await section()
        await vi.waitFor(() => expect(texts(s)).toEqual(['TODO a', 'LATER b']))
        // B was edited last then, and C is new.
        routes['/api/todos?limit=1000000'] = answer([['B', 1, 'NOW b'], ['C', 1, 'TODO c'], ['A', 1, 'TODO a']])
        await fireEvent.click(marker(s, 1))
        expect(marker(s, 1)).toHaveTextContent('NOW')
        await vi.waitFor(() => expect(saves).toEqual(['- NOW b\n']))
        await vi.waitFor(() => expect(texts(s)).toEqual(['TODO a', 'NOW b', 'TODO c']))

        routes['/api/todos?limit=1000000'] = answer([['C', 1, 'TODO c'], ['A', 1, 'TODO a']])
        await fireEvent.click(marker(s, 1))
        await vi.waitFor(() => expect(saves).toHaveLength(2))
        await vi.waitFor(() => expect(s.querySelector('.count')).toHaveTextContent('2'))
        expect(texts(s)).toEqual(['TODO a', 'DONE b', 'TODO c'])
        expect(s.querySelector('.done')).toHaveTextContent('DONE b')

        // By mistake: on to what it was.
        await fireEvent.click(marker(s, 1))
        await vi.waitFor(() => expect(saves).toEqual(['- NOW b\n', '- DONE b\n', '- LATER b\n']))
      })

      it('makes quick clicks one after the other', async () => {
        const { saves } = serve('- x\n- TODO b\n', [['B', 2, 'TODO b']])
        const s = await section()
        await vi.waitFor(() => expect(texts(s)).toEqual(['TODO b']))
        for (let i = 0; i < 3; i++) await fireEvent.click(marker(s, 0))
        expect(texts(s)).toEqual(['TODO b'])
        await vi.waitFor(() => expect(saves).toEqual(['- x\n- DOING b\n', '- x\n- DONE b\n', '- x\n- TODO b\n']))
      })

      it('changes nothing if the to-do was changed meanwhile, and shows it as it is', async () => {
        const { saves, routes } = serve('- TODO b, and more\n', [['B', 1, 'TODO b']])
        const s = await section()
        await vi.waitFor(() => expect(texts(s)).toEqual(['TODO b']))
        routes['/api/todos?limit=15'] = answer([['B', 1, 'TODO b, and more']])
        await fireEvent.click(marker(s, 0))
        expect(await within(s).findByRole('alert')).toHaveTextContent('Not switched to DOING: it was changed or moved meanwhile')
        await vi.waitFor(() => expect(texts(s)).toEqual(['TODO b, and more']))
        expect(saves).toEqual([])
      })

      it('shows more below the ones that were clicked', async () => {
        const many = Array.from({ length: 20 }, (_, i): Row => ['B', i + 1, `TODO ${i + 1}`])
        const { routes } = serve(many.map(([, , text]) => `- ${text}\n`).join(''), many.slice(0, 15), 20)
        const s = await section()
        await vi.waitFor(() => expect(texts(s)).toHaveLength(15))
        routes['/api/todos?limit=1000000'] = answer([['B', 1, 'DOING 1'], ...many.slice(1)])
        await fireEvent.click(marker(s, 0))
        await fireEvent.click(within(s).getByRole('button', { name: 'Show 5 more' }))
        await vi.waitFor(() => expect(texts(s)).toHaveLength(20))
        expect(texts(s).slice(0, 2)).toEqual(['DOING 1', 'TODO 2'])
        expect(s.querySelector('.count')).toHaveTextContent('20')
      })
    })

    it('says so when there are none', async () => {
      mockFetch({ '/api/tasks': list, '/api/todos?limit=15': { groups: [], total: 0 } })
      render(TasksPage)
      expect(await within(await section()).findByText(/No open to-dos/)).toBeInTheDocument()
    })

    it('ignores an older answer that arrives after a newer one', async () => {
      const answers: ((r: Response) => void)[] = []
      vi.stubGlobal('fetch', (url: string) =>
        url === '/api/tasks'
          ? Promise.resolve(new Response(JSON.stringify(list)))
          : new Promise<Response>((resolve) => answers.push(resolve)),
      )
      render(TasksPage)
      await vi.waitFor(() => expect(answers).toHaveLength(1))
      changes.count++
      await vi.waitFor(() => expect(answers).toHaveLength(2))
      const s = await section()
      answers[1](new Response(JSON.stringify(todos(3, 3))))
      await vi.waitFor(() => expect(s.querySelectorAll('.backlink')).toHaveLength(3))
      answers[0](new Response(JSON.stringify(todos(2, 2))))
      await new Promise((resolve) => setTimeout(resolve, 50))
      expect(s.querySelectorAll('.backlink')).toHaveLength(3)
    })
  })

  it('shows loading, then errors', async () => {
    mockFetch({ '/api/tasks': 500 })
    render(TasksPage)
    expect(screen.getByText('Loading…')).toBeInTheDocument()
    expect(await screen.findByText(/HTTP 500/)).toBeInTheDocument()
  })
})
