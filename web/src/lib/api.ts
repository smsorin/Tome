// Typed client for the Tracker API. Types under ./bindings are generated from
// the Rust structs by ts-rs (`cargo test`); don't edit those by hand.
import type { PageSummary } from './bindings/PageSummary'
import type { PageView } from './bindings/PageView'
import type { TaskList } from './bindings/TaskList'

export type { PageSummary, PageView, TaskList }

async function getJson<T>(path: string): Promise<T> {
  const resp = await fetch(path, { headers: { Accept: 'application/json' } })
  if (!resp.ok) throw new Error(`${path}: HTTP ${resp.status}`)
  return resp.json() as Promise<T>
}

export const api = {
  pages: () => getJson<PageSummary[]>('/api/pages'),
  page: (title: string) => getJson<PageView>(`/api/pages/${encodeURIComponent(title)}`),
  tasks: () => getJson<TaskList>('/api/tasks'),
}
