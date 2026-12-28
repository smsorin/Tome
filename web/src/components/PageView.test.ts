import { currentCompletions, startCompletion } from '@codemirror/autocomplete'
import { EditorView } from '@codemirror/view'
import { fireEvent, render, screen, waitFor } from '@testing-library/svelte'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { PageData as View, SaveResult } from '../lib/api'
import type { TaskInfo } from '../lib/bindings/TaskInfo'
import { refresh } from '../lib/changes.svelte'
import { connection } from '../lib/connection.svelte'
import { recall } from '../lib/offline'
import { pendingFor, queue } from '../lib/outbox.svelte'
import { loadPages, pageList } from '../lib/pages.svelte'
import { privacy } from '../lib/privacy.svelte'
import { location } from '../lib/router.svelte'
import { mockFetch } from '../test/fetch'
import PageView from './PageView.svelte'

const view = (over: Partial<View> = {}): View => ({
  version: 'v1',
  title: 'Project Alpha',
  kind: 'page',
  path: 'pages/Project Alpha.md',
  journal_date: null,
  color: null,
  aliases: ['Alpha'],
  task: null,
  blocks: 0,
  content:
    'alias:: Alpha\ntags:: project, [[Big Ideas]]\n\n- DONE ship #v1\n\t- child with **bold** and [[Other]]\n\t  owner:: [[Bob]]\n- TODO next\n- CANCELED dropped\n',
  backlinks: [
    {
      title: '2026/12/24',
      kind: 'journal',
      journal_date: '2026-12-24',
      blocks: [
        { line: 3, breadcrumbs: ['Morning', 'Planning'], text: 'about [[Alpha]]', properties: [] },
        { line: 4, breadcrumbs: ['DONE see [[Elsewhere]]'], text: 'x [[Alpha]]', properties: [] },
        { line: 5, breadcrumbs: [], text: '', properties: [['tags', 'project-alpha']] },
      ],
    },
  ],
  ...over,
})

beforeEach(() => localStorage.clear())

/** The CodeMirror view behind the editor labelled `name`. */
async function editor(name = 'Edit block'): Promise<EditorView> {
  const box = await screen.findByRole('textbox', { name })
  return EditorView.findFromDOM(box.closest('.cm-editor') as HTMLElement)!
}

function type(ed: EditorView, text: string) {
  ed.dispatch(ed.state.replaceSelection(text))
}

function cursorTo(ed: EditorView, pos: number) {
  ed.dispatch({ selection: { anchor: pos } })
}

const press = (ed: EditorView, key: string, shiftKey = false) => fireEvent.keyDown(ed.contentDOM, { key, shiftKey })

/** A PUT handler that saves whatever was sent. */
const accept = (path = 'pages/Project Alpha.md') => (body: unknown) =>
  ({ version: 'v2', content: (body as { content: string }).content, path, merged: false, conflict: false, task: null, color: null }) satisfies SaveResult

/** The content of the n-th PUT. */
function sent(fetch: ReturnType<typeof mockFetch>, n = 0): { content: string; base_version: string } {
  const puts = fetch.mock.calls.filter(([, init]) => init?.method === 'PUT')
  return JSON.parse(puts[n][1]!.body as string)
}

const puts = (fetch: ReturnType<typeof mockFetch>) => fetch.mock.calls.filter(([, init]) => init?.method === 'PUT').length

const blockBody = (container: HTMLElement, text: string) =>
  [...container.querySelectorAll('.block-body')].find((b) => b.textContent?.replace(/\s+/g, ' ').trim() === text) as HTMLElement
afterEach(() => vi.unstubAllGlobals())

describe('PageView', () => {
  it('renders title, properties, outline and backlinks', async () => {
    mockFetch({ '/api/pages/Project%20Alpha': view() })
    const { container } = render(PageView, { title: 'Project Alpha' })

    expect(await screen.findByRole('heading', { level: 1, name: 'Project Alpha' })).toBeInTheDocument()
    expect(document.title).toBe('Project Alpha · Tome')
    expect(screen.getByText('Also known as Alpha')).toBeInTheDocument()

    // Page properties: tags become links.
    expect(screen.getByRole('link', { name: 'Big Ideas' })).toHaveAttribute('href', '/page/Big%20Ideas')

    // Outline: nesting, markers, tags, inline markdown, block properties.
    const blocks = container.querySelectorAll('.blocks.root > .block')
    expect(blocks).toHaveLength(3)
    expect(blocks[0].querySelector('.marker')).toHaveTextContent('DONE')
    expect(blocks[0].querySelector('.block-content')).toHaveClass('done')
    expect(blocks[1].querySelector('.block-content')).not.toHaveClass('done')
    expect(blocks[2].querySelector('.block-content')).toHaveClass('done')
    expect(screen.getByRole('link', { name: '#v1' })).toHaveClass('tag')
    expect(blocks[0].querySelector('.blocks strong')).toHaveTextContent('bold')
    expect(screen.getByRole('link', { name: 'Bob' })).toHaveAttribute('href', '/page/Bob')

    // Backlinks.
    expect(screen.getByRole('heading', { name: '3 Linked references' })).toBeInTheDocument()
    // Breadcrumbs render inline markdown (links), without task markers.
    expect(screen.getByRole('link', { name: 'Elsewhere' })).toBeInTheDocument()
    expect(container.querySelectorAll('.breadcrumbs')[1].textContent).not.toContain('DONE')
    expect(screen.getByRole('link', { name: '2026/12/24' })).toHaveAttribute('href', '/page/2026%2F12%2F24')
    const crumbs = container.querySelector('.breadcrumbs')!
    expect(crumbs.textContent!.replace(/\s+/g, '')).toBe('Morning›Planning')
    expect(crumbs.querySelector('a')).toBeNull()
    expect(screen.getByRole('link', { name: 'project-alpha' })).toBeInTheDocument()
  })

  describe('renaming', () => {
    const start = async () => {
      render(PageView, { title: 'Project Alpha' })
      await fireEvent.click(await screen.findByRole('button', { name: 'Project Alpha' }))
      return screen.getByRole('textbox', { name: 'Title' })
    }

    it('saves first, renames the page and goes there', async () => {
      const fetch = mockFetch({
        '/api/pages/Project%20Alpha': view(),
        'PUT /api/pages/Project%20Alpha': accept(),
        'PUT /api/rename/Project%20Alpha': ({ title }: { title: string }) => view({ title }),
      })
      const { container } = render(PageView, { title: 'Project Alpha' })
      await fireEvent.click(await screen.findByText('dropped'))
      type(await editor(), '!')
      await fireEvent.click(screen.getByRole('button', { name: 'Project Alpha' }))
      const input = screen.getByRole('textbox', { name: 'Title' })
      expect(input).toHaveFocus()
      expect(input).toHaveValue('Project Alpha')
      expect(screen.getByText('The links to it on 1 page are changed too.')).toBeInTheDocument()
      await fireEvent.input(input, { target: { value: ' Project Beta ' } })
      await fireEvent.submit(container.querySelector('form')!)
      await waitFor(() => expect(location.path).toBe('/page/Project%20Beta'))
      expect(fetch.mock.calls.filter(([, init]) => init?.method === 'PUT').map(([url]) => url)).toEqual([
        '/api/pages/Project%20Alpha',
        '/api/rename/Project%20Alpha',
      ])
      expect(sent(fetch, 1)).toEqual({ title: 'Project Beta' })
      expect(await recall('/api/pages/project%20alpha')).toBeUndefined()
      expect(screen.queryByRole('textbox', { name: 'Title' })).toBeNull()
    })

    it('says why it was refused, and can be cancelled', async () => {
      mockFetch({ '/api/pages/Project%20Alpha': view({ backlinks: [] }), 'PUT /api/rename/Project%20Alpha': 409 })
      const input = await start()
      expect(screen.getByText('No page links to it.')).toBeInTheDocument()
      await fireEvent.input(input, { target: { value: 'Taken' } })
      await fireEvent.click(screen.getByRole('button', { name: 'Rename' }))
      expect(await screen.findByRole('alert')).toHaveTextContent('Not renamed: failed with 409')
      expect(input).toHaveValue('Taken')
      await fireEvent.keyDown(input, { key: 'Escape' })
      // The same title is no change.
      await fireEvent.keyDown(screen.getByRole('button', { name: 'Project Alpha' }), { key: 'Enter' })
      await fireEvent.click(screen.getByRole('button', { name: 'Rename' }))
      await fireEvent.click(screen.getByRole('button', { name: 'Project Alpha' }))
      await fireEvent.click(screen.getByRole('button', { name: 'Cancel' }))
      expect(screen.getByRole('heading', { level: 1, name: 'Project Alpha' })).toBeInTheDocument()
    })

    it("doesn't while the page can't be saved", async () => {
      const fetch = mockFetch({ '/api/pages/Project%20Alpha': view(), 'PUT /api/pages/Project%20Alpha': 500 })
      render(PageView, { title: 'Project Alpha' })
      await fireEvent.click(await screen.findByText('dropped'))
      type(await editor(), '!')
      await fireEvent.click(screen.getByRole('button', { name: 'Project Alpha' }))
      await fireEvent.input(screen.getByRole('textbox', { name: 'Title' }), { target: { value: 'B' } })
      await fireEvent.click(screen.getByRole('button', { name: 'Rename' }))
      expect(await screen.findByRole('alert')).toHaveTextContent("last changes couldn't be saved")
      expect(fetch.mock.calls.some(([url]) => url.startsWith('/api/rename'))).toBe(false)
    })

    it("isn't offered for journals", async () => {
      mockFetch({ '/api/pages/2026%2F12%2F24': view({ title: '2026/12/24', kind: 'journal' }) })
      render(PageView, { title: '2026/12/24' })
      await screen.findByRole('heading', { level: 1, name: '2026/12/24' })
      expect(screen.queryByRole('button', { name: '2026/12/24' })).toBeNull()
    })

    it('leads on from the old name', async () => {
      mockFetch({ '/api/pages/Old': view({ title: 'Old', path: null, content: '', aliases: [], backlinks: [], renamed_to: 'New' }) })
      render(PageView, { title: 'Old' })
      expect(await screen.findByRole('link', { name: 'New' })).toHaveAttribute('href', '/page/New')
    })

    it('goes on under the new name when it was renamed elsewhere', async () => {
      const fetch = mockFetch({
        '/api/pages/Project%20Alpha': view(),
        'PUT /api/pages/Project%20Alpha': (body: unknown) => ({ ...accept('pages/New.md')(body), renamed_to: 'New' }),
        'PUT /api/pages/New': accept('pages/New.md'),
      })
      render(PageView, { title: 'Project Alpha' })
      await fireEvent.click(await screen.findByText('dropped'))
      const ed = await editor()
      type(ed, '!')
      window.dispatchEvent(new Event('pagehide'))
      expect(await screen.findByRole('heading', { level: 1, name: 'New' })).toBeInTheDocument()
      expect(ed.contentDOM).toHaveFocus() // still being edited
      type(ed, '?')
      await press(ed, 'Escape')
      await waitFor(() => expect(puts(fetch)).toBe(2))
      expect(fetch.mock.calls.at(-1)![0]).toBe('/api/pages/New')
      expect(await recall<View>('/api/pages/new')).toMatchObject({ title: 'New' })
    })
  })

  it('toggles raw view and remembers it per page', async () => {
    mockFetch({ '/api/pages/Project%20Alpha': view() })
    const { container, unmount } = render(PageView, { title: 'Project Alpha' })
    const toggle = await screen.findByRole('button', { name: 'Raw' })

    await fireEvent.click(toggle)
    expect(container.querySelector('.raw')).not.toBeNull()
    expect((await editor('Edit page')).state.doc.toString()).toBe(view().content)
    expect(toggle).toHaveTextContent('Rendered')
    expect(toggle).toHaveAttribute('aria-pressed', 'true')
    expect(localStorage.getItem('tracker:raw:project alpha')).toBe('1')
    unmount()

    render(PageView, { title: 'Project Alpha' })
    const again = await screen.findByRole('button', { name: 'Rendered' })
    await fireEvent.click(again)
    expect(localStorage.getItem('tracker:raw:project alpha')).toBe('0')
  })

  it('shows pages that do not exist yet, with their backlinks', async () => {
    const missing = view({ title: 'Deep Work', path: null, aliases: [], content: '' })
    mockFetch({ '/api/pages/Deep%20Work': missing })
    render(PageView, { title: 'Deep Work' })
    expect(await screen.findByRole('button', { name: /This page doesn't exist yet/ })).toBeInTheDocument()
    expect(screen.queryByText(/Also known as/)).not.toBeInTheDocument()
    expect(screen.getByRole('heading', { name: '3 Linked references' })).toBeInTheDocument()
  })

  it('renders text before the first bullet without a bullet', async () => {
    mockFetch({ '/api/pages/Notes': view({ title: 'Notes', content: '# Heading\n\nIntro\n- first bullet\n' }) })
    const { container } = render(PageView, { title: 'Notes' })
    await screen.findByRole('heading', { level: 1, name: 'Notes' })
    const items = container.querySelectorAll('.blocks.root > .block')
    expect(items[0]).toHaveClass('preamble')
    expect(items[1]).not.toHaveClass('preamble')
  })

  it('omits the backlinks section when there are none, and says "1 reference"', async () => {
    mockFetch({
      '/api/pages/A': view({ title: 'A', backlinks: [] }),
      '/api/pages/B': view({
        title: 'B',
        backlinks: [{ title: 'X', kind: 'page', journal_date: null, blocks: [view().backlinks[0].blocks[0]] }],
      }),
    })
    const { container, unmount } = render(PageView, { title: 'A' })
    await screen.findByRole('heading', { name: 'A' })
    expect(container.querySelector('.backlinks')).toBeNull()
    unmount()
    render(PageView, { title: 'B' })
    expect(await screen.findByRole('heading', { name: '1 Linked reference' })).toBeInTheDocument()
  })

  it('shows a task banner and hides task properties from the property box', async () => {
    mockFetch({
      '/api/pages/T': view({
        title: 'T',
        aliases: [],
        content: 'type:: task\nnext:: call [[Bob]]\ndeadline:: 2026-12-31\ncolor:: red\n\n- notes\n',
        task: { kind: 'task', state: 'waiting', next: 'call [[Bob]]', blocker: null, deadline: '2026-12-31', days_left: 7, reasons: [] },
        backlinks: [],
      }),
    })
    const { container } = render(PageView, { title: 'T' })
    const banner = await screen.findByRole('region', { name: 'Task' })
    expect(banner).toHaveClass('state-waiting')
    expect(banner).toHaveTextContent('TASK')
    expect(banner).toHaveTextContent('Waiting')
    expect(banner).toHaveTextContent('in 7 days')
    expect(screen.getByRole('link', { name: 'Bob' })).toBeInTheDocument()
    const props = container.querySelector('.page-props')!
    expect(props).toHaveTextContent('color')
    expect(props).not.toHaveTextContent('deadline')
  })

  it("shows a journal's day color in its header, and follows edits of it", async () => {
    const day = view({ title: '2026/12/11', kind: 'journal', path: 'journals/2026_12_11.md', aliases: [], backlinks: [] })
    pageList.pages = [
      { id: '2026/12/11', title: '2026/12/11', kind: 'journal', path: 'journals/2026_12_11.md', journal_date: '2026-12-11', color: '#d97706', edited: 0, mentioned: null },
    ]
    mockFetch({
      '/api/pages/2026%2F12%2F11': { ...day, content: 'color:: #d97706\n\n- party\n', color: '#d97706' },
      'PUT /api/pages/2026%2F12%2F11': (body: unknown) => ({ ...accept('journals/2026_12_11.md')(body), color: null }),
    })
    render(PageView, { title: '2026/12/11' })
    const header = (await screen.findByRole('heading', { name: '2026/12/11' })).closest('header')!
    expect(header).toHaveClass('day-colored')
    expect(header.style.getPropertyValue('--day')).toBe('#d97706')

    // Removing the color: the header and the sidebar's calendar lose it.
    await fireEvent.click(document.querySelector('.page-props')!)
    const ed = await editor()
    ed.dispatch({ changes: { from: 0, to: ed.state.doc.length, insert: 'tags:: party' } })
    await press(ed, 'Escape')
    await waitFor(() => expect(header).not.toHaveClass('day-colored'))
    expect(header.style.getPropertyValue('--day')).toBe('')
    expect(pageList.pages[0].color).toBeNull()
    // Just edited, for the Recent order.
    expect(pageList.pages[0].edited).toBeGreaterThan(Date.now() / 1000 - 60)
  })

  it('badges links to tasks as soon as the task names are known', async () => {
    mockFetch({ '/api/pages/Project%20Alpha': view(), '/api/pages': [], '/api/task-names': { other: 'task', project: 'task', '2026/12/24': 'task' } })
    const { container } = render(PageView, { title: 'Project Alpha' })
    await screen.findByRole('heading', { level: 1 })
    const badged = () => [...container.querySelectorAll('.to-task')].map((a) => a.textContent)
    expect(badged()).toEqual([])
    await loadPages()
    // A page property, a link in a block, and a linked reference's page.
    await waitFor(() => expect(badged()).toEqual(['project', 'Other', '2026/12/24']))
    pageList.tasks = new Map()
  })

  it('reloads the task names when a page becomes a task', async () => {
    const task: TaskInfo = { kind: 'task', state: 'attention', next: null, blocker: null, deadline: null, days_left: null, reasons: ['no_next_step', 'no_deadline'] }
    const fetch = mockFetch({
      '/api/pages/A': view({ title: 'A', aliases: [], content: 'type:: x\n\n- see [[A]]\n', backlinks: [] }),
      'PUT /api/pages/A': (body: unknown) => ({ ...accept('pages/A.md')(body), task }),
      '/api/pages': [],
      '/api/task-names': { a: 'task' },
    })
    const { container } = render(PageView, { title: 'A' })
    await screen.findByRole('heading', { level: 1 })
    await fireEvent.click(document.querySelector('.page-props')!)
    const ed = await editor()
    ed.dispatch({ changes: { from: 0, to: ed.state.doc.length, insert: 'type:: task' } })
    await press(ed, 'Escape')
    await waitFor(() => expect(container.querySelector('.to-task')).toHaveTextContent('A'))
    expect(fetch.mock.calls.filter(([url]) => url === '/api/task-names')).toHaveLength(1)
    pageList.tasks = new Map()
  })

  it('edits the task from its banner and updates the banner on save', async () => {
    const content = 'type:: task\nnext:: call [[Bob]]\ndeadline:: 2026-12-31\n\n- notes\n'
    const waiting: TaskInfo = { kind: 'task', state: 'waiting', next: 'call [[Bob]]', blocker: null, deadline: '2026-12-31', days_left: 7, reasons: [] }
    const fetch = mockFetch({
      '/api/pages/T': view({ title: 'T', aliases: [], content, task: waiting, backlinks: [] }),
      'PUT /api/pages/T': (body: unknown) => ({
        ...accept('pages/T.md')(body),
        task: { kind: 'task', state: 'attention', next: null, blocker: null, deadline: '2026-12-31', days_left: 7, reasons: ['no_next_step'] },
      }),
    })
    render(PageView, { title: 'T' })
    const banner = await screen.findByRole('region', { name: 'Task' })

    // A click on a link in the banner follows it; one on a field edits that property.
    await fireEvent.click(screen.getByRole('link', { name: 'Bob' }))
    expect(screen.queryByRole('textbox')).toBeNull()
    await fireEvent.click(banner.querySelector('dd[data-key="deadline"]')!)
    let ed = await editor()
    expect(screen.queryByRole('region', { name: 'Task' })).toBeNull()
    expect(ed.state.doc.toString()).toBe('type:: task\nnext:: call [[Bob]]\ndeadline:: 2026-12-31')
    expect(ed.state.selection.main.head).toBe(ed.state.doc.length)
    await press(ed, 'Escape')
    expect(puts(fetch)).toBe(0)

    await fireEvent.click(screen.getByRole('region', { name: 'Task' }).querySelector('dt[data-key="next"]')!)
    ed = await editor()
    expect(ed.state.selection.main.head).toBe('type:: task\nnext:: call [[Bob]]'.length)
    ed.dispatch({ changes: { from: 'type:: task\n'.length, to: 'type:: task\nnext:: call [[Bob]]\n'.length } })
    await press(ed, 'Escape')

    await waitFor(() => expect(screen.getByRole('status')).toHaveTextContent('Saved'))
    expect(sent(fetch).content).toBe('type:: task\ndeadline:: 2026-12-31\n\n- notes\n')
    const updated = screen.getByRole('region', { name: 'Task' })
    expect(updated).toHaveTextContent('Needs attention')
    expect(updated).toHaveTextContent('No next step')

    // Elsewhere in the banner: the cursor goes to the end of the properties.
    await fireEvent.click(updated.querySelector('.task-label')!)
    ed = await editor()
    expect(ed.state.selection.main.head).toBe(ed.state.doc.length)
  })

  describe('a deadline typed in words', () => {
    const inDays = (days: number) => {
      const d = new Date()
      d.setDate(d.getDate() + days)
      return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`
    }
    const task: TaskInfo = { kind: 'task', state: 'attention', next: null, blocker: null, deadline: null, days_left: null, reasons: ['no_deadline'] }
    const open = (content = 'type:: task\ndeadline::\n\n- notes\n') => {
      const fetch = mockFetch({
        '/api/pages/T': view({ title: 'T', aliases: [], content, task, backlinks: [] }),
        'PUT /api/pages/T': (body: unknown) => ({ ...accept('pages/T.md')(body), task }),
      })
      render(PageView, { title: 'T' })
      return fetch
    }

    it('is saved as a date, while the editor keeps the words until it is left', async () => {
      const fetch = open()
      await fireEvent.click((await screen.findByRole('region', { name: 'Task' })).querySelector('dd[data-key="deadline"]')!)
      let ed = await editor()
      type(ed, ' in 20 days')
      await waitFor(() => expect(puts(fetch)).toBe(1), { timeout: 2000 })
      const saved = `type:: task\ndeadline:: ${inDays(20)}\n\n- notes\n`
      expect(sent(fetch).content).toBe(saved)
      expect(ed.state.doc.toString()).toBe('type:: task\ndeadline:: in 20 days')

      await press(ed, 'Escape')
      await fireEvent.click(screen.getByRole('region', { name: 'Task' }))
      ed = await editor()
      expect(ed.state.doc.toString()).toBe(`type:: task\ndeadline:: ${inDays(20)}`)
      await press(ed, 'Escape')
      expect(puts(fetch)).toBe(1)
    })

    it('is saved as a date from the raw view too, and shown as one after it', async () => {
      const fetch = open()
      await fireEvent.click(await screen.findByRole('button', { name: 'Raw' }))
      let ed = await editor('Edit page')
      cursorTo(ed, 'type:: task\ndeadline::'.length)
      type(ed, ' tomorrow')
      await waitFor(() => expect(puts(fetch)).toBe(1), { timeout: 2000 })
      const saved = `type:: task\ndeadline:: ${inDays(1)}\n\n- notes\n`
      expect(sent(fetch).content).toBe(saved)
      expect(ed.state.doc.toString()).toContain('tomorrow')
      await fireEvent.click(screen.getByRole('button', { name: 'Rendered' }))
      await fireEvent.click(screen.getByRole('button', { name: 'Raw' }))
      ed = await editor('Edit page')
      expect(ed.state.doc.toString()).toBe(saved)
    })

    it('stays as it is when it was there before and something else is edited', async () => {
      const fetch = open('type:: task\ndeadline:: next week\n\n- notes\n')
      await fireEvent.click(await screen.findByText('notes'))
      const ed = await editor()
      type(ed, '!')
      await press(ed, 'Escape')
      await waitFor(() => expect(puts(fetch)).toBe(1))
      expect(sent(fetch).content).toMatch(/^type:: task\ndeadline:: next week\n\n- .*!.*\n$/)
    })
  })

  describe('Mark done and Reopen', () => {
    const content = 'type:: task\n\n- a\n'
    const open: TaskInfo = { kind: 'task', state: 'attention', next: null, blocker: null, deadline: null, days_left: null, reasons: ['no_next_step', 'no_deadline'] }
    const task = view({ title: 'T', path: 'pages/T.md', aliases: [], content, task: open, backlinks: [] })
    const moved = { ...task, version: 'v3', path: 'done/T.md', task: { ...open, state: 'done', reasons: [] } }
    const save = (body: unknown) => ({ ...accept('pages/T.md')(body), task: open })
    const button = () => screen.findByRole('button', { name: 'Mark done' })

    it('saves what is being typed, then moves the task', async () => {
      const fetch = mockFetch({ '/api/pages/T': task, 'PUT /api/pages/T': save, 'PUT /api/done/T': moved, '/api/pages': [], '/api/task-names': {} })
      const { container } = render(PageView, { title: 'T' })
      await screen.findByText('a')
      await fireEvent.click(blockBody(container, 'a'))
      type(await editor(), '!')
      await fireEvent.click(await button())
      await waitFor(() => expect(screen.getByRole('region', { name: 'Task' })).toHaveTextContent('Done'))
      expect(screen.queryByRole('button', { name: 'Mark done' })).toBeNull()
      expect(screen.queryByRole('textbox')).toBeNull()
      const urls = fetch.mock.calls.filter(([, init]) => init?.method === 'PUT').map(([url]) => url)
      expect(urls).toEqual(['/api/pages/T', '/api/done/T'])
      expect(sent(fetch).content).toBe('type:: task\n\n- a!\n')
      expect(await recall<View>('/api/pages/t')).toMatchObject({ path: 'done/T.md', version: 'v3' })
      await waitFor(() => expect(fetch).toHaveBeenCalledWith('/api/pages', expect.anything()))
    })

    it('reopens a done task, or says why not', async () => {
      const routes: Record<string, unknown> = { '/api/pages/T': moved, 'PUT /api/open/T': 409, '/api/pages': [], '/api/task-names': {} }
      mockFetch(routes)
      render(PageView, { title: 'T' })
      const reopen = await screen.findByRole('button', { name: 'Reopen' })
      await fireEvent.click(reopen)
      expect(await screen.findByRole('alert')).toHaveTextContent('Not reopened: failed with 409')
      routes['PUT /api/open/T'] = { ...task, version: 'v4' }
      await fireEvent.click(reopen)
      expect(await button()).toBeEnabled()
      expect(screen.getByRole('region', { name: 'Task' })).toHaveTextContent('Needs attention')
      expect(screen.queryByRole('alert')).toBeNull()
    })

    it('says why it was refused, and stays open', async () => {
      mockFetch({ '/api/pages/T': task, 'PUT /api/done/T': 409 })
      render(PageView, { title: 'T' })
      await fireEvent.click(await button())
      expect(await screen.findByRole('alert')).toHaveTextContent('Not marked done: failed with 409')
      expect(await button()).toBeEnabled()
    })

    it("isn't done when the last edit can't be saved, or offline", async () => {
      const fetch = mockFetch({ '/api/pages/T': task, 'PUT /api/pages/T': 500, 'PUT /api/done/T': moved })
      const { container } = render(PageView, { title: 'T' })
      await screen.findByText('a')
      await fireEvent.click(blockBody(container, 'a'))
      type(await editor(), '!')
      await fireEvent.click(await button())
      expect(await screen.findByText('Not saved: failed with 500')).toBeInTheDocument()
      await waitFor(async () => expect(await button()).toBeEnabled())
      expect(fetch.mock.calls.map(([url]) => url)).not.toContain('/api/done/T')
      connection.online = false
      await waitFor(async () => expect(await button()).toBeDisabled())
      connection.online = true
    })
  })

  it('does not edit from the banner after selecting text or in the raw view', async () => {
    mockFetch({
      '/api/pages/T': view({
        title: 'T', aliases: [], backlinks: [],
        content: 'type:: task\n\n- notes\n',
        task: { kind: 'task', state: 'attention', next: null, blocker: null, deadline: null, days_left: null, reasons: ['no_next_step', 'no_deadline'] },
      }),
    })
    render(PageView, { title: 'T' })
    const banner = await screen.findByRole('region', { name: 'Task' })
    vi.stubGlobal('getSelection', () => ({ toString: () => 'TASK' }))
    await fireEvent.click(banner)
    vi.unstubAllGlobals()
    expect(screen.queryByRole('textbox')).toBeNull()
    await fireEvent.click(screen.getByRole('button', { name: 'Raw' }))
    await fireEvent.click(screen.getByRole('region', { name: 'Task' }))
    expect(screen.queryByRole('textbox', { name: 'Edit block' })).toBeNull()
  })

  it('shows missing task fields and reasons; done tasks keep their properties box clean', async () => {
    mockFetch({
      '/api/pages/T': view({
        title: 'T',
        aliases: [],
        content: 'type:: task\ndeadline:: soon\n\n- x\n',
        task: { kind: 'task', state: 'attention', next: null, blocker: null, deadline: 'soon', days_left: null, reasons: ['no_next_step', 'invalid_deadline'] },
        backlinks: [],
      }),
      '/api/pages/D': view({
        title: 'D',
        aliases: [],
        content: 'type:: task\n\n- x\n',
        task: { kind: 'task', state: 'done', next: null, blocker: null, deadline: null, days_left: null, reasons: [] },
        backlinks: [],
      }),
    })
    const { container, unmount } = render(PageView, { title: 'T' })
    const banner = await screen.findByRole('region', { name: 'Task' })
    expect(banner).toHaveTextContent('Needs attention')
    expect(banner).toHaveTextContent('No next step')
    expect(banner).toHaveTextContent('Deadline is not a date')
    expect(banner).toHaveTextContent('soon')
    expect(container.querySelector('.relative')).toBeNull()
    unmount()

    const done = render(PageView, { title: 'D' })
    const doneBanner = await screen.findByRole('region', { name: 'Task' })
    expect(doneBanner).toHaveClass('state-done')
    expect(doneBanner.querySelectorAll('.missing')).toHaveLength(2)
    expect(done.container.querySelector('.page-props')).toBeNull()
  })

  const withTask = (title: string, properties: string, task: TaskInfo) =>
    view({ title, aliases: [], backlinks: [], content: `${properties}\n\n- x\n`, task })

  it('shows what blocks a task, and not that the rest is missing', async () => {
    const task: TaskInfo = { kind: 'task', state: 'blocked', next: null, blocker: '[[Bob]] is away', deadline: null, days_left: null, reasons: [] }
    mockFetch({ '/api/pages/T': withTask('T', 'type:: task\nblocker:: [[Bob]] is away\ncolor:: red', task) })
    const { container } = render(PageView, { title: 'T' })
    const banner = await screen.findByRole('region', { name: 'Task' })
    expect(banner).toHaveClass('state-blocked')
    expect(banner).toHaveTextContent('Blocked')
    expect(screen.getByRole('link', { name: 'Bob' })).toBeInTheDocument()
    expect([...banner.querySelectorAll('dt')].map((e) => e.textContent)).toEqual(['Blocker'])
    expect(container.querySelector('.page-props')).not.toHaveTextContent('blocker')

    await fireEvent.click(banner.querySelector('dd[data-key="blocker"]')!)
    expect((await editor()).state.selection.main.head).toBe('type:: task\nblocker:: [[Bob]] is away'.length)
  })

  it('shows a blocker together with a next step and a deadline', async () => {
    const task: TaskInfo = { kind: 'task', state: 'blocked', next: 'call', blocker: 'Bob', deadline: '2026-12-31', days_left: 7, reasons: [] }
    mockFetch({ '/api/pages/T': withTask('T', 'type:: task', task) })
    render(PageView, { title: 'T' })
    const banner = await screen.findByRole('region', { name: 'Task' })
    expect([...banner.querySelectorAll('dt')].map((e) => e.textContent)).toEqual(['Blocker', 'Next', 'Deadline'])
    expect(banner).toHaveTextContent('in 7 days')
  })

  it('shows how many others a task blocks', async () => {
    const task: TaskInfo = { kind: 'task', state: 'waiting', next: 'call', blocker: null, deadline: '2026-12-31', days_left: 7, reasons: [] }
    mockFetch({
      '/api/pages/T': { ...withTask('T', 'type:: task', task), blocks: 3 },
      '/api/pages/U': withTask('U', 'type:: task', task),
    })
    const { unmount } = render(PageView, { title: 'T' })
    expect(await screen.findByRole('region', { name: 'Task' })).toHaveTextContent('Blocks 3 others')
    unmount()
    render(PageView, { title: 'U' })
    expect(await screen.findByRole('region', { name: 'Task' })).not.toHaveTextContent('Blocks')
  })

  describe('a task without a blocker', () => {
    const waiting: TaskInfo = { kind: 'task', state: 'waiting', next: 'call', blocker: null, deadline: '2026-12-31', days_left: 7, reasons: [] }
    const properties = 'type:: task\nnext:: call\ndeadline:: 2026-12-31'
    const open = async () => {
      const fetch = mockFetch({
        '/api/pages/T': withTask('T', properties, waiting),
        'PUT /api/pages/T': (body: unknown) => ({
          ...accept('pages/T.md')(body),
          task: { ...waiting, state: 'blocked', blocker: 'the permit' },
        }),
      })
      render(PageView, { title: 'T' })
      const banner = await screen.findByRole('region', { name: 'Task' })
      return { fetch, banner }
    }
    const clickBlocker = (banner: HTMLElement) => fireEvent.click(banner.querySelector('dd[data-key="blocker"]')!)

    it('shows that it can have one, and adds it with a click', async () => {
      const { fetch, banner } = await open()
      expect([...banner.querySelectorAll('dt')].map((e) => e.textContent)).toEqual(['Blocker', 'Next', 'Deadline'])
      expect(banner.querySelector('dd[data-key="blocker"]')).toHaveTextContent('—')
      await clickBlocker(banner)
      const ed = await editor()
      expect(ed.state.doc.toString()).toBe(`${properties}\nblocker:: `)
      expect(ed.state.selection.main.head).toBe(ed.state.doc.length)
      type(ed, 'the permit')
      await press(ed, 'Escape')
      await waitFor(() => expect(puts(fetch)).toBe(1))
      expect(sent(fetch).content).toBe(`${properties}\nblocker:: the permit\n\n- x\n`)
      await waitFor(() => expect(screen.getByRole('region', { name: 'Task' })).toHaveTextContent('Blocked'))
    })

    it('shows what changed elsewhere once the empty field is left', async () => {
      const { banner } = await open()
      await clickBlocker(banner)
      await editor()
      mockFetch({ '/api/pages/T': { ...withTask('T', properties, waiting), version: 'v9', content: `${properties}\n\n- y\n` } })
      refresh.count++
      await new Promise((r) => setTimeout(r, 400))
      expect(screen.queryByText('y')).toBeNull()
      await press(await editor(), 'Escape')
      expect(await screen.findByText('y')).toBeInTheDocument()
      expect(screen.queryByRole('textbox')).toBeNull()
    })

    it('leaves the file alone when nothing is typed', async () => {
      const { fetch, banner } = await open()
      await clickBlocker(banner)
      await press(await editor(), 'Escape')
      // Also when going on to the next block with the arrow key, and typing there.
      await clickBlocker(screen.getByRole('region', { name: 'Task' }))
      await press(await editor(), 'ArrowDown')
      await waitFor(async () => expect((await editor()).state.doc.toString()).toBe('x'))
      expect(puts(fetch)).toBe(0)
      type(await editor(), '!')
      await press(await editor(), 'Escape')
      await waitFor(() => expect(puts(fetch)).toBe(1))
      expect(sent(fetch).content).toBe(`${properties}\n\n- !x\n`)
    })
  })

  it('shows a spark without asking for anything', async () => {
    const task: TaskInfo = { kind: 'spark', state: 'idea', next: null, blocker: null, deadline: null, days_left: null, reasons: [] }
    mockFetch({ '/api/pages/S': withTask('S', 'type:: spark', task) })
    render(PageView, { title: 'S' })
    const banner = await screen.findByRole('region', { name: 'Spark' })
    expect(banner).toHaveTextContent('SPARK')
    expect(banner).toHaveTextContent('Idea')
    expect(banner.querySelector('dl')).toBeNull()
    expect(screen.getByRole('button', { name: 'Mark done' })).toBeInTheDocument()
  })

  it('changes the badge on links when a task becomes a spark', async () => {
    const task: TaskInfo = { kind: 'task', state: 'blocked', next: null, blocker: 'x', deadline: null, days_left: null, reasons: [] }
    const names: Record<string, string> = { a: 'task' }
    mockFetch({
      '/api/pages/A': view({ title: 'A', aliases: [], content: 'type:: task\n\n- see [[A]]\n', task, backlinks: [] }),
      'PUT /api/pages/A': (body: unknown) => {
        names.a = 'spark'
        return { ...accept('pages/A.md')(body), task: { ...task, kind: 'spark', state: 'idea' } }
      },
      '/api/pages': [],
      '/api/task-names': names,
    })
    await loadPages()
    const { container } = render(PageView, { title: 'A' })
    const banner = await screen.findByRole('region', { name: 'Task' })
    expect(container.querySelector('.to-task')).toHaveTextContent('A')
    await fireEvent.click(banner)
    const ed = await editor()
    ed.dispatch({ changes: { from: 0, to: ed.state.doc.length, insert: 'type:: spark' } })
    await press(ed, 'Escape')
    await waitFor(() => expect(container.querySelector('.to-spark')).toHaveTextContent('A'))
    expect(container.querySelector('.to-task')).toBeNull()
    pageList.tasks = new Map()
  })

  it('shows loading, then errors', async () => {
    mockFetch({ '/api/pages/Broken': 500 })
    render(PageView, { title: 'Broken' })
    expect(screen.getByText('Loading…')).toBeInTheDocument()
    expect(await screen.findByText(/HTTP 500/)).not.toHaveClass('missing')
  })

  it('says, without alarm, when a page is not saved on this device while offline', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => {
        throw new TypeError('Failed to fetch')
      }),
    )
    render(PageView, { title: 'Elsewhere' })
    expect(await screen.findByText(/isn't saved on this device yet/)).toHaveClass('error', 'missing')
  })
})

describe('PageView editing', () => {
  const simple = (content: string, title = 'A') => view({ title, content, aliases: [], backlinks: [] })

  it('edits a block inline and saves it on Escape', async () => {
    const fetch = mockFetch({ '/api/pages/Project%20Alpha': view(), 'PUT /api/pages/Project%20Alpha': accept() })
    const { container } = render(PageView, { title: 'Project Alpha' })
    await screen.findByRole('heading', { level: 1 })
    expect(screen.queryByRole('status')).toBeNull()

    await fireEvent.click(blockBody(container, 'TODO next'))
    const ed = await editor()
    expect(ed.state.doc.toString()).toBe('TODO next')
    expect(ed.state.selection.main.head).toBe(9)
    expect(container.querySelector('.block.editing')).not.toBeNull()
    type(ed, ' soon')
    await waitFor(() => expect(screen.getByRole('status')).toHaveTextContent('Unsaved'))
    await press(ed, 'Escape')

    await waitFor(() => expect(screen.getByRole('status')).toHaveTextContent('Saved'))
    expect(sent(fetch)).toEqual({ content: view().content.replace('- TODO next', '- TODO next soon'), base_version: 'v1' })
    expect(screen.queryByRole('textbox')).toBeNull()
    expect(blockBody(container, 'TODO next soon')).toBeDefined()
    // The offline copy follows the save, with the version it was saved at.
    await waitFor(async () =>
      expect(await recall<View>('/api/pages/project%20alpha')).toMatchObject({ content: sent(fetch).content, version: 'v2' }),
    )
  })

  it('switches a task marker on click, through done and back, without opening the editor', async () => {
    const content = '- LATER read\n\t- TODO [[Bob]]\n- DONE x\n'
    const fetch = mockFetch({ '/api/pages/A': simple(content), 'PUT /api/pages/A': accept() })
    render(PageView, { title: 'A' })
    const later = await screen.findByRole('button', { name: 'LATER' })
    expect(later).toHaveAttribute('title', 'Switch to NOW')
    // Not known what it was before.
    expect(screen.getByRole('button', { name: 'DONE' })).toHaveAttribute('title', 'Switch to TODO')

    await fireEvent.click(later)
    await fireEvent.click(screen.getByRole('button', { name: 'TODO' }))
    expect(screen.getByRole('button', { name: 'NOW' })).toBeInTheDocument()
    expect(screen.queryByRole('textbox')).toBeNull()
    // Quick clicks are saved together.
    await waitFor(() => expect(puts(fetch)).toBe(1), { timeout: 2500 })
    expect(sent(fetch).content).toBe('- NOW read\n\t- DOING [[Bob]]\n- DONE x\n')

    await fireEvent.click(screen.getByRole('button', { name: 'NOW' }))
    await fireEvent.click(screen.getByRole('button', { name: 'DOING' }))
    await waitFor(() => expect(puts(fetch)).toBe(2), { timeout: 2500 })
    expect(sent(fetch, 1).content).toBe('- DONE read\n\t- DONE [[Bob]]\n- DONE x\n')

    // A mistaken click: on to what it was.
    const [read, bob] = screen.getAllByRole('button', { name: 'DONE' })
    expect(read).toHaveAttribute('title', 'Switch to LATER')
    await fireEvent.click(read)
    await fireEvent.click(bob)
    await waitFor(() => expect(puts(fetch)).toBe(3), { timeout: 2500 })
    expect(sent(fetch, 2).content).toBe(content)
  })

  it('keeps the text being typed when a marker elsewhere is clicked', async () => {
    const fetch = mockFetch({ '/api/pages/A': simple('- one\n- TODO two\n'), 'PUT /api/pages/A': accept() })
    const { container } = render(PageView, { title: 'A' })
    await screen.findByText('two')
    await fireEvent.click(blockBody(container, 'one'))
    type(await editor(), ' more')
    await fireEvent.click(screen.getByRole('button', { name: 'TODO' }))
    expect(screen.queryByRole('textbox')).toBeNull()
    await waitFor(() => expect(sent(fetch, puts(fetch) - 1).content).toBe('- one more\n- DOING two\n'), { timeout: 2500 })
  })

  it('ignores a marker that typing has just removed', async () => {
    const fetch = mockFetch({ '/api/pages/A': simple('- a\n- TODO b\n'), 'PUT /api/pages/A': accept() })
    const { container } = render(PageView, { title: 'A' })
    await screen.findByText('b')
    await fireEvent.click(blockBody(container, 'a'))
    // A new bullet typed into the first block moves the others down.
    type(await editor(), '\n- new')
    await fireEvent.click(screen.getByRole('button', { name: 'TODO' }))
    await waitFor(() => expect(puts(fetch)).toBe(1))
    expect(sent(fetch).content).toContain('TODO b')
  })

  it('puts the cursor where the block was clicked', async () => {
    const fetch = mockFetch({ '/api/pages/A': simple('- see [[Big Ideas]] and **more**\n'), 'PUT /api/pages/A': accept() })
    const { container } = render(PageView, { title: 'A' })
    await screen.findByText('more')
    const more = container.querySelector('strong')!.firstChild!
    document.caretPositionFromPoint = vi.fn(() => ({ offsetNode: more, offset: 2 }) as unknown as CaretPosition)
    try {
      await fireEvent.click(container.querySelector('strong')!)
    } finally {
      delete (document as Partial<Document>).caretPositionFromPoint
    }
    const ed = await editor()
    expect(ed.state.selection.main.head).toBe('see [[Big Ideas]] and **mo'.length)
    type(ed, 'X')
    await press(ed, 'Escape')
    await waitFor(() => expect(puts(fetch)).toBe(1))
    expect(sent(fetch).content).toBe('- see [[Big Ideas]] and **moXre**\n')
  })

  it('autosaves a second after typing stops', async () => {
    const fetch = mockFetch({ '/api/pages/A': simple('- a\n'), 'PUT /api/pages/A': accept() })
    const { container } = render(PageView, { title: 'A' })
    await fireEvent.click(blockBody(container, 'a') ?? (await screen.findByText('a')))
    type(await editor(), 'b')
    await waitFor(() => expect(puts(fetch)).toBe(1), { timeout: 2500 })
    expect(sent(fetch).content).toBe('- ab\n')
    // Still editing.
    expect(screen.getByRole('textbox', { name: 'Edit block' })).toBeInTheDocument()
  })

  it('leaves the text being typed alone when autosaving, until the editor is left', async () => {
    const fetch = mockFetch({ '/api/pages/A': simple('alias:: X\n\n- a\n- b\n'), 'PUT /api/pages/A': accept() })
    const { container } = render(PageView, { title: 'A' })
    await screen.findByText('a')
    await fireEvent.click(container.querySelector('.page-props')!)
    const ed = await editor()
    const autosaved = (n: number) => waitFor(() => expect(puts(fetch)).toBe(n), { timeout: 2500 })
    const settled = () => waitFor(() => expect(screen.getByRole('status')).toHaveTextContent(/^Saved$/))

    // A new line isn't part of the properties until something is on it.
    type(ed, '\n')
    await autosaved(1)
    await settled()
    expect(await editor()).toBe(ed)
    expect(ed.state.doc.toString()).toBe('alias:: X\n')
    // Neither is a property whose name is only half typed.
    type(ed, 'ta')
    await autosaved(2)
    await settled()
    expect(await editor()).toBe(ed)
    expect(ed.state.doc.toString()).toBe('alias:: X\nta')
    expect(sent(fetch, 1).content).toBe('alias:: X\nta\n\n- a\n- b\n')

    type(ed, 'gs:: y')
    await press(ed, 'Escape')
    await autosaved(3)
    expect(sent(fetch, 2).content).toBe('alias:: X\ntags:: y\n\n- a\n- b\n')
    expect(container.querySelector('.page-props')).toHaveTextContent('tags')
  })

  it('moves down to the next block after the properties are cleared', async () => {
    mockFetch({ '/api/pages/A': simple('alias:: X\n\n- a\n'), 'PUT /api/pages/A': accept() })
    const { container } = render(PageView, { title: 'A' })
    await screen.findByText('a')
    await fireEvent.click(container.querySelector('.page-props')!)
    const ed = await editor()
    ed.dispatch({ changes: { from: 0, to: ed.state.doc.length } })
    await press(ed, 'ArrowDown')
    expect((await editor()).state.doc.toString()).toBe('a')
  })

  it('stays in the block when a code fence typed in it takes in the next one', async () => {
    mockFetch({ '/api/pages/A': simple('- a\n- b\n'), 'PUT /api/pages/A': accept() })
    const { container } = render(PageView, { title: 'A' })
    await screen.findByText('b')
    await fireEvent.click(blockBody(container, 'a'))
    const ed = await editor()
    type(ed, '\n```')
    await press(ed, 'ArrowDown')
    expect((await editor()).state.doc.toString()).toContain('```')
    expect(container.querySelectorAll('.block')).toHaveLength(1)
  })

  it('splits, indents, outdents, merges and moves between blocks with the keyboard', async () => {
    const fetch = mockFetch({ '/api/pages/A': simple('- one\n- two\n'), 'PUT /api/pages/A': accept() })
    const { container } = render(PageView, { title: 'A' })
    await screen.findByText('two')
    await fireEvent.click(blockBody(container, 'two'))
    let ed = await editor()

    await press(ed, 'Enter')
    ed = await editor()
    expect(ed.state.doc.toString()).toBe('')
    type(ed, 'three')
    await press(ed, 'Tab')
    expect(container.querySelector('.blocks .blocks .editing')).not.toBeNull()
    ed = await editor()
    await press(ed, 'Tab', true)
    expect(container.querySelector('.blocks .blocks')).toBeNull()

    ed = await editor()
    cursorTo(ed, 0)
    await press(ed, 'Backspace')
    ed = await editor()
    expect(ed.state.doc.toString()).toBe('twothree')
    expect(ed.state.selection.main.head).toBe(3)

    await press(ed, 'ArrowUp')
    ed = await editor()
    expect(ed.state.doc.toString()).toBe('one')
    // Nothing above the first block, nothing to indent under, nothing to merge into.
    await press(ed, 'ArrowUp')
    await press(ed, 'Tab')
    cursorTo(ed, 0)
    await press(ed, 'Backspace')
    expect(ed.state.doc.toString()).toBe('one')
    await press(ed, 'ArrowDown')
    ed = await editor()
    expect(ed.state.doc.toString()).toBe('twothree')
    expect(ed.state.selection.main.head).toBe(0)
    await press(ed, 'ArrowDown')
    await press(ed, 'Escape')
    await waitFor(() => expect(puts(fetch)).toBe(1))
    expect(sent(fetch).content).toBe('- one\n- twothree\n')
  })

  it('Page Up and Page Down go to the end of the block above and below', async () => {
    mockFetch({ '/api/pages/A': simple('- one\n- two\n  lines\n- three\n') })
    const { container } = render(PageView, { title: 'A' })
    await screen.findByText('one')
    await fireEvent.click(blockBody(container, 'one'))
    await press(await editor(), 'PageDown')
    let ed = await editor()
    expect(ed.state.doc.toString()).toBe('two\nlines')
    expect(ed.state.selection.main.head).toBe(9)
    cursorTo(ed, 1)
    await press(ed, 'PageDown')
    ed = await editor()
    expect(ed.state.doc.toString()).toBe('three')
    // Nothing below the last block.
    await press(ed, 'PageDown')
    expect((await editor()).state.doc.toString()).toBe('three')
    await press(ed, 'PageUp')
    ed = await editor()
    expect(ed.state.selection.main.head).toBe(9)
    await press(ed, 'PageUp')
    expect((await editor()).state.doc.toString()).toBe('one')
  })

  it('Delete at the end of a block pulls up the next one, also into an empty block', async () => {
    const fetch = mockFetch({ '/api/pages/A': simple('- one\n-\n- two\n\t- child\n'), 'PUT /api/pages/A': accept() })
    const { container } = render(PageView, { title: 'A' })
    await screen.findByText('two')
    await fireEvent.click(blockBody(container, 'one'))
    await press(await editor(), 'ArrowDown')
    let ed = await editor()
    expect(ed.state.doc.toString()).toBe('')
    await press(ed, 'Delete')
    ed = await editor()
    expect(ed.state.doc.toString()).toBe('two')
    expect(ed.state.selection.main.head).toBe(0)
    // Not at the end: an ordinary Delete.
    await press(ed, 'Delete')
    expect(ed.state.doc.toString()).toBe('wo')
    cursorTo(ed, 2)
    await press(ed, 'Delete')
    ed = await editor()
    expect(ed.state.doc.toString()).toBe('wochild')
    // Nothing after the last block.
    cursorTo(ed, 7)
    await press(ed, 'Delete')
    await press(ed, 'Escape')
    await waitFor(() => expect(puts(fetch)).toBe(1))
    expect(sent(fetch).content).toBe('- one\n- wochild\n')
  })

  describe('clicking below the last entry', () => {
    const below = () => screen.getByRole('button', { name: 'Add an entry at the end' })

    it('starts a new top-level one, also from another block', async () => {
      const fetch = mockFetch({ '/api/pages/A': simple('- a\n\t- child\n'), 'PUT /api/pages/A': accept() })
      const { container } = render(PageView, { title: 'A' })
      await screen.findByText('child')
      await fireEvent.click(blockBody(container, 'child'))
      type(await editor(), '!')
      // The editor keeps the focus until the click, so nothing moves under the pointer.
      expect(await fireEvent.mouseDown(below())).toBe(false)
      await fireEvent.click(below())
      await waitFor(async () => expect((await editor()).state.doc.toString()).toBe(''))
      type(await editor(), 'b')
      await press(await editor(), 'Escape')
      await waitFor(() => expect(sent(fetch, puts(fetch) - 1).content).toBe('- a\n\t- child!\n- b\n'))
    })

    it('leaves the file alone when nothing is typed, however often', async () => {
      const fetch = mockFetch({ '/api/pages/A': simple('- a\n'), 'PUT /api/pages/A': accept() })
      const { container } = render(PageView, { title: 'A' })
      await screen.findByText('a')
      await fireEvent.click(below())
      await fireEvent.click(below())
      expect(container.querySelectorAll('.block')).toHaveLength(2)
      await press(await editor(), 'Escape')
      expect(container.querySelectorAll('.block')).toHaveLength(1)
      expect(puts(fetch)).toBe(0)
    })

    it('is not offered on the raw view', async () => {
      mockFetch({ '/api/pages/A': simple('- a\n') })
      render(PageView, { title: 'A' })
      await fireEvent.click(await screen.findByRole('button', { name: 'Raw' }))
      expect(screen.queryByRole('button', { name: 'Add an entry at the end' })).toBeNull()
    })
  })

  describe('leaving a page', () => {
    const start = async (content = '-\n- a\n') => {
      const fetch = mockFetch({ '/api/pages/A': simple(content), 'PUT /api/pages/A': accept() })
      const { container, unmount } = render(PageView, { title: 'A' })
      await screen.findByText('a')
      return { fetch, container, unmount }
    }

    it('removes empty bullets, once it was edited', async () => {
      const { fetch, container, unmount } = await start()
      await fireEvent.click(blockBody(container, 'a'))
      await press(await editor(), 'Enter')
      await press(await editor(), 'Enter')
      await press(await editor(), 'Escape')
      // They stay while the page is open.
      await waitFor(() => expect(puts(fetch)).toBe(1))
      expect(sent(fetch).content).toBe('-\n- a\n-\n-\n')
      await waitFor(() => expect(screen.getByRole('status')).toHaveTextContent('Saved'))
      unmount()
      await waitFor(() => expect(puts(fetch)).toBe(2))
      expect(sent(fetch, 1)).toEqual({ content: '- a\n', base_version: 'v2' })
    })

    it('does not touch a page that was only read', async () => {
      const { fetch, container, unmount } = await start()
      await fireEvent.click(blockBody(container, 'a'))
      unmount()
      await new Promise((r) => setTimeout(r, 50))
      expect(puts(fetch)).toBe(0)
    })

    it('by closing the app saves it tidied, and leaves the editor open in case it comes back', async () => {
      const { fetch, container } = await start()
      await fireEvent.click(blockBody(container, 'a'))
      await press(await editor(), 'Enter')
      window.dispatchEvent(new Event('pagehide'))
      await waitFor(() => expect(puts(fetch)).toBe(1))
      expect(sent(fetch).content).toBe('- a\n')
      type(await editor(), 'b')
      await press(await editor(), 'Escape')
      await waitFor(() => expect(puts(fetch)).toBe(2))
      expect(sent(fetch, 1).content).toBe('-\n- a\n- b\n')
    })
  })

  it('edits page properties and preambles as raw text, where Enter is a newline', async () => {
    const fetch = mockFetch({ '/api/pages/A': simple('alias:: X\n\nIntro\n- a\n'), 'PUT /api/pages/A': accept() })
    const { container } = render(PageView, { title: 'A' })
    await screen.findByText('Intro')
    await fireEvent.click(container.querySelector('.page-props')!)
    let ed = await editor()
    expect(ed.state.doc.toString()).toBe('alias:: X')
    expect(container.querySelector('.page-props.editing')).not.toBeNull()
    await press(ed, 'ArrowDown')
    ed = await editor()
    expect(ed.state.doc.toString()).toBe('Intro')
    cursorTo(ed, 5)
    await press(ed, 'Enter')
    type(ed, 'more')
    cursorTo(ed, 0)
    await press(ed, 'Backspace')
    await press(ed, 'Escape')
    await waitFor(() => expect(puts(fetch)).toBe(1))
    expect(sent(fetch).content).toBe('alias:: X\n\nIntro\nmore\n- a\n')
  })

  it('re-creates the editor when typing changes the outline', async () => {
    const fetch = mockFetch({ '/api/pages/A': simple('- a\n- b\n'), 'PUT /api/pages/A': accept() })
    const { container } = render(PageView, { title: 'A' })
    await screen.findByText('a')
    await fireEvent.click(blockBody(container, 'a'))
    const ed = await editor()
    // A line starting with "- " inside a block is a child block.
    type(ed, '\n- child')
    await press(ed, 'ArrowDown')
    await waitFor(() => expect(container.querySelectorAll('.block')).toHaveLength(3))
    expect((await editor()).state.doc.toString()).toBe('child')
    await press(await editor(), 'Escape')
    await waitFor(() => expect(puts(fetch)).toBe(1))
    expect(sent(fetch).content).toBe('- a\n  - child\n- b\n')
  })

  it('stops editing when the editor loses focus, and ignores clicks on links and selections', async () => {
    const fetch = mockFetch({ '/api/pages/A': simple('- see [[B]]\n'), 'PUT /api/pages/A': accept() })
    const { container } = render(PageView, { title: 'A' })
    await fireEvent.click(await screen.findByRole('link', { name: 'B' }))
    expect(screen.queryByRole('textbox')).toBeNull()
    const selection = vi.spyOn(window, 'getSelection').mockReturnValue({ toString: () => 'see' } as Selection)
    await fireEvent.click(container.querySelector('.block-body')!)
    expect(screen.queryByRole('textbox')).toBeNull()
    selection.mockRestore()

    await fireEvent.click(container.querySelector('.block-body')!)
    type(await editor(), '!')
    screen.getByRole('button', { name: 'Raw' }).focus()
    await waitFor(() => expect(screen.queryByRole('textbox')).toBeNull())
    await waitFor(() => expect(puts(fetch)).toBe(1))
    expect(sent(fetch).content).toBe('- see [[B]]!\n')
  })

  it('has touch buttons for indent, outdent and done', async () => {
    const fetch = mockFetch({ '/api/pages/A': simple('- a\n- b\n'), 'PUT /api/pages/A': accept() })
    const { container } = render(PageView, { title: 'A' })
    await screen.findByText('b')
    await fireEvent.click(blockBody(container, 'b'))
    await editor()
    const toolbar = screen.getByRole('toolbar', { name: 'Block' })
    expect(toolbar).toBeInTheDocument()
    await fireEvent.mouseDown(screen.getByRole('button', { name: 'Indent' }))
    await fireEvent.click(screen.getByRole('button', { name: 'Indent' }))
    expect(container.querySelector('.blocks .blocks .editing')).not.toBeNull()
    type(await editor(), '!')
    await fireEvent.click(screen.getByRole('button', { name: 'Outdent' }))
    expect(container.querySelector('.blocks .blocks')).toBeNull()
    await fireEvent.click(screen.getByRole('button', { name: 'Done' }))
    expect(screen.queryByRole('toolbar')).toBeNull()
    await waitFor(() => expect(puts(fetch)).toBe(1))
    expect(sent(fetch).content).toBe('- a\n- b!\n')
  })

  it('shows merged content from the server, and conflicts as raw text with a banner', async () => {
    const merged = '- a!\n- from elsewhere\n'
    const conflicted = '<<<<<<< your edit\n- a!!\n=======\n- theirs\n>>>>>>> saved version\n'
    let reply: Partial<SaveResult> = { content: merged, merged: true }
    mockFetch({
      '/api/pages/A': simple('- a\n'),
      'PUT /api/pages/A': () => ({ ...accept()({ content: '' }), ...reply }),
    })
    const { container } = render(PageView, { title: 'A' })
    await screen.findByText('a')
    await fireEvent.click(blockBody(container, 'a'))
    type(await editor(), '!')
    // Saved while still editing: nothing moves until the editor is left.
    const ed = await editor()
    await waitFor(() => expect(screen.getByRole('status')).toHaveTextContent('Saved (merged with changes made elsewhere)'), { timeout: 2500 })
    await new Promise((r) => setTimeout(r, 400))
    expect(screen.queryByText('from elsewhere')).toBeNull()
    expect(await editor()).toBe(ed)
    await press(ed, 'Escape')
    expect(await screen.findByText('from elsewhere')).toBeInTheDocument()

    reply = { content: '- theirs\n- a!?\n', merged: true, conflict: true }
    await fireEvent.click(blockBody(container, 'a!'))
    type(await editor(), '?')
    await press(await editor(), 'Escape')
    expect(await screen.findByText('theirs')).toBeInTheDocument()
    expect(screen.getByRole('status')).toHaveTextContent('Saved. Also changed elsewhere: both versions kept')
    expect(screen.queryByRole('region', { name: 'Conflict' })).toBeNull()

    reply = { content: conflicted, merged: true, conflict: true }
    await fireEvent.click(blockBody(container, 'a!?'))
    type(await editor(), '!')
    await press(await editor(), 'Escape')
    expect(await screen.findByRole('region', { name: 'Conflict' })).toHaveTextContent('changed in two places')
    expect(screen.getByRole('status')).toHaveTextContent('Saved with a conflict')
    expect((await editor('Edit page')).state.doc.toString()).toBe(conflicted)
    expect(screen.queryByRole('button', { name: 'Raw' })).toBeNull()
  })

  it('keeps raw edits and reloads the raw editor on merges', async () => {
    let reply: Partial<SaveResult> = {}
    const fetch = mockFetch({
      '/api/pages/A': simple('- a\n'),
      'PUT /api/pages/A': (body: unknown) => ({ ...accept()(body), ...reply }),
    })
    localStorage.setItem('tracker:raw:a', '1')
    render(PageView, { title: 'A' })
    let ed = await editor('Edit page')
    cursorTo(ed, 3)
    type(ed, '\n- b')
    await press(ed, 'Escape')
    // The raw editor saves on the autosave timer (1 s).
    await waitFor(() => expect(puts(fetch)).toBe(1), { timeout: 2000 })
    expect(sent(fetch).content).toBe('- a\n- b\n')

    reply = { content: '- merged\n', merged: true }
    type(ed, 'x')
    await waitFor(() => expect(puts(fetch)).toBe(2), { timeout: 2000 })
    await new Promise((r) => setTimeout(r, 400))
    expect(ed.state.doc.toString()).toBe('- a\n- bx\n') // not while it's in use
    ed.contentDOM.blur()
    await waitFor(async () => expect((await editor('Edit page')).state.doc.toString()).toBe('- merged\n'), { timeout: 2000 })
    expect(document.activeElement).toBe(document.body) // it doesn't take the focus back
    ed = await editor('Edit page')
    await press(ed, 'Tab')
    expect(ed.state.doc.toString()).toContain('\t')
  })

  it('reports failed saves', async () => {
    mockFetch({ '/api/pages/A': simple('- a\n'), 'PUT /api/pages/A': 500 })
    const { container } = render(PageView, { title: 'A' })
    await screen.findByText('a')
    await fireEvent.click(blockBody(container, 'a'))
    type(await editor(), '!')
    await press(await editor(), 'Escape')
    expect(await screen.findByText('Not saved: failed with 500')).toBeInTheDocument()
  })

  it('completes names without a page, also one that was just used', async () => {
    let names = ['Garden']
    const fetch = mockFetch({
      '/api/pages/A': simple('- a\n- b\n', 'A'),
      'PUT /api/pages/A': accept('pages/A.md'),
      '/api/pages': [],
      '/api/task-names': {},
      '/api/unwritten': () => names,
    })
    const asked = () => fetch.mock.calls.filter(([url]) => url === '/api/unwritten').length
    await loadPages()
    const { container } = render(PageView, { title: 'A' })
    await screen.findByText('a')
    await fireEvent.click(blockBody(container, 'a'))
    type(await editor(), ' #Garage')
    names = ['Garage', 'Garden']
    await press(await editor(), 'Escape')
    await waitFor(() => expect(pageList.unwritten).toEqual(names))
    expect(asked()).toBe(2)

    // Only asked for again if the links changed.
    await fireEvent.click(blockBody(container, 'b'))
    type(await editor(), ' more')
    await press(await editor(), 'Escape')
    await waitFor(() => expect(puts(fetch)).toBe(2))
    await screen.findByText('Saved')
    expect(asked()).toBe(2)

    await fireEvent.click(blockBody(container, 'b more'))
    const ed = await editor()
    type(ed, ' [[gar')
    startCompletion(ed)
    await waitFor(() => expect(currentCompletions(ed.state).map((c) => c.label)).toEqual(names))
    pageList.unwritten = []
  })

  it('creates a missing page on first edit and refreshes the page list', async () => {
    const missing = view({ title: 'Deep Work', path: null, aliases: [], content: '', backlinks: [] })
    const fetch = mockFetch({
      '/api/pages/Deep%20Work': missing,
      'PUT /api/pages/Deep%20Work': accept('pages/Deep Work.md'),
      '/api/pages': [],
    })
    render(PageView, { title: 'Deep Work' })
    await fireEvent.click(await screen.findByRole('button', { name: /doesn't exist yet/ }))
    let ed = await editor()
    // Leaving it empty saves nothing.
    await press(ed, 'Escape')
    expect(puts(fetch)).toBe(0)
    await fireEvent.click(await screen.findByRole('button', { name: /doesn't exist yet/ }))
    ed = await editor()
    type(ed, 'hello')
    await press(ed, 'Escape')
    await waitFor(() => expect(fetch).toHaveBeenCalledWith('/api/pages', expect.anything()))
    expect(sent(fetch).content).toBe('- hello\n')
  })

  it('offers to start writing on an empty file, and handles clearing a non-outline page', async () => {
    mockFetch({ '/api/pages/E': simple('', 'E'), '/api/pages/N': simple('Just text\n', 'N') })
    const { unmount } = render(PageView, { title: 'E' })
    expect(await screen.findByRole('button', { name: 'Empty page. Click to start writing.' })).toBeInTheDocument()
    unmount()

    const { container } = render(PageView, { title: 'N' })
    await fireEvent.click(blockBody(await screen.findByText('Just text').then(() => container), 'Just text'))
    const ed = await editor()
    ed.dispatch({ changes: { from: 0, to: ed.state.doc.length, insert: '' } })
    await press(ed, 'Escape')
    expect(await screen.findByRole('button', { name: /Empty page/ })).toBeInTheDocument()
  })

  it("opens today's journal with the cursor in a new block at the end", async () => {
    const today = view({ title: '2026/12/24', kind: 'journal', content: '- morning\n', aliases: [], backlinks: [] })
    const fetch = mockFetch({ '/api/journals/today': today, 'PUT /api/pages/2026%2F12%2F24': accept('journals/2026_12_24.md') })
    localStorage.setItem('tracker:raw:2026/12/24', '1')
    render(PageView, { today: true, write: true })
    const ed = await editor()
    expect(ed.state.doc.toString()).toBe('')
    expect(document.title).toBe('2026/12/24 · Tome')
    type(ed, 'evening')
    await press(ed, 'Escape')
    await waitFor(() => expect(puts(fetch)).toBe(1))
    expect(sent(fetch).content).toBe('- morning\n- evening\n')
  })

  it('offline, keeps edits on this device, and sends them once back online', async () => {
    const offline = vi.fn(async () => {
      connection.online = false
      throw new TypeError('Failed to fetch')
    })
    mockFetch({ '/api/pages/A': simple('- a\n') })
    const { container } = render(PageView, { title: 'A' })
    await screen.findByText('a')
    vi.stubGlobal('fetch', offline)
    await fireEvent.click(blockBody(container, 'a'))
    type(await editor(), '!')
    await press(await editor(), 'Escape')
    await waitFor(() => expect(screen.getByRole('status')).toHaveTextContent('Saved on this device'))
    expect(await pendingFor('A')).toMatchObject({ content: '- a!\n', base: 'v1' })

    const fetch = mockFetch({ 'PUT /api/pages/A': accept() })
    connection.online = true
    await waitFor(() => expect(screen.getByRole('status')).toHaveTextContent(/^Saved$/))
    expect(sent(fetch)).toEqual({ content: '- a!\n', base_version: 'v1' })
    expect(await pendingFor('A')).toBeUndefined()
  })

  it('opens with an edit kept on this device, and sends it from its base', async () => {
    await queue('A', '- kept\n', 'v0')
    const fetch = mockFetch({ '/api/pages/A': simple('- a\n'), 'PUT /api/pages/A': accept() })
    render(PageView, { title: 'A' })
    expect(await screen.findByText('kept')).toBeInTheDocument()
    await waitFor(() => expect(puts(fetch)).toBe(1))
    expect(sent(fetch)).toEqual({ content: '- kept\n', base_version: 'v0' })
  })

  it('saves pending edits when the page is hidden or closed', async () => {
    const fetch = mockFetch({ '/api/pages/A': simple('- a\n'), 'PUT /api/pages/A': accept() })
    const { container, unmount } = render(PageView, { title: 'A' })
    await screen.findByText('a')
    await fireEvent.click(blockBody(container, 'a'))
    type(await editor(), '1')
    window.dispatchEvent(new Event('pagehide'))
    await waitFor(() => expect(puts(fetch)).toBe(1))
    expect(fetch.mock.calls.find(([, i]) => i?.method === 'PUT')![1]!.keepalive).toBe(true)
    type(await editor(), '2')
    unmount()
    await waitFor(() => expect(puts(fetch)).toBe(2))
    expect(sent(fetch, 1).content).toBe('- a12\n')
  })

  describe('shown again', () => {
    const shown = () => void refresh.count++
    const gets = (fetch: ReturnType<typeof mockFetch>) => fetch.mock.calls.filter(([, init]) => init?.method !== 'PUT').length

    it('shows what changed elsewhere, and saves from that version', async () => {
      mockFetch({ '/api/pages/A': simple('- a\n') })
      const { container } = render(PageView, { title: 'A' })
      await screen.findByText('a')
      const fetch = mockFetch({ '/api/pages/A': { ...simple('- a\n- elsewhere\n'), version: 'v5' }, 'PUT /api/pages/A': accept() })
      shown()
      await fireEvent.click((await screen.findByText('elsewhere')).closest('.block-body')!)
      type(await editor(), '!')
      await press(await editor(), 'Escape')
      await waitFor(() => expect(puts(fetch)).toBe(1))
      expect(sent(fetch)).toEqual({ content: '- a\n- elsewhere!\n', base_version: 'v5' })
      expect(container.querySelectorAll('.block')).toHaveLength(2)
    })

    it('leaves a block being edited alone until it is left', async () => {
      mockFetch({ '/api/pages/A': simple('- a\n') })
      const { container } = render(PageView, { title: 'A' })
      await screen.findByText('a')
      await fireEvent.click(blockBody(container, 'a'))
      const ed = await editor()
      const fetch = mockFetch({ '/api/pages/A': simple('- elsewhere\n') })
      shown()
      await new Promise((r) => setTimeout(r, 30))
      expect(gets(fetch)).toBe(0)
      expect(await editor()).toBe(ed)
      // Made up for once it's left.
      await press(ed, 'Escape')
      expect(await screen.findByText('elsewhere')).toBeInTheDocument()
    })

    it('ignores the answer if editing started meanwhile', async () => {
      mockFetch({ '/api/pages/A': simple('- a\n') })
      const { container } = render(PageView, { title: 'A' })
      await screen.findByText('a')
      let answer!: (r: Response) => void
      const fetch = vi.fn(() => new Promise<Response>((r) => (answer = r)))
      vi.stubGlobal('fetch', fetch)
      shown()
      await waitFor(() => expect(fetch).toHaveBeenCalled())
      shown() // already on it
      await fireEvent.click(blockBody(container, 'a'))
      answer(new Response(JSON.stringify(simple('- elsewhere\n'))))
      await new Promise((r) => setTimeout(r, 30))
      expect(fetch).toHaveBeenCalledTimes(1)
      expect((await editor()).state.doc.toString()).toBe('a')
    })

    it('reloads the raw view', async () => {
      localStorage.setItem('tracker:raw:a', '1')
      mockFetch({ '/api/pages/A': simple('- a\n') })
      render(PageView, { title: 'A' })
      await editor('Edit page')
      mockFetch({ '/api/pages/A': simple('- elsewhere\n') })
      shown()
      await waitFor(async () => expect((await editor('Edit page')).state.doc.toString()).toBe('- elsewhere\n'))
    })

    it('leaves the raw view alone once it was clicked', async () => {
      localStorage.setItem('tracker:raw:a', '1')
      mockFetch({ '/api/pages/A': simple('- a\n') })
      render(PageView, { title: 'A' })
      const ed = await editor('Edit page')
      await fireEvent.mouseDown(ed.contentDOM)
      const fetch = mockFetch({ '/api/pages/A': simple('- elsewhere\n') })
      shown()
      await new Promise((r) => setTimeout(r, 30))
      expect(gets(fetch)).toBe(0)
      ed.contentDOM.blur()
      await waitFor(async () => expect((await editor('Edit page')).state.doc.toString()).toBe('- elsewhere\n'))
    })

    it('loads a page that was missing on this device', async () => {
      connection.online = false
      vi.stubGlobal('fetch', vi.fn(async () => { throw new TypeError('Failed to fetch') }))
      render(PageView, { title: 'A' })
      await screen.findByText(/isn't saved on this device yet/)
      mockFetch({ '/api/pages/A': simple('- a\n') })
      connection.online = true
      expect(await screen.findByText('a')).toBeInTheDocument()
      expect(screen.queryByText(/isn't saved on this device yet/)).toBeNull()
    })

    it('keeps the page when it cannot be loaded again', async () => {
      mockFetch({ '/api/pages/A': simple('- a\n') })
      render(PageView, { title: 'A' })
      await screen.findByText('a')
      const fetch = mockFetch({ '/api/pages/A': 500 })
      shown()
      await waitFor(() => expect(gets(fetch)).toBe(1))
      expect(screen.getByText('a')).toBeInTheDocument()
    })

    it("on Today, keeps the cursor in the empty block, and moves on to a new day's journal", async () => {
      const day = (title: string, content: string) => ({ ...simple(content), title, kind: 'journal' as const })
      mockFetch({ '/api/journals/today': day('2026/12/24', '- morning\n') })
      render(PageView, { today: true, write: true })
      const ed = await editor()
      const fetch = mockFetch({ '/api/journals/today': day('2026/12/24', '- morning\n') })
      shown()
      await waitFor(() => expect(gets(fetch)).toBe(1))
      expect(await editor()).toBe(ed) // nothing changed

      mockFetch({ '/api/journals/today': day('2026/12/24', '- morning\n- noon\n') })
      shown()
      await screen.findByText('noon')
      expect((await editor()).state.doc.toString()).toBe('')

      const next = mockFetch({ '/api/journals/today': day('2026/12/25', ''), 'PUT /api/pages/2026%2F12%2F25': accept() })
      shown()
      await screen.findByRole('heading', { level: 1, name: '2026/12/25' })
      type(await editor(), 'presents')
      await press(await editor(), 'Escape')
      await waitFor(() => expect(puts(next)).toBe(1))
      expect(sent(next).content).toBe('- presents\n')
    })

    it('saves what was typed when it goes to the background', async () => {
      const fetch = mockFetch({ '/api/pages/A': simple('- a\n'), 'PUT /api/pages/A': accept() })
      const { container } = render(PageView, { title: 'A' })
      await screen.findByText('a')
      await fireEvent.click(blockBody(container, 'a'))
      type(await editor(), '1')
      document.dispatchEvent(new Event('visibilitychange')) // still visible: no hurry
      expect(await screen.findByRole('status')).toHaveTextContent('Unsaved')
      expect(puts(fetch)).toBe(0)
      const hidden = vi.spyOn(document, 'visibilityState', 'get').mockReturnValue('hidden')
      document.dispatchEvent(new Event('visibilitychange'))
      hidden.mockRestore()
      await waitFor(() => expect(puts(fetch)).toBe(1), { timeout: 500 }) // before the pause of a second
    })
  })

  it('in privacy mode, a merge blurs everything unless a block is being edited', async () => {
    const merged = (body: unknown) => ({ ...accept()(body), content: '- from elsewhere\n' + (body as { content: string }).content, merged: true })
    mockFetch({ '/api/pages/Project%20Alpha': view({ content: '- a\n- b\n' }), 'PUT /api/pages/Project%20Alpha': merged })
    privacy.on = true
    const { container } = render(PageView, { title: 'Project Alpha' })
    await screen.findByText('b')
    await fireEvent.click(blockBody(container, 'b'))
    type(await editor(), '!')
    expect(container.querySelectorAll('.block:not([data-veiled])')).toHaveLength(1)
    await press(await editor(), 'Escape')
    // Block 1 is now `a`, which wasn't readable before.
    await screen.findByText('from elsewhere')
    expect(container.querySelectorAll('.block:not([data-veiled])')).toHaveLength(0)
    privacy.on = false
  })

  it('in privacy mode, typing in the raw view makes it readable', async () => {
    mockFetch({ '/api/pages/Project%20Alpha': view(), 'PUT /api/pages/Project%20Alpha': accept() })
    localStorage.setItem('tracker:raw:project alpha', '1')
    privacy.on = true
    const { container } = render(PageView, { title: 'Project Alpha' })
    const ed = await editor('Edit page')
    expect(container.querySelector('.raw')).toHaveAttribute('data-veiled')
    type(ed, 'x')
    await waitFor(() => expect(container.querySelector('.raw')).not.toHaveAttribute('data-veiled'))
    privacy.on = false
  })
})

describe('PageView: spelling', () => {
  const page = view({ content: '- one\n- two\n', backlinks: [] })
  const path = '/api/pages/Project%20Alpha'
  /** Marks `teh` (obvious) and `quuxle` as the server does. */
  const spelling = ({ text }: { text: string }) =>
    [...text.matchAll(/teh|quuxle/g)].map((m) => ({
      start: m.index,
      end: m.index + m[0].length,
      suggestions: m[0] === 'teh' ? ['the', 'tech'] : [],
      obvious: m[0] === 'teh',
    }))
  const routes = { [path]: page, [`PUT ${path}`]: accept(), 'POST /api/spelling': spelling }
  const marked = (container: HTMLElement) => [...container.querySelectorAll<HTMLElement>('.spelling')]
  const checked = (fetch: ReturnType<typeof mockFetch>) =>
    fetch.mock.calls.filter(([url]) => url === '/api/spelling').map(([, init]) => JSON.parse(init!.body as string).text)
  const lastSaved = (fetch: ReturnType<typeof mockFetch>) => sent(fetch, puts(fetch) - 1).content

  it('corrects a block once it was left, and not the one being written', async () => {
    const fetch = mockFetch(routes)
    const { container } = render(PageView, { title: 'Project Alpha' })
    await fireEvent.click(await screen.findByText('one'))
    const first = await editor()
    type(first, ' teh end')
    expect(checked(fetch)).toEqual([])
    press(first, 'Enter')
    const next = await editor()
    type(next, 'more teh')
    await waitFor(() => expect(marked(container).map((m) => m.textContent)).toEqual(['the']))
    expect(marked(container)[0]).toHaveClass('corrected')
    expect((await editor()).state.doc.toString()).toBe('more teh')
    expect(await editor()).toBe(next)
    press(next, 'Escape')
    await waitFor(() => expect(marked(container)).toHaveLength(2))
    await waitFor(() => expect(lastSaved(fetch)).toBe('- one the end\n- more the\n- two\n'))
    // Only looked at: nothing to check.
    await fireEvent.click(screen.getByText('two'))
    press(await editor(), 'Escape')
    expect(checked(fetch)).toEqual(['one teh end', 'more teh'])
  })

  it('takes a correction back, and keeps the word', async () => {
    const words: unknown[] = []
    const fetch = mockFetch({ ...routes, 'PUT /api/words': (body: unknown) => (words.push(body), null) })
    const { container } = render(PageView, { title: 'Project Alpha' })
    await fireEvent.click(await screen.findByText('one'))
    type(await editor(), ' teh')
    press(await editor(), 'Escape')
    await waitFor(() => expect(marked(container)).toHaveLength(1))
    await fireEvent.click(marked(container)[0])
    expect(screen.queryByRole('textbox')).toBeNull()
    await fireEvent.keyDown(window, { key: 'Escape' })
    expect(screen.queryByRole('group')).toBeNull()
    await fireEvent.keyDown(marked(container)[0], { key: 'Enter' })
    await fireEvent.click(screen.getByRole('button', { name: 'Back to “teh”, and keep it' }))
    expect(marked(container)).toEqual([])
    expect(words).toEqual([{ word: 'teh' }])
    await waitFor(() => expect(lastSaved(fetch)).toBe('- one teh\n- two\n'))
  })

  it('offers suggestions for the other words', async () => {
    const maybe = (body: { text: string }) => spelling(body).map((m) => ({ ...m, obvious: false }))
    mockFetch({ ...routes, 'POST /api/spelling': maybe, 'PUT /api/words': 500 })
    const { container } = render(PageView, { title: 'Project Alpha' })
    await fireEvent.click(await screen.findByText('one'))
    type(await editor(), ' teh quuxle')
    press(await editor(), 'Escape')
    await waitFor(() => expect(marked(container).map((m) => m.textContent)).toEqual(['teh', 'quuxle']))
    await fireEvent.click(marked(container)[1])
    expect(screen.getByText('No suggestions')).toBeInTheDocument()
    await fireEvent.pointerDown(screen.getByText('No suggestions'))
    await fireEvent.pointerDown(document.body)
    expect(screen.queryByText('No suggestions')).toBeNull()
    await fireEvent.click(marked(container)[0])
    await fireEvent.click(screen.getByRole('button', { name: 'tech' }))
    expect(marked(container).map((m) => m.textContent)).toEqual(['quuxle'])
    expect(screen.getByText(/one tech/)).toBeInTheDocument()
    await fireEvent.click(marked(container)[0])
    await fireEvent.click(screen.getByRole('button', { name: '“quuxle” is right' }))
    expect(marked(container)).toEqual([])
    expect(await screen.findByRole('alert')).toHaveTextContent('“quuxle” isn\'t kept as a word: failed with 500')
  })

  it('leaves a block that was opened again meanwhile', async () => {
    let answer = () => {}
    const fetch = mockFetch(routes)
    const later = vi.fn(async (url: string, init?: RequestInit) => {
      if (url === '/api/spelling') await new Promise<void>((r) => (answer = r))
      return fetch(url, init)
    })
    vi.stubGlobal('fetch', later)
    const { container } = render(PageView, { title: 'Project Alpha' })
    await fireEvent.click(await screen.findByText('one'))
    type(await editor(), ' teh')
    press(await editor(), 'Escape')
    await fireEvent.click(await screen.findByText('one teh'))
    answer()
    await waitFor(() => expect(checked(fetch)).toHaveLength(1))
    await new Promise((r) => setTimeout(r, 20))
    expect((await editor()).state.doc.toString()).toBe('one teh')
    press(await editor(), 'Escape')
    expect(marked(container)).toEqual([])
  })
})

describe('PageView: moving blocks and undo', () => {
  const path = '/api/pages/Project%20Alpha'
  const page = (content: string) => view({ content, backlinks: [] })
  const texts = (container: HTMLElement) => [...container.querySelectorAll('.block-body')].map((b) => b.textContent!.trim())
  const undoButton = () => screen.queryByRole('button', { name: 'Undo the last change' })
  const handle = (container: HTMLElement, n: number) => container.querySelectorAll<HTMLElement>('.handle')[n]
  const lastSaved = (fetch: ReturnType<typeof mockFetch>) => sent(fetch, puts(fetch) - 1).content

  /** Each block's own line is 20px high, and 40px further right per level. */
  function layout(container: HTMLElement) {
    vi.spyOn(Element.prototype, 'getBoundingClientRect').mockImplementation(function (this: Element) {
      const item = this.closest('.block')
      const n = item ? [...container.querySelectorAll('.block')].indexOf(item) : 0
      let left = 0
      for (let up = item?.parentElement?.closest('.block'); up; up = up.parentElement?.closest('.block')) left += 40
      return new DOMRect(left, 20 * n, 200, 20)
    })
  }
  // jsdom has no PointerEvent with coordinates.
  const point = (el: Element, type: string, x: number, y: number) =>
    fireEvent(el, new MouseEvent(type, { bubbles: true, cancelable: true, clientX: x, clientY: y }))
  async function drag(from: HTMLElement, x: number, y: number, end = 'pointerup') {
    await point(from, 'pointerdown', 0, 300)
    await point(from, 'pointermove', 1, 301)
    await point(from, 'pointermove', x, y)
    if (end) await point(from, end, x, y)
  }
  afterEach(() => vi.restoreAllMocks())

  it('moves a block by its dot, and takes it back', async () => {
    const fetch = mockFetch({ [path]: page('- a\n\t- a1\n- b\n- c\n'), [`PUT ${path}`]: accept() })
    const { container } = render(PageView, { title: 'Project Alpha' })
    await screen.findByText('a1')
    layout(container)
    expect(undoButton()).toBeNull()

    await drag(handle(container, 0), 0, 75, '')
    expect(container.querySelector('.drop')).toHaveStyle({ top: '80px', left: '0px' })
    expect(container.querySelector('.dragged')).toHaveTextContent('a')
    await point(handle(container, 0), 'pointerup', 0, 75)
    expect(container.querySelector('.drop, .dragged')).toBeNull()
    expect(texts(container)).toEqual(['b', 'c', 'a', 'a1'])
    await waitFor(() => expect(lastSaved(fetch)).toBe('- b\n- c\n- a\n\t- a1\n'))

    await fireEvent.click(undoButton()!)
    expect(texts(container)).toEqual(['a', 'a1', 'b', 'c'])
    expect(undoButton()).toBeNull()
    await waitFor(() => expect(lastSaved(fetch)).toBe('- a\n\t- a1\n- b\n- c\n'))

    // Further right: under the one above it.
    await drag(handle(container, 3), 42, 65)
    await waitFor(() => expect(lastSaved(fetch)).toBe('- a\n\t- a1\n- b\n\t- c\n'))
  })

  it('moves nothing if the drag is given up, or goes nowhere', async () => {
    const fetch = mockFetch({ [path]: page('- a\n- b\n'), [`PUT ${path}`]: accept() })
    const { container } = render(PageView, { title: 'Project Alpha' })
    await screen.findByText('b')
    layout(container)
    await drag(handle(container, 0), 0, 75, 'pointercancel')
    await drag(handle(container, 0), 0, 75, '')
    await fireEvent.keyDown(window, { key: 'Escape' })
    await point(handle(container, 0), 'pointerup', 0, 75)
    await drag(handle(container, 0), 0, 5)
    await point(handle(container, 0), 'pointerdown', 0, 0)
    await point(handle(container, 0), 'pointerup', 0, 0)
    await point(screen.getByText('a'), 'pointerdown', 0, 0)
    expect(texts(container)).toEqual(['a', 'b'])
    expect(undoButton()).toBeNull()
    expect(puts(fetch)).toBe(0)
  })

  it('leaves the block being edited before it moves one', async () => {
    const fetch = mockFetch({ [path]: page('- a\n- b\n'), [`PUT ${path}`]: accept() })
    const { container } = render(PageView, { title: 'Project Alpha' })
    await fireEvent.click(await screen.findByText('a'))
    layout(container)
    type(await editor(), '!')
    await drag(handle(container, 1), 0, 5)
    expect(screen.queryByRole('textbox')).toBeNull()
    await waitFor(() => expect(lastSaved(fetch)).toBe('- b\n- a!\n'))
  })

  it('scrolls when dragged to the edge', async () => {
    mockFetch({ [path]: page('- a\n- b\n') })
    const scrollBy = vi.spyOn(window, 'scrollBy').mockImplementation(() => {})
    const { container } = render(PageView, { title: 'Project Alpha' })
    await screen.findByText('b')
    layout(container)
    await drag(handle(container, 1), 0, 5, '')
    await waitFor(() => expect(scrollBy).toHaveBeenCalled())
    expect(scrollBy.mock.calls[0][1]).toBeLessThan(0)
  })

  it('undoes one change after the other with Ctrl+Z', async () => {
    const fetch = mockFetch({ [path]: page('- TODO one\n- two\n'), [`PUT ${path}`]: accept() })
    const { container } = render(PageView, { title: 'Project Alpha' })
    const undo = (el: Element | Window) => fireEvent.keyDown(el, { key: 'z', ctrlKey: true })
    await fireEvent.click(await screen.findByRole('button', { name: 'TODO' }))
    await fireEvent.click(screen.getByText('two'))
    type(await editor(), ' more')
    press(await editor(), 'Enter')
    press(await editor(), 'Tab')
    expect(container.querySelectorAll('.block')).toHaveLength(3)
    // In the editor: goes on where the change was made.
    await undo((await editor()).contentDOM)
    await undo((await editor()).contentDOM)
    expect((await editor()).state.doc.toString()).toBe('two')
    press(await editor(), 'Escape')
    await undo(window)
    expect(screen.getByRole('button', { name: 'TODO' })).toBeInTheDocument()
    await waitFor(() => expect(lastSaved(fetch)).toBe('- TODO one\n- two\n'))
    await undo(window) // nothing left
    // Other fields have their own undo.
    const field = document.body.appendChild(document.createElement('input'))
    await fireEvent.click(screen.getByRole('button', { name: 'TODO' }))
    await undo(field)
    field.remove()
    expect(screen.getByRole('button', { name: 'DOING' })).toBeInTheDocument()
  })

  it('takes back what was just typed, from the toolbar', async () => {
    mockFetch({ [path]: page('- a\n'), [`PUT ${path}`]: accept() })
    render(PageView, { title: 'Project Alpha' })
    await fireEvent.click(await screen.findByText('a'))
    type(await editor(), 'bc')
    await fireEvent.click(screen.getByRole('button', { name: 'Undo' }))
    expect((await editor()).state.doc.toString()).toBe('a')
  })

  it('undoes an edit of the raw view as one change', async () => {
    mockFetch({ [path]: page('- a\n'), [`PUT ${path}`]: accept() })
    const { container } = render(PageView, { title: 'Project Alpha' })
    await fireEvent.click(await screen.findByRole('button', { name: 'Raw' }))
    type(await editor('Edit page'), '- new\n')
    type(await editor('Edit page'), '- newer\n')
    expect(undoButton()).toBeNull()
    await fireEvent.click(screen.getByRole('button', { name: 'Rendered' }))
    expect(texts(container)).toEqual(['new', 'newer', 'a'])
    await fireEvent.click(undoButton()!)
    expect(texts(container)).toEqual(['a'])
  })
})
