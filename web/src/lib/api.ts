// Typed client for the Tracker API. Types under ./bindings are generated from
// the Rust structs by ts-rs (`cargo test`); don't edit those by hand.
import type { PageData } from './bindings/PageData'
import type { PageSummary } from './bindings/PageSummary'
import type { PageView } from './bindings/PageView'
import type { SaveResult } from './bindings/SaveResult'
import type { TaskList } from './bindings/TaskList'
import type { Today } from './bindings/Today'

export type { PageData, PageSummary, PageView, SaveResult, TaskList, Today }

async function getJson<T>(path: string): Promise<T> {
  const resp = await fetch(path, { headers: { Accept: 'application/json' } })
  if (!resp.ok) throw new Error(`${path}: HTTP ${resp.status}`)
  return resp.json() as Promise<T>
}

async function putJson<T>(path: string, body: unknown, keepalive = false): Promise<T> {
  const resp = await fetch(path, {
    method: 'PUT',
    headers: { Accept: 'application/json', 'Content-Type': 'application/json' },
    body: JSON.stringify(body),
    keepalive,
  })
  if (!resp.ok) {
    const detail = await resp.json().then(
      (j: { error?: string }) => j.error,
      () => undefined,
    )
    throw new Error(detail ?? `HTTP ${resp.status}`)
  }
  return resp.json() as Promise<T>
}

const pagePath = (title: string) => `/api/pages/${encodeURIComponent(title)}`

export const api = {
  pages: () => getJson<PageSummary[]>('/api/pages'),
  page: (title: string) => getJson<PageData>(pagePath(title)),
  today: () => getJson<PageData>('/api/journals/today'),
  todayDate: () => getJson<Today>('/api/today'),
  save: (title: string, content: string, baseVersion: string, keepalive = false) =>
    putJson<SaveResult>(pagePath(title), { content, base_version: baseVersion }, keepalive),
  tasks: () => getJson<TaskList>('/api/tasks'),
}
