// The page list (sidebar, autocomplete) and the names that are tasks (badges
// on links), reloaded when a save creates a page or makes one a task.
import { api, type PageSummary } from './api'

export const pageList = $state({
  pages: [] as PageSummary[],
  /** Lowercase names whose links open a task. Replaced, never changed in place. */
  tasks: new Set<string>() as ReadonlySet<string>,
  error: null as string | null,
})

/** Whether a link to `name` opens a task. Reactive. */
export const isTask = (name: string) => pageList.tasks.has(name.trim().toLowerCase())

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
        pageList.tasks = new Set(names)
      },
      // Only badges are missing then; the page list reports real trouble.
      () => {},
    ),
  ])
}
