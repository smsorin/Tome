import { render, screen } from '@testing-library/svelte'
import { afterEach, describe, expect, it, vi } from 'vitest'
import App from './App.svelte'
import type { PageSummary } from './lib/api'

const page = (title: string, kind: 'page' | 'journal'): PageSummary => ({
  id: title.toLowerCase(),
  title,
  kind,
  path: `${kind}s/${title}.md`,
  journal_date: kind === 'journal' ? title : null,
})

function mockPages(pages: PageSummary[]) {
  vi.stubGlobal('fetch', vi.fn().mockResolvedValue(new Response(JSON.stringify(pages))))
}

afterEach(() => vi.unstubAllGlobals())

describe('App', () => {
  it('lists journals newest first and pages in the sidebar', async () => {
    mockPages([
      page('Alpha', 'page'),
      page('2026-12-20', 'journal'),
      page('2026-12-24', 'journal'),
    ])
    render(App)

    expect(await screen.findByText('3 pages loaded.')).toBeInTheDocument()
    const items = screen.getAllByRole('listitem').map((li) => li.textContent)
    expect(items).toEqual(['2026-12-24', '2026-12-20', 'Alpha'])
    expect(screen.getByRole('button', { name: 'Today' })).toBeDisabled()
  })

  it('shows an error when the page list cannot be loaded', async () => {
    vi.stubGlobal('fetch', vi.fn().mockResolvedValue(new Response('', { status: 503 })))
    render(App)
    expect(await screen.findByText(/HTTP 503/)).toBeInTheDocument()
  })
})
