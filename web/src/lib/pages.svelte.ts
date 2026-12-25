// The page list (sidebar, autocomplete) and the names that are tasks (badges
// on links), reloaded when a save creates a page or makes one a task.
import { api, type PageSummary } from './api'
import type { TaskKind } from './bindings/TaskKind'

export const pageList = $state({
  pages: [] as PageSummary[],
  /** Lowercase names whose links open a task, and its kind. Replaced, never changed in place. */
  tasks: new Map<string, TaskKind>() as ReadonlyMap<string, TaskKind>,
  error: null as string | null,
})

/** The class that gives a link to `name` its TASK or SPARK badge, if it opens one. Reactive. */
export function badgeClass(name: string): string {
  const kind = pageList.tasks.get(name.trim().toLowerCase())
  return kind ? `to-${kind}` : ''
}

export async function loadPages(): Promise<void> {
  await Promise.all([
    api.pages().then(
      (p) => {
        pageList.pages = p
        pageList.error = null
      },
      (e: unknown) => {
        pageList.error = String(e)
      },
    ),
    api.taskNames().then(
      (names) => {
        pageList.tasks = new Map(Object.entries(names))
      },
      // Only badges are missing then; the page list reports real trouble.
      () => {},
    ),
  ])
}
