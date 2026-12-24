import { fireEvent, render, screen } from '@testing-library/svelte'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { PageView as View } from '../lib/api'
import { mockFetch } from '../test/fetch'
import PageView from './PageView.svelte'

const view = (over: Partial<View> = {}): View => ({
  title: 'Project Alpha',
  kind: 'page',
  path: 'pages/Project Alpha.md',
  journal_date: null,
  aliases: ['Alpha'],
  task: null,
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
afterEach(() => vi.unstubAllGlobals())

describe('PageView', () => {
  it('renders title, properties, outline and backlinks', async () => {
    mockFetch({ '/api/pages/Project%20Alpha': view() })
    const { container } = render(PageView, { title: 'Project Alpha' })

    expect(await screen.findByRole('heading', { level: 1, name: 'Project Alpha' })).toBeInTheDocument()
    expect(document.title).toBe('Project Alpha · Tracker')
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

  it('toggles raw view and remembers it per page', async () => {
    mockFetch({ '/api/pages/Project%20Alpha': view() })
    const { container, unmount } = render(PageView, { title: 'Project Alpha' })
    const toggle = await screen.findByRole('button', { name: 'Raw' })

    await fireEvent.click(toggle)
    expect(container.querySelector('pre.raw')?.textContent).toBe(view().content)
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
    expect(await screen.findByText("This page doesn't exist yet.")).toBeInTheDocument()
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
        task: { state: 'waiting', next: 'call [[Bob]]', deadline: '2026-12-31', days_left: 7, reasons: [] },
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

  it('shows missing task fields and reasons; done tasks keep their properties box clean', async () => {
    mockFetch({
      '/api/pages/T': view({
        title: 'T',
        aliases: [],
        content: 'type:: task\ndeadline:: soon\n\n- x\n',
        task: { state: 'attention', next: null, deadline: 'soon', days_left: null, reasons: ['no_next_step', 'invalid_deadline'] },
        backlinks: [],
      }),
      '/api/pages/D': view({
        title: 'D',
        aliases: [],
        content: 'type:: task\n\n- x\n',
        task: { state: 'done', next: null, deadline: null, days_left: null, reasons: [] },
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

  it('shows loading, then errors', async () => {
    mockFetch({ '/api/pages/Broken': 500 })
    render(PageView, { title: 'Broken' })
    expect(screen.getByText('Loading…')).toBeInTheDocument()
    expect(await screen.findByText(/HTTP 500/)).toBeInTheDocument()
  })
})
