// Typed client for the Tracker API. Types under ./bindings are generated from
// the Rust structs by ts-rs (`cargo test`); don't edit those by hand.
import { todayIn } from './calendar'
import { changes } from './changes.svelte'
import { connection } from './connection.svelte'
import { forgetAll, recall, remember } from './offline'
import type { AiFeatures } from './bindings/AiFeatures'
import type { NotesAnswer } from './bindings/NotesAnswer'
import type { PageData } from './bindings/PageData'
import type { PageSummary } from './bindings/PageSummary'
import type { PageView } from './bindings/PageView'
import type { SaveResult } from './bindings/SaveResult'
import type { SearchResults } from './bindings/SearchResults'
import type { SimilarPage } from './bindings/SimilarPage'
import type { TaskKind } from './bindings/TaskKind'
import type { TaskList } from './bindings/TaskList'
import type { Today } from './bindings/Today'
import type { JournalDay } from './bindings/JournalDay'

export type {
  AiFeatures,
  JournalDay,
  NotesAnswer,
  PageData,
  PageSummary,
  PageView,
  SaveResult,
  SearchResults,
  SimilarPage,
  TaskList,
  Today,
}

/** The server can't be reached, and there's no copy on this device. */
export class OfflineError extends Error {
  name = 'Offline'
  constructor() {
    super("this isn't saved on this device yet. It loads once you're back online.")
  }
}

/** The server doesn't answer this device until it's approved (D-034). */
export class DeniedError extends Error {
  name = 'Denied'
  constructor(readonly code: string) {
    super(`this device isn't approved yet (code ${code})`)
  }
}

/**
 * Throws `DeniedError` if `resp` is the server refusing this device. The
 * copies kept for offline reading go too; edits waiting in the outbox stay,
 * to be sent once the device is approved again.
 */
async function checkDenied(resp: Response): Promise<void> {
  if (resp.status !== 403) return
  const body = await resp
    .clone()
    .json()
    .then(
      (j: { error?: string; code?: string }) => j,
      () => ({}) as { error?: string; code?: string },
    )
  if (body.error !== 'device not allowed' || !body.code) return
  const first = connection.denied === null
  // The latest code is the one for the cookie the browser kept.
  connection.denied = body.code
  if (first) await forgetAll().catch(() => {})
  throw new DeniedError(body.code)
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
  await checkDenied(resp)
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

async function sendJson<T>(method: 'PUT' | 'POST', path: string, body: unknown, keepalive = false): Promise<T> {
  let resp: Response
  try {
    resp = await fetch(path, {
      method,
      headers: { Accept: 'application/json', 'Content-Type': 'application/json' },
      body: JSON.stringify(body),
      keepalive,
    })
  } catch (e) {
    connection.online = false
    throw e
  }
  connection.online = !UNREACHABLE.has(resp.status)
  await checkDenied(resp)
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
/** The last answer of `/api/today`: time zone, version and journal titles, for offline use. */
const TODAY_INFO_KEY = 'today-info'

/** Keeps a copy of `page` for reading offline, e.g. after saving it. */
export async function rememberPage(page: PageData): Promise<void> {
  await remember(pageKey(page.title), page)
}

/** Brings the copy of `title` (if there is one) up to date with a save. */
export async function updateCopy(title: string, r: SaveResult): Promise<void> {
  const copy = await recall<PageData>(pageKey(title))
  if (copy) {
    const { version, content, path, task, color } = r
    await rememberPage({ ...copy, version, content, path, task, color })
  }
}

async function page(title: string): Promise<PageData> {
  const p = await fetchJson<PageData>(pagePath(title))
  if (p === null) return offlineCopy(await recall<PageData>(pageKey(title)))
  await remember(pageKey(title), p)
  if (p.title.toLowerCase() !== title.toLowerCase()) await rememberPage(p)
  return p
}

/** The server's date; offline, computed in its time zone from the last answer. */
async function todayDate(): Promise<Today> {
  const t = await fetchJson<Today>('/api/today')
  if (t !== null) {
    await remember(TODAY_INFO_KEY, t)
    return t
  }
  const info = offlineCopy(await recall<Today>(TODAY_INFO_KEY))
  return { ...info, date: todayIn(info.timezone) }
}

/**
 * Today's journal. Offline: the copy if there is one, else an empty page to
 * write in (J3), based on the last known version so the server can merge it.
 */
async function today(): Promise<PageData> {
  const p = await fetchJson<PageData>('/api/journals/today')
  if (p !== null) {
    await rememberPage(p)
    await remember(TODAY_KEY, { title: p.title, date: p.journal_date })
    return p
  }
  const info = offlineCopy(await recall<Today>(TODAY_INFO_KEY))
  const date = todayIn(info.timezone)
  const known = await recall<{ title: string; date: string }>(TODAY_KEY)
  const title = known?.date === date ? known.title : info.journals.find((j) => j.date === date)?.title
  if (title === undefined) throw new OfflineError()
  return (
    (await recall<PageData>(pageKey(title))) ?? {
      title,
      kind: 'journal',
      path: null,
      journal_date: date,
      color: null,
      aliases: [],
      task: null,
      content: '',
      backlinks: [],
      version: info.version,
    }
  )
}

export const api = {
  pages: () => getJson<PageSummary[]>('/api/pages'),
  page,
  today,
  todayDate,
  save: async (title: string, content: string, baseVersion: string, keepalive = false) => {
    const r = await sendJson<SaveResult>('PUT', pagePath(title), { content, base_version: baseVersion }, keepalive)
    changes.count++
    return r
  },
  /** Marks a task done, or reopens it (moves its file); returns it as it is then. */
  moveTask: async (title: string, to: 'done' | 'open') => {
    const p = await sendJson<PageData>('PUT', `/api/${to}/${encodeURIComponent(title)}`, null)
    changes.count++
    await rememberPage(p)
    return p
  },
  // The defaults are for offline copies from before blockers and sparks (D-045).
  tasks: async (): Promise<TaskList> => ({ blocked: [], sparks: [], ...(await getJson<Omit<TaskList, 'blocked' | 'sparks'>>('/api/tasks')) }),
  /** Lowercase names (titles, aliases, done tasks) whose links open a task, and its kind. */
  taskNames: () => getJson<Record<string, TaskKind>>('/api/task-names'),
  /** Titles of pages close in meaning to `text`; none if that can't be found out. */
  related: async (text: string): Promise<string[]> => {
    if (!connection.online) return []
    const path = `/api/related?q=${encodeURIComponent(text)}`
    return (await fetchJson<string[]>(path).catch(() => null)) ?? []
  },
  /** The first pages whose text contains `text`. Needs the server. */
  search: async (text: string): Promise<SearchResults> => {
    const found = await fetchJson<SearchResults>(`/api/search?q=${encodeURIComponent(text)}`)
    if (found === null) throw new OfflineError()
    return found
  },
  /** The pages and journals with a sentence close in meaning to `text`. Needs the server. */
  similar: async (text: string): Promise<SimilarPage[]> => {
    const found = await fetchJson<SimilarPage[]>(`/api/similar?q=${encodeURIComponent(text)}`)
    if (found === null) throw new OfflineError()
    return found
  },
  /** Which AI features are set up; none if that can't be found out. */
  ai: async (): Promise<AiFeatures> =>
    (await fetchJson<AiFeatures>('/api/ai').catch(() => null)) ?? { assistant: false, embeddings: false },
  /** Has the AI answer a question from all the notes. Takes a while, and costs money. */
  ask: (question: string) => sendJson<NotesAnswer>('POST', '/api/ask', { question }),
  /** Resolves whether or not the server answers; updates `connection`. */
  ping: () => fetchJson('/api/health').then(() => {}),
}
