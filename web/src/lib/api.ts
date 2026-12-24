// Typed client for the Tracker API. Types under ./bindings are generated from
// the Rust structs by ts-rs (`cargo test`); don't edit those by hand.
import { localToday } from './calendar'
import { connection } from './connection.svelte'
import { recall, remember } from './offline'
import type { PageData } from './bindings/PageData'
import type { PageSummary } from './bindings/PageSummary'
import type { PageView } from './bindings/PageView'
import type { SaveResult } from './bindings/SaveResult'
import type { TaskList } from './bindings/TaskList'
import type { Today } from './bindings/Today'

export type { PageData, PageSummary, PageView, SaveResult, TaskList, Today }

/** The server can't be reached, and there's no copy on this device. */
export class OfflineError extends Error {
  name = 'Offline'
  constructor() {
    super("this isn't saved on this device yet. It loads once you're back online.")
  }
}

// A reverse proxy answers these when the server behind it is down.
const UNREACHABLE = new Set([502, 503, 504])

/** GETs JSON; `null` if the server can't be reached. Keeps `connection` up to date. */
async function fetchJson<T>(path: string): Promise<T | null> {
  let resp: Response
  try {
    resp = await fetch(path, { headers: { Accept: 'application/json' } })
  } catch {
    connection.online = false
    return null
  }
  connection.online = !UNREACHABLE.has(resp.status)
  if (!connection.online) return null
  if (!resp.ok) throw new Error(`${path}: HTTP ${resp.status}`)
  return resp.json() as Promise<T>
}

function offlineCopy<T>(copy: T | undefined): T {
  if (copy === undefined) throw new OfflineError()
  return copy
}

/** GETs JSON and keeps a copy; offline, returns the copy. */
async function getJson<T>(path: string): Promise<T> {
  const data = await fetchJson<T>(path)
  if (data === null) return offlineCopy(await recall<T>(path))
  await remember(path, data)
  return data
}

async function putJson<T>(path: string, body: unknown, keepalive = false): Promise<T> {
  let resp: Response
  try {
    resp = await fetch(path, {
      method: 'PUT',
      headers: { Accept: 'application/json', 'Content-Type': 'application/json' },
      body: JSON.stringify(body),
      keepalive,
    })
  } catch (e) {
    connection.online = false
    throw e
  }
  connection.online = !UNREACHABLE.has(resp.status)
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
// Page names are case-insensitive.
const pageKey = (title: string) => pagePath(title.toLowerCase())
/** Which page was today's journal, and for which date. */
const TODAY_KEY = 'today-journal'

/** Keeps a copy of `page` for reading offline, e.g. after saving it. */
export async function rememberPage(page: PageData): Promise<void> {
  await remember(pageKey(page.title), page)
}

async function page(title: string): Promise<PageData> {
  const p = await fetchJson<PageData>(pagePath(title))
  if (p === null) return offlineCopy(await recall<PageData>(pageKey(title)))
  await remember(pageKey(title), p)
  if (p.title.toLowerCase() !== title.toLowerCase()) await rememberPage(p)
  return p
}

/** Today's journal; offline, the copy if it's from today (the device's date). */
async function today(): Promise<PageData> {
  const p = await fetchJson<PageData>('/api/journals/today')
  if (p !== null) {
    await rememberPage(p)
    await remember(TODAY_KEY, { title: p.title, date: p.journal_date })
    return p
  }
  const known = await recall<{ title: string; date: string }>(TODAY_KEY)
  return offlineCopy(known?.date === localToday() ? await recall<PageData>(pageKey(known.title)) : undefined)
}

export const api = {
  pages: () => getJson<PageSummary[]>('/api/pages'),
  page,
  today,
  // No copy: offline, the device's own date is closer than an old answer.
  todayDate: () => fetchJson<Today>('/api/today').then((t) => offlineCopy(t ?? undefined)),
  save: (title: string, content: string, baseVersion: string, keepalive = false) =>
    putJson<SaveResult>(pagePath(title), { content, base_version: baseVersion }, keepalive),
  tasks: () => getJson<TaskList>('/api/tasks'),
  /** Resolves whether or not the server answers; updates `connection`. */
  ping: () => fetchJson('/api/health').then(() => {}),
}
