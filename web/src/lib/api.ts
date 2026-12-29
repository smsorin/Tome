// Typed client for the Tome API. Types under ./bindings are generated from
// the Rust structs by ts-rs (`cargo test`); don't edit those by hand.
import { todayIn } from './calendar'
import { changes } from './changes.svelte'
import { connection } from './connection.svelte'
import { forgetAll, forgetPage, pageKey, pagePath, recall, remember, rememberPage, UNREACHABLE } from './offline'
import type { AiFeatures } from './bindings/AiFeatures'
import type { LogLine } from './bindings/LogLine'
import type { Misspelling } from './bindings/Misspelling'
import type { NotesAnswer } from './bindings/NotesAnswer'
import type { PageData } from './bindings/PageData'
import type { PageSummary } from './bindings/PageSummary'
import type { PageView } from './bindings/PageView'
import type { SaveResult } from './bindings/SaveResult'
import type { SearchResults } from './bindings/SearchResults'
import type { Settings } from './bindings/Settings'
import type { SettingsChange } from './bindings/SettingsChange'
import type { SimilarPage } from './bindings/SimilarPage'
import type { Status } from './bindings/Status'
import type { TaskKind } from './bindings/TaskKind'
import type { TaskList } from './bindings/TaskList'
import type { Today } from './bindings/Today'
import type { TodoList } from './bindings/TodoList'
import type { BacklinkGroup } from './bindings/BacklinkGroup'
import type { EmptyBullets } from './bindings/EmptyBullets'
import type { JournalDay } from './bindings/JournalDay'

export type {
  AiFeatures,
  BacklinkGroup,
  EmptyBullets,
  JournalDay,
  LogLine,
  NotesAnswer,
  PageData,
  PageSummary,
  PageView,
  SaveResult,
  SearchResults,
  Settings,
  SettingsChange,
  SimilarPage,
  Status,
  TaskList,
  Today,
  TodoList,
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

async function lacksToken(resp: Response): Promise<boolean> {
  if (resp.status !== 401) return false
  const body = (await resp.clone().json().catch(() => null)) as { error?: string } | null
  return body?.error === 'no device token'
}

let asking: Promise<unknown> | null = null

/**
 * Fetches; a device that has no token yet gets one first (D-034). Requests
 * sent together share it: with a token each, they'd show different codes.
 */
async function request(path: string, init: RequestInit): Promise<Response> {
  const resp = await fetch(path, init)
  if (!(await lacksToken(resp))) return resp
  asking ??= fetch('/api/device', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: '{}',
  }).finally(() => (asking = null))
  await asking
  return fetch(path, init)
}

/**
 * Throws `DeniedError` if `resp` is the server refusing this device. The
 * copies kept for offline reading go too; edits waiting in the outbox stay,
 * to be sent once the device is approved again.
 */
async function checkDenied(resp: Response): Promise<void> {
  if (await lacksToken(resp)) {
    throw new Error("this browser doesn't keep Tome's cookie, so this device can't be approved.")
  }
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

/** GETs JSON; `null` if the server can't be reached. Keeps `connection` up to date. */
async function fetchJson<T>(path: string): Promise<T | null> {
  let resp: Response
  try {
    resp = await request(path, { headers: { Accept: 'application/json' } })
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

/** GETs JSON that is of no use offline. */
async function fetchOnline<T>(path: string): Promise<T> {
  const data = await fetchJson<T>(path)
  if (data === null) throw new Error("this needs the server, which can't be reached.")
  return data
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
    resp = await request(path, {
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

/** Which page was today's journal, and for which date. */
const TODAY_KEY = 'today-journal'
/** The last answer of `/api/today`: time zone, version and journal titles, for offline use. */
const TODAY_INFO_KEY = 'today-info'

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
      task: null, blocks: 0,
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
  save: async (title: string, content: string, baseVersion: string, keepalive = false, baseContent?: string) => {
    const r = await sendJson<SaveResult>('PUT', pagePath(title), { content, base_version: baseVersion, base_content: baseContent }, keepalive)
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
  /** Renames a page, and changes the links to it; returns it as it is then. */
  rename: async (title: string, to: string) => {
    const p = await sendJson<PageData>('PUT', `/api/rename/${encodeURIComponent(title)}`, { title: to })
    changes.count++
    await forgetPage(title)
    await rememberPage(p)
    return p
  },
  // The defaults are for offline copies from before blockers and sparks (D-045).
  tasks: async (): Promise<TaskList> => ({ blocked: [], sparks: [], ...(await getJson<Omit<TaskList, 'blocked' | 'sparks'>>('/api/tasks')) }),
  /** The `limit` most recent open to-dos (TODO, LATER, ...) in the notes. */
  todos: (limit: number) => getJson<TodoList>(`/api/todos?limit=${limit}`),
  /** Lowercase names (titles, aliases, done tasks) whose links open a task, and its kind. */
  taskNames: () => getJson<Record<string, TaskKind>>('/api/task-names'),
  /** Names that are linked to but have no page yet. */
  unwritten: () => getJson<string[]>('/api/unwritten'),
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
    (await fetchJson<AiFeatures>('/api/ai').catch(() => null)) ?? { assistant: false, embeddings: false, fragments: false, ranking: false },
  /** Has the AI answer a question from all the notes. Takes a while, and costs money. */
  ask: (question: string) => sendJson<NotesAnswer>('POST', '/api/ask', { question }),
  settings: () => fetchOnline<Settings>('/api/settings'),
  /** Changes `.tome`, at once in effect. `base`: its text when the change was started. */
  saveSettings: (base: string, change: SettingsChange) => sendJson<Settings>('PUT', '/api/settings', { base, change }),
  /** Blocks on other pages that are related to a block being written on page `title`. */
  fragments: (title: string, text: string, parents: string[]) =>
    sendJson<BacklinkGroup[]>('POST', '/api/fragments', { title, text, parents }),
  /** The most helpful of these fragments for writing `text`, best first, as positions. */
  rank: (text: string, parents: string[], found: BacklinkGroup[]) => {
    const fragments = found.map(({ title, blocks: [b] }) => `${title}: ${[...b.breadcrumbs, b.text].join(' › ')}`)
    return sendJson<number[]>('POST', '/api/ranking', { text, parents, fragments })
  },
  /** The misspelt words in a block on page `title`; none if that can't be found out. */
  spelling: async (title: string, text: string): Promise<Misspelling[]> => {
    if (!connection.online) return []
    return sendJson<Misspelling[]>('POST', '/api/spelling', { title, text }).catch(() => [])
  },
  /** Adds a word to those that are right. */
  addWord: (word: string) => sendJson<null>('PUT', '/api/words', { word }),
  /** How many empty bullets all notes have. */
  emptyBullets: () => fetchOnline<EmptyBullets>('/api/empty-bullets'),
  removeEmptyBullets: async () => {
    const r = await sendJson<EmptyBullets>('PUT', '/api/empty-bullets', null)
    changes.count++
    return r
  },
  status: () => fetchOnline<Status>('/api/status'),
  /** The latest log lines, after the one with the id `after`. */
  logs: (after: number) => fetchOnline<LogLine[]>(`/api/logs?after=${after}`),
  /** Resolves whether or not the server answers; updates `connection`. */
  ping: () => fetchJson('/api/health').then(() => {}),
}
