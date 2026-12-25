import { describe, expect, it } from 'vitest'
import type { TaskInfo } from './bindings/TaskInfo'
import { relativeDeadline } from './tasks'

const task = (days_left: number | null): TaskInfo => ({
  kind: 'task',
  state: 'waiting',
  next: 'x',
  blocker: null,
  deadline: '2026-12-24',
  days_left,
  reasons: [],
})

describe('relativeDeadline', () => {
  it('describes the deadline relative to the server date', () => {
    expect(relativeDeadline(task(0))).toBe('due today')
    expect(relativeDeadline(task(1))).toBe('in 1 day')
    expect(relativeDeadline(task(17))).toBe('in 17 days')
    expect(relativeDeadline(task(-1))).toBe('1 day overdue')
    expect(relativeDeadline(task(-4))).toBe('4 days overdue')
    expect(relativeDeadline(task(null))).toBeNull()
  })
})
