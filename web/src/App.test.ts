import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import App from './App.svelte'
import type { PageData, PageSummary } from './lib/api'
import { pageList } from './lib/pages.svelte'
import { privacy } from './lib/privacy.svelte'
import { location } from './lib/router.svelte'
import { update } from './lib/update.svelte'
import { queue, sync } from './lib/outbox.svelte'
import { allSettled } from './lib/inflight'
import { putReceipt } from './lib/outbox-store'
import { mockFetch } from './test/fetch'

const summary = (title: string, kind: 'page' | 'journal', date: string | null = null): PageSummary => ({
  id: title.toLowerCase(),
  title,
  kind,
  path: `${kind}s/${title}.md`,
  journal_date: date,
  color: null,
  edited: null,
  mentioned: null,
})

const alphaView: PageData = {
  version: 'v1',
  title: 'Alpha',
  kind: 'page',
  path: 'pages/Alpha.md',
  journal_date: null,
  color: null,
  aliases: [],
  task: null,
  blocks: 0,
  content: '- hello [[World]]\n',
  backlinks: [],
}

const pages = [
  summary('Alpha', 'page'),
  summary('2026/12/20', 'journal', '2026-12-20'),
  summary('2026/12/24', 'journal', '2026-12-24'),
  summary('Undated', 'journal'),
]

beforeEach(() => {
  history.replaceState({}, '', '/')
  location.path = '/'
  pageList.pages = []
  pageList.error = null
})
afterEach(() => vi.unstubAllGlobals())

describe('App', () => {
  it("shows journals in a calendar of the server's month, and pages in a list", async () => {
    mockFetch({ '/api/pages': pages, '/api/today': { date: '2026-12-24' }, '/api/journals/today': { ...alphaView, title: '2026/12/24' } })
    render(App)

    const nav = screen.getByRole('navigation')
    await within(nav).findByText('Alpha')
    expect(await within(nav).findByText('December 2026')).toBeInTheDocument()
    const links = within(nav).getAllByRole('link').map((a) => [a.getAttribute('aria-label') ?? a.textContent, a.getAttribute('href')])
    expect(links).toEqual([
      ['Today', '/today'],
      ['Tasks', '/tasks'],
      ['Search', '/search'],
      ['Settings', '/settings'],
      ['2026/12/20', '/page/2026%2F12%2F20'],
      ['2026/12/24', '/page/2026%2F12%2F24'],
      // A journal whose file name isn't a date can't go in the calendar.
      ['Alpha', '/page/Alpha'],
      ['Undated', '/page/Undated'],
    ])
    expect(within(nav).getByRole('link', { name: '2026/12/24' })).toHaveClass('is-today')
    // The start page: today's journal, without a cursor.
    expect(await screen.findByRole('heading', { level: 1, name: '2026/12/24' })).toBeInTheDocument()
    expect(screen.queryByRole('textbox')).toBeNull()

    // The page list is closed at first (hidden by the styles), and remembered.
    const toggle = within(nav).getByRole('button', { name: 'Pages' })
    expect(toggle).toHaveAttribute('aria-expanded', 'false')
    await fireEvent.click(toggle)
    expect(toggle).toHaveAttribute('aria-expanded', 'true')
    expect(localStorage.getItem('tracker:pages-open')).toBe('1')
    await fireEvent.click(toggle)
    expect(localStorage.getItem('tracker:pages-open')).toBe('0')
  })

  it('navigates to a page when a sidebar link is clicked, and closes the menu', async () => {
    mockFetch({ '/api/pages': pages, '/api/pages/Alpha': alphaView })
    render(App)

    const menu = screen.getByRole('button', { name: 'Menu' })
    await fireEvent.click(menu)
    expect(menu).toHaveAttribute('aria-expanded', 'true')
    expect(screen.getByRole('navigation')).toHaveClass('open')

    await fireEvent.click(await screen.findByRole('link', { name: 'Alpha' }))
    expect(window.location.pathname).toBe('/page/Alpha')
    expect(await screen.findByRole('heading', { name: 'Alpha' })).toBeInTheDocument()
    expect(menu).toHaveAttribute('aria-expanded', 'false')

    // Links inside the rendered page navigate too.
    await fireEvent.click(screen.getByRole('link', { name: 'World' }))
    expect(window.location.pathname).toBe('/page/World')
  })

  it('opens the page in the URL on load', async () => {
    history.replaceState({}, '', '/page/Alpha')
    location.path = '/page/Alpha'
    mockFetch({ '/api/pages': pages, '/api/pages/Alpha': alphaView })
    render(App)
    expect(await screen.findByRole('heading', { name: 'Alpha' })).toBeInTheDocument()
  })

  it('has a Tasks link that opens the tasks page', async () => {
    mockFetch({ '/api/pages': pages, '/api/tasks': { attention: [], waiting: [] } })
    render(App)
    const [word, icon, link] = screen.getAllByRole('link', { name: 'Tasks' })
    expect(word).toHaveTextContent('Tasks')
    for (const a of [word, icon]) expect(a.closest('.topbar')).not.toBeNull()
    // Nothing links to the empty start page.
    expect(document.querySelector('a[href="/"]')).toBeNull()
    expect(link).not.toHaveAttribute('aria-current')
    await fireEvent.click(link)
    expect(window.location.pathname).toBe('/tasks')
    expect(await screen.findByRole('heading', { level: 1, name: 'Tasks' })).toBeInTheDocument()
    for (const a of [word, icon, link]) expect(a).toHaveAttribute('aria-current', 'page')
  })

  it('searches from the Search links, and comes back to the results', async () => {
    const found = { pages: [{ title: 'Alpha', lines: [{ line: 1, text: '- hello' }] }], more: false }
    mockFetch({ '/api/pages': pages, '/api/search?q=hello': found, '/api/pages/Alpha': alphaView })
    render(App)
    const [topbar, sidebar] = screen.getAllByRole('link', { name: 'Search' })
    expect(topbar.closest('.topbar')).not.toBeNull()
    await fireEvent.click(sidebar)
    expect(sidebar).toHaveAttribute('aria-current', 'page')
    const box = screen.getByRole('searchbox', { name: 'Search the notes' })
    expect(box).toHaveFocus()
    await fireEvent.input(box, { target: { value: 'hello' } })
    const main = within(screen.getByRole('main'))
    await fireEvent.click(await main.findByRole('link', { name: /Alpha/ }))
    expect(await screen.findByRole('heading', { level: 1, name: 'Alpha' })).toBeInTheDocument()

    history.back()
    expect(await screen.findByRole('searchbox')).toHaveValue('hello')
    expect(await main.findByRole('link', { name: /Alpha/ })).toBeInTheDocument()
  })

  it("opens today's journal from the Today links", async () => {
    const today: PageData = { ...alphaView, title: '2026/12/24', kind: 'journal', content: '- morning\n' }
    mockFetch({ '/api/pages': pages, '/api/journals/today': today })
    render(App)
    const [topbar, sidebar] = screen.getAllByRole('link', { name: 'Today' })
    expect(topbar.closest('.topbar')).not.toBeNull()
    await fireEvent.click(sidebar)
    expect(window.location.pathname).toBe('/today')
    expect(await screen.findByRole('heading', { name: '2026/12/24' })).toBeInTheDocument()
    expect(sidebar).toHaveAttribute('aria-current', 'page')
    // The cursor waits in a new empty block at the end.
    expect(await screen.findByRole('textbox', { name: 'Edit block' })).toHaveTextContent('')
  })

  it('sorts pages by most recent edit or journal mention, or, toggled, by name', async () => {
    const at = (date: string) => Date.parse(`${date}T12:00:00Z`) / 1000
    mockFetch({
      '/api/pages': [
        { ...summary('Alpha', 'page'), edited: at('2026-12-01') },
        { ...summary('Beta', 'page'), edited: at('2026-12-02'), mentioned: '2026-12-20' },
        { ...summary('Gamma', 'page'), edited: at('2026-12-10') },
      ],
    })
    localStorage.removeItem('tracker:pages-sort')
    const { unmount } = render(App)
    const names = () => within(screen.getByRole('navigation')).getAllByRole('listitem').map((li) => li.textContent)
    await screen.findByText('Gamma')
    expect(names()).toEqual(['Beta', 'Gamma', 'Alpha'])

    const toggle = screen.getByRole('button', { name: 'Recent' })
    expect(toggle).toHaveAttribute('aria-pressed', 'true')
    await fireEvent.click(toggle)
    expect(toggle).toHaveAttribute('aria-pressed', 'false')
    expect(names()).toEqual(['Alpha', 'Beta', 'Gamma'])
    expect(localStorage.getItem('tracker:pages-sort')).toBe('name')

    // Remembered.
    unmount()
    render(App)
    await screen.findByText('Gamma')
    expect(names()).toEqual(['Alpha', 'Beta', 'Gamma'])
    await fireEvent.click(screen.getByRole('button', { name: 'Recent' }))
    expect(names()).toEqual(['Beta', 'Gamma', 'Alpha'])
    expect(localStorage.getItem('tracker:pages-sort')).toBe('recent')
  })

  it('shows an error when the page list cannot be loaded', async () => {
    mockFetch({ '/api/pages': 500 })
    render(App)
    expect(await screen.findByText(/HTTP 500/)).toBeInTheDocument()
  })

  it('keeps the page that is open when the page list cannot be loaded', async () => {
    location.path = '/tasks'
    mockFetch({ '/api/pages': 500, '/api/tasks': { attention: [], waiting: [] } })
    render(App)
    expect(await screen.findByText(/HTTP 500/)).toBeInTheDocument()
    expect(await screen.findByRole('heading', { name: 'Tasks' })).toBeInTheDocument()
  })

  it('says when it is offline, and reloads the page list when the server is back', async () => {
    vi.useFakeTimers({ toFake: ['setInterval', 'clearInterval'] })
    mockFetch({ '/api/pages': pages })
    const { unmount } = render(App)
    await screen.findByText('Alpha')
    unmount()

    // Offline: the page list comes from the copy.
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => {
        throw new TypeError('Failed to fetch')
      }),
    )
    render(App)
    expect(await screen.findByRole('status')).toHaveTextContent("Offline: showing the copies saved on this device. Edits are kept here and sync when you're back online.")
    expect(screen.getByText('Alpha')).toBeInTheDocument()

    // Back: the next retry finds the server, and the list is reloaded.
    const fetch = mockFetch({ '/api/health': { status: 'ok' }, '/api/pages': [summary('Beta', 'page')] })
    vi.advanceTimersByTime(15_000)
    expect(await screen.findByText('Beta')).toBeInTheDocument()
    expect(screen.queryByRole('status')).toBeNull()
    expect(fetch.mock.calls.map(([url]) => url)).toContain('/api/health')
    vi.useRealTimers()
  })

  it('syncs edits kept on this device, counts them while offline, and reports problems', async () => {
    vi.useFakeTimers({ toFake: ['setInterval', 'clearInterval'] })
    await queue('Alpha', '- offline edit\n', 'v1')
    await queue('Beta', '- also\n', 'gone')
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => {
        throw new TypeError('Failed to fetch')
      }),
    )
    render(App)
    expect(await screen.findByRole('status')).toHaveTextContent('2 pages are waiting to sync.')

    // Back online: Alpha merges with a conflict, Beta's base is unknown.
    const fetch = mockFetch({
      '/api/health': { status: 'ok' },
      '/api/pages': pages,
      'PUT /api/pages/Alpha': (body: { content: string }) => ({ version: 'v2', content: body.content, path: 'pages/Alpha.md', merged: true, conflict: true, task: null, color: null }),
      'PUT /api/pages/Beta': 409,
    })
    vi.advanceTimersByTime(15_000)
    await waitFor(() => expect(screen.getAllByRole('alert')).toHaveLength(2))
    const alerts = screen.getAllByRole('alert')
    expect(alerts.map((a) => a.textContent?.replace(/\s+/g, ' ').trim())).toEqual([
      'Your offline edit of Alpha conflicted with a change made elsewhere. Both versions are in the page. Dismiss',
      "Couldn't sync Beta: failed with 409. Your edit is kept on this device. Dismiss",
    ])
    expect(within(alerts[0]).getByRole('link', { name: 'Alpha' })).toHaveAttribute('href', '/page/Alpha')
    expect(fetch.mock.calls.filter(([, init]) => init?.method === 'PUT')).toHaveLength(2)
    expect(sync.pending).toBe(1)

    for (const alert of alerts) await fireEvent.click(within(alert).getByRole('button', { name: 'Dismiss' }))
    expect(screen.queryAllByRole('alert')).toHaveLength(0)
    vi.useRealTimers()
  })

  it('syncs at start, and reloads the page list when something was sent', async () => {
    await queue('New page', '- written offline\n', 'v1')
    const fetch = mockFetch({
      '/api/pages': pages,
      'PUT /api/pages/New%20page': (body: { content: string }) => ({ version: 'v2', content: body.content, path: 'pages/New page.md', merged: false, conflict: false, task: null, color: null }),
    })
    render(App)
    await waitFor(() => expect(fetch.mock.calls.filter(([url]) => url === '/api/pages')).toHaveLength(2))
    expect(sync.pending).toBe(0)
    expect(screen.queryByText(/waiting to sync/)).toBeNull()
  })

  it('refreshes and syncs when shown again', async () => {
    mockFetch({ '/api/pages': pages, '/api/today': { date: '2026-12-24' } })
    render(App)
    await screen.findByText('Alpha')
    await waitFor(() => expect(screen.getByText('December 2026')).toBeInTheDocument())
    await allSettled()

    // Meanwhile: a new day, a new page, an edit still here, and one the
    // service worker sent, which conflicted.
    await queue('Alpha', '- waiting\n', 'v1')
    const saved = (content: string, conflict: boolean) => ({ version: 'v2', content, path: 'pages/x.md', merged: conflict, conflict, task: null, color: null })
    await putReceipt({ title: 'Beta', content: '- b\n', at: Date.now(), lineage: 1, result: saved('- b\n', true), reported: false })
    const fetch = mockFetch({
      '/api/pages': [...pages, summary('Gamma', 'page'), summary('2027/01/01', 'journal', '2027-01-01')],
      '/api/today': { date: '2027-01-01' },
      'PUT /api/pages/Alpha': (b: { content: string }) => saved(b.content, false),
    })
    document.dispatchEvent(new Event('visibilitychange'))
    expect(await screen.findByText('Gamma')).toBeInTheDocument()
    expect(await screen.findByRole('alert')).toHaveTextContent('Your offline edit of Beta conflicted')
    await allSettled()
    expect(sync.pending).toBe(0)
    // The new day's journals are kept for offline reading.
    expect(fetch.mock.calls.map(([url]) => url)).toContain('/api/pages/2027%2F01%2F01')
  })

  it('has the service worker take over when it goes to the background with edits waiting', async () => {
    const register = vi.fn(async () => {})
    vi.stubGlobal('navigator', { serviceWorker: { ready: Promise.resolve({ sync: { register } }) } })
    mockFetch({ '/api/pages': pages, 'PUT /api/pages/Alpha': 409 })
    render(App)
    await screen.findByText('Alpha')
    await allSettled()
    const hidden = vi.spyOn(document, 'visibilityState', 'get').mockReturnValue('hidden')
    document.dispatchEvent(new Event('visibilitychange'))
    await new Promise((r) => setTimeout(r))
    expect(register).not.toHaveBeenCalled() // nothing waits
    await queue('Alpha', '- waiting\n', 'v1')
    document.dispatchEvent(new Event('visibilitychange'))
    await waitFor(() => expect(register).toHaveBeenCalledWith('tracker-outbox'))
    hidden.mockRestore()
  })

  it('offers to reload when a new version is ready', async () => {
    mockFetch({ '/api/pages': pages })
    const apply = vi.fn()
    Object.assign(update, { ready: true, apply })
    render(App)
    expect(screen.getByRole('status')).toHaveTextContent('A new version of Tracker is ready.')
    await fireEvent.click(screen.getByRole('button', { name: 'Reload' }))
    expect(apply).toHaveBeenCalled()
    Object.assign(update, { ready: false, apply: () => {} })
  })

  it('leaves clicks that are not links alone', async () => {
    mockFetch({ '/api/pages': pages })
    render(App)
    await fireEvent.click(screen.getByRole('main'))
    expect(window.location.pathname).toBe('/')
  })
})

describe('Privacy mode', () => {
  const page: PageData = {
    ...alphaView,
    content: 'tags:: secret\n\n- one\n\t- one child [[World]]\n- TODO two [[World]]\n- three\n',
    backlinks: [
      { title: 'Beta', kind: 'page', journal_date: null, blocks: [{ line: 1, breadcrumbs: [], text: 'about [[Alpha]]', properties: [] }] },
    ],
  }
  const open = async (path = '/page/Alpha', data = page) => {
    history.replaceState({}, '', path)
    location.path = path
    mockFetch({ '/api/pages': pages, '/api/pages/Alpha': data, '/api/pages/World': { ...page, title: 'World' } })
    const result = render(App)
    await screen.findByRole('heading', { level: 1 })
    return result
  }
  /** What's readable of the properties, top-level points and linked references. */
  const readable = (container: HTMLElement) =>
    [...container.querySelectorAll('.page-props, .blocks.root > .block, .backlink, .raw')]
      .filter((el) => !el.closest('[data-veiled]'))
      .map((el) => el.textContent!.replace(/\s+/g, ' ').trim())
  const button = () => screen.getAllByRole('button', { name: 'Privacy' })[0]

  beforeEach(() => {
    localStorage.clear()
    Object.assign(privacy, { on: false, open: null })
  })
  afterEach(() => Object.assign(privacy, { on: false, open: null }))

  it('blurs everything until something is pressed, then shows only that root', async () => {
    const { container } = await open()
    expect(readable(container)).toHaveLength(5)
    const icon = () => button().querySelector('.icon')!.getAttribute('data-icon')
    expect(icon()).toBe('eye')
    await fireEvent.click(button())
    expect(button()).toHaveAttribute('aria-pressed', 'true')
    expect(icon()).toBe('eye-off')
    expect(localStorage.getItem('tracker:privacy')).toBe('1')
    expect(readable(container)).toEqual([])

    // Pressing a nested point shows its whole root. It doesn't edit or follow the link.
    await fireEvent.click(screen.getAllByRole('link', { name: 'World' })[0])
    expect(readable(container)).toEqual(['one one child World'])
    expect(window.location.pathname).toBe('/page/Alpha')
    expect(screen.queryByRole('textbox')).toBeNull()

    // Another root: the first is blurred again. Its marker isn't switched.
    await fireEvent.click(screen.getByText('TODO'))
    expect(readable(container)).toEqual(['TODO two World'])
    await fireEvent.click(container.querySelector('.page-props')!)
    expect(readable(container)).toEqual(['tags secret'])
    await fireEvent.click(container.querySelector('.backlink')!)
    expect(readable(container)).toEqual(['about Alpha'])

    await fireEvent.click(button())
    expect(readable(container)).toHaveLength(5)
    expect(localStorage.getItem('tracker:privacy')).toBe('0')
  })

  it('keeps the root being edited readable, and follows the cursor to another', async () => {
    const { container } = await open()
    await fireEvent.click(screen.getByText(/one child/))
    // Pressing the button leaves the cursor where it is.
    expect(await fireEvent.mouseDown(button())).toBe(false)
    await fireEvent.click(button())
    expect(readable(container)).toEqual(['one one child [[World]]'])

    await fireEvent.keyDown(screen.getByRole('textbox'), { key: 'ArrowDown' })
    expect(readable(container)).toEqual(['TODO two [[World]]'])
    await fireEvent.keyDown(screen.getByRole('textbox'), { key: 'Escape' })
    expect(readable(container)).toEqual(['TODO two World'])
  })

  it('pressing another root while editing ends the editing and shows that root', async () => {
    const { container } = await open()
    await fireEvent.click(screen.getByText(/one child/))
    await fireEvent.click(button())
    const three = screen.getByText('three')
    // Nothing may move between press and release, so the focus stays until the click.
    expect(await fireEvent.mouseDown(three)).toBe(false)
    expect(screen.getByRole('textbox')).toBeInTheDocument()
    await fireEvent.click(three)
    expect(screen.queryByRole('textbox')).toBeNull()
    expect(readable(container)).toEqual(['three'])
    expect(await fireEvent.mouseDown(three)).toBe(true)
  })

  it('keeps the properties readable while they are edited', async () => {
    const { container } = await open()
    await fireEvent.click(button())
    const props = () => container.querySelector('.page-props')!
    await fireEvent.click(props())
    await fireEvent.click(props())
    expect(screen.getByRole('textbox')).toHaveTextContent('tags:: secret')
    expect(readable(container)).toEqual(['tags:: secret'])
  })

  it('blurs everything again on another page', async () => {
    const { container } = await open()
    await fireEvent.click(button())
    const link = () => screen.getAllByRole('link', { name: 'World' })[0]
    await fireEvent.click(link())
    await fireEvent.click(link())
    expect(await screen.findByRole('heading', { level: 1, name: 'World' })).toBeInTheDocument()
    expect(readable(container)).toEqual([])
  })

  it('blurs the raw view as one piece', async () => {
    const { container } = await open()
    await fireEvent.click(button())
    await fireEvent.click(screen.getByRole('button', { name: 'Raw' }))
    expect(readable(container)).toEqual([])
    await fireEvent.click(container.querySelector('.raw')!)
    expect(readable(container)).toHaveLength(1)
  })

  it("blurs a task's fields in its banner", async () => {
    const { container } = await open('/page/Alpha', {
      ...page,
      content: 'type:: task\nnext:: call\n\n- one\n',
      task: { kind: 'task', state: 'attention', next: 'call', blocker: null, deadline: null, days_left: null, reasons: [] },
    })
    await fireEvent.click(button())
    const fields = container.querySelector('.task-fields')!
    expect(fields).toHaveAttribute('data-veiled')
    await fireEvent.click(fields)
    expect(fields).not.toHaveAttribute('data-veiled')
    expect(screen.queryByRole('textbox')).toBeNull()
  })

  it('is remembered', async () => {
    localStorage.setItem('tracker:privacy', '1')
    vi.resetModules()
    expect((await import('./lib/privacy.svelte')).privacy.on).toBe(true)
  })
})

describe('App on a device that is not approved', () => {
  it('shows only the access-denied screen, with the code and the command', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => new Response(JSON.stringify({ error: 'device not allowed', code: 'K7QM3P' }), { status: 403 })),
    )
    render(App)
    expect(await screen.findByRole('heading', { name: 'Access denied' })).toBeInTheDocument()
    expect(screen.getByText('K7QM3P')).toBeInTheDocument()
    expect(screen.getByText('tracker devices allow K7QM3P --name NAME')).toBeInTheDocument()
    expect(screen.queryByRole('navigation')).not.toBeInTheDocument()
  })
})
