// Display helpers for task pages (see crates/graph/src/task.rs).
import type { AttentionReason } from './bindings/AttentionReason'
import type { TaskInfo } from './bindings/TaskInfo'
import type { TaskKind } from './bindings/TaskKind'
import type { TaskState } from './bindings/TaskState'

export const KIND_LABEL: Record<TaskKind, string> = { task: 'Task', spark: 'Spark' }

export const STATE_LABEL: Record<TaskState, string> = {
  attention: 'Needs attention',
  waiting: 'Waiting',
  blocked: 'Blocked',
  idea: 'Idea',
  done: 'Done',
}

export const REASON_LABEL: Record<AttentionReason, string> = {
  no_next_step: 'No next step',
  no_deadline: 'No deadline',
  invalid_deadline: 'Deadline is not a date',
  deadline_passed: 'Deadline passed',
}

const plural = (n: number, word: string) => `${n} ${word}${n === 1 ? '' : 's'}`

/** How many others wait for a task; null for none (or not known, in older offline copies). */
export const blocksLabel = (blocks: number | undefined): string | null => (blocks ? `Blocks ${plural(blocks, 'other')}` : null)

/** "due today", "in 3 days", "2 days overdue". Null without a valid deadline. */
export function relativeDeadline(task: TaskInfo): string | null {
  const d = task.days_left
  if (d === null) return null
  if (d === 0) return 'due today'
  return d > 0 ? `in ${plural(d, 'day')}` : `${plural(-d, 'day')} overdue`
}
