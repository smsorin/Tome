import { render, screen, within } from '@testing-library/svelte'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { api, type TaskList } from '../lib/api'
import type { TaskInfo } from '../lib/bindings/TaskInfo'
import { changes } from '../lib/changes.svelte'
import { mockFetch } from '../test/fetch'
import TasksPage from './TasksPage.svelte'

const list: TaskList = {
  attention: [
    {
      title: 'Renew passport',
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
      task: { kind: 'task', state: 'attention', next: null, blocker: null, deadline: null, days_left: null, reasons: ['no_next_step', 'no_deadline'] },
    },
  ],
  waiting: [
    {
      title: 'Plan trip',
      task: { kind: 'task', state: 'waiting', next: 'Wait for Bob', blocker: null, deadline: '2027-01-10', days_left: 17, reasons: [] },
    },
  ],
  blocked: [
    {
      title: 'Paint',
      task: { kind: 'task', state: 'blocked', next: 'Pick a color', blocker: '[[Bob]] has the ladder', deadline: null, days_left: null, reasons: [] },
    },
  ],
  sparks: [
    { title: 'Treehouse', task: { kind: 'spark', state: 'idea', next: null, blocker: null, deadline: null, days_left: null, reasons: [] } },
  ],
}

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
    expect(within(blocked).getByRole('link', { name: 'Bob' })).toBeInTheDocument()

    const sparks = screen.getByRole('heading', { name: /Sparks/ }).closest('section')!
    expect(within(sparks).getByRole('link', { name: 'Treehouse' })).toBeInTheDocument()
    expect(within(sparks).queryByText('SPARK')).toBeNull()
    expect(document.title).toBe('Tasks · Tracker')
  })

  it('labels sparks listed among the tasks that need attention', async () => {
    const late: TaskInfo = { ...list.sparks[0].task, state: 'attention', deadline: '2026-12-20', days_left: -4, reasons: ['deadline_passed'] }
    mockFetch({ '/api/tasks': { ...list, attention: [{ title: 'Treehouse', task: late }], sparks: [] } })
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

  it('shows loading, then errors', async () => {
    mockFetch({ '/api/tasks': 500 })
    render(TasksPage)
    expect(screen.getByText('Loading…')).toBeInTheDocument()
    expect(await screen.findByText(/HTTP 500/)).toBeInTheDocument()
  })
})
