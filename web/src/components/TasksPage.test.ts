import { render, screen, within } from '@testing-library/svelte'
import { afterEach, describe, expect, it, vi } from 'vitest'
import type { TaskList } from '../lib/api'
import { mockFetch } from '../test/fetch'
import TasksPage from './TasksPage.svelte'

const list: TaskList = {
  attention: [
    {
      title: 'Renew passport',
      task: {
        state: 'attention',
        next: 'Book at [[City Hall]]',
        deadline: '2026-12-20',
        days_left: -4,
        reasons: ['deadline_passed'],
      },
    },
    {
      title: 'Fix bike',
      task: { state: 'attention', next: null, deadline: null, days_left: null, reasons: ['no_next_step', 'no_deadline'] },
    },
  ],
  waiting: [
    {
      title: 'Plan trip',
      task: { state: 'waiting', next: 'Wait for Bob', deadline: '2027-01-10', days_left: 17, reasons: [] },
    },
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
    expect(document.title).toBe('Tasks · Tracker')
  })

  it('shows friendly empty states', async () => {
    mockFetch({ '/api/tasks': { attention: [], waiting: [] } })
    render(TasksPage)
    expect(await screen.findByText(/Nothing needs attention/)).toBeInTheDocument()
    expect(screen.getByText('No tasks are waiting.')).toBeInTheDocument()
  })

  it('shows loading, then errors', async () => {
    mockFetch({ '/api/tasks': 500 })
    render(TasksPage)
    expect(screen.getByText('Loading…')).toBeInTheDocument()
    expect(await screen.findByText(/HTTP 500/)).toBeInTheDocument()
  })
})
