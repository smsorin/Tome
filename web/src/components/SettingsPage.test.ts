import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte'
import { afterEach, describe, expect, it, vi } from 'vitest'
import type { LogLine, Settings, Status } from '../lib/api'
import { connection } from '../lib/connection.svelte'
import { privacy } from '../lib/privacy.svelte'
import { mockFetch } from '../test/fetch'
import SettingsPage from './SettingsPage.svelte'

const settings: Settings = {
  text: '[ai.embeddings]\nprovider = "gemini"\n',
  form: {
    assistant: { on: false, provider: 'claude', model: null },
    embeddings: { on: true, provider: 'gemini', model: null },
    min_similarity: 0.5,
    fragments: true,
    ranking: { on: false, provider: 'claude', model: null },
    spelling: true,
    words: ['traefik'],
  },
  error: null,
  providers: [
    { name: 'claude', default_model: 'claude-x', default_quick_model: 'claude-q', default_embedding_model: null, key_variable: 'ANTHROPIC_API_KEY', has_key: false },
    { name: 'gemini', default_model: 'gemini-x', default_quick_model: 'gemini-q', default_embedding_model: 'gemini-e', key_variable: 'GEMINI_API_KEY', has_key: true },
  ],
}
const quiet: Status = { embeddings: null, commits: { last: null, waiting: 0, due: null, error: null } }
const base = { '/api/settings': settings, '/api/status': quiet, '/api/logs?after=0': [] }

afterEach(() => {
  vi.useRealTimers()
  vi.unstubAllGlobals()
  connection.online = true
  privacy.on = false
})

describe('SettingsPage: .tracker', () => {
  it('offers to rank the notes shown while writing, if they are shown', async () => {
    mockFetch(base)
    render(SettingsPage)
    const rank = within(await screen.findByRole('group', { name: 'Most relevant notes' }))
    await fireEvent.click(rank.getByRole('checkbox'))
    expect(rank.getByLabelText('Model')).toHaveAttribute('placeholder', 'claude-q (default)')
    await fireEvent.click(screen.getByLabelText(/Show related notes/))
    expect(screen.queryByRole('group', { name: 'Most relevant notes' })).toBeNull()
  })

  it('changes the spelling settings', async () => {
    let sent: Settings['form'] = null
    mockFetch({
      ...base,
      'PUT /api/settings': (body: { change: { form: Settings['form'] } }) => {
        sent = body.change.form
        return { ...settings, form: sent }
      },
    })
    render(SettingsPage)
    const spelling = within(await screen.findByRole('group', { name: 'Spelling' }))
    const words = spelling.getByLabelText('Your words')
    expect(words).toHaveValue('traefik')
    // A new line stays while it's typed, though there's no word on it yet.
    await fireEvent.input(words, { target: { value: 'traefik\n' } })
    expect(words).toHaveValue('traefik\n')
    expect(screen.getByRole('button', { name: 'Save' })).toBeDisabled()
    await fireEvent.input(words, { target: { value: 'traefik\n homelab\n' } })
    await fireEvent.click(screen.getByRole('button', { name: 'Save' }))
    await waitFor(() => expect(words).toHaveValue('traefik\nhomelab'))
    expect(sent!.words).toEqual(['traefik', 'homelab'])
    await fireEvent.click(spelling.getByRole('checkbox'))
    expect(spelling.queryByLabelText('Your words')).toBeNull()
  })

  it('changes it with the form', async () => {
    const sent: unknown[] = []
    mockFetch({
      ...base,
      'PUT /api/settings': (body: { change: { form: Settings['form'] } }) => {
        sent.push(body)
        return { ...settings, text: 'new', form: body.change.form }
      },
    })
    render(SettingsPage)
    const save = await screen.findByRole('button', { name: 'Save' })
    expect(save).toBeDisabled()
    expect(screen.queryByRole('button', { name: 'Undo' })).toBeNull()
    // Embeddings: only the provider that has them.
    const byMeaning = within(screen.getByRole('group', { name: 'Find by meaning' }))
    expect(byMeaning.getAllByRole('option').map((o) => o.textContent)).toEqual(['Google Gemini'])
    expect(byMeaning.getByLabelText('Model')).toHaveAttribute('placeholder', 'gemini-e (default)')

    const ask = within(screen.getByRole('group', { name: 'Ask AI' }))
    expect(ask.queryByLabelText('Provider')).toBeNull()
    await fireEvent.click(ask.getByRole('checkbox'))
    expect(ask.getByText(/ANTHROPIC_API_KEY isn't set/)).toBeInTheDocument()
    await fireEvent.input(ask.getByLabelText('Model'), { target: { value: ' claude-y ' } })
    // Another provider doesn't know that model.
    await fireEvent.change(ask.getByLabelText('Provider'), { target: { value: 'gemini' } })
    expect(ask.getByLabelText('Model')).toHaveValue('')
    expect(ask.queryByText(/isn't set/)).toBeNull()
    await fireEvent.input(ask.getByLabelText('Model'), { target: { value: ' gemini-y ' } })

    // Not while there's something to save.
    expect(screen.getByRole('button', { name: 'Raw' })).toBeDisabled()
    const similarity = byMeaning.getByLabelText('Least similarity')
    await fireEvent.input(similarity, { target: { value: '' } })
    expect(save).toBeDisabled()
    await fireEvent.input(similarity, { target: { value: '0.6' } })
    await fireEvent.click(save)
    expect(await screen.findByText('Saved, and in effect.')).toBeInTheDocument()
    const form = { ...settings.form, assistant: { on: true, provider: 'gemini', model: 'gemini-y' }, min_similarity: 0.6 }
    expect(sent).toEqual([{ base: settings.text, change: { form } }])
    expect(save).toBeDisabled()
  })

  it('changes it as text, and shows why it was refused', async () => {
    let answer: unknown = 400
    const bodies: unknown[] = []
    mockFetch({ ...base, 'PUT /api/settings': (body: unknown) => (bodies.push(body), answer) })
    render(SettingsPage)
    await fireEvent.click(await screen.findByRole('button', { name: 'Raw' }))
    const box = screen.getByRole('textbox', { name: '.tracker' })
    expect(box).toHaveValue(settings.text)
    await fireEvent.input(box, { target: { value: 'oops' } })
    await fireEvent.click(screen.getByRole('button', { name: 'Undo' }))
    expect(box).toHaveValue(settings.text)

    await fireEvent.input(box, { target: { value: '# new' } })
    await fireEvent.click(screen.getByRole('button', { name: 'Save' }))
    expect(await screen.findByRole('alert')).toHaveTextContent('failed with 400')
    expect(box).toHaveValue('# new')

    answer = { ...settings, text: '# new' }
    await fireEvent.click(screen.getByRole('button', { name: 'Save' }))
    expect(await screen.findByText('Saved, and in effect.')).toBeInTheDocument()
    const body = { base: settings.text, change: { text: '# new' } }
    expect(bodies).toEqual([body, body])
    await fireEvent.click(screen.getByRole('button', { name: 'Rendered' }))
    expect(screen.getByRole('group', { name: 'Ask AI' })).toBeInTheDocument()
  })

  it('shows only the text while it has a mistake', async () => {
    mockFetch({ ...base, '/api/settings': { ...settings, text: '[x]', form: null, error: 'line 1: unknown field `x`' } })
    render(SettingsPage)
    expect(await screen.findByText(/won't start with it: line 1: unknown field `x`/)).toBeInTheDocument()
    expect(screen.getByRole('textbox')).toHaveValue('[x]')
    expect(screen.queryByRole('button', { name: 'Rendered' })).toBeNull()
  })

  it('needs the server', async () => {
    vi.stubGlobal('fetch', () => Promise.reject(new TypeError('offline')))
    render(SettingsPage)
    expect(await screen.findByRole('alert')).toHaveTextContent("can't be reached")
  })
})

describe('SettingsPage: status and log', () => {
  const now = Math.floor(Date.now() / 1000)
  const working: Status = {
    embeddings: { model: 'gemini-e', state: 'waiting', done: 1200, total: 3400, error: 'rate limit', next_try: now + 300 },
    commits: { last: now - 7200, waiting: 2, due: now + 600, error: 'jj is broken' },
  }

  it('says how the work in the background is going', async () => {
    mockFetch({ ...base, '/api/status': working })
    render(SettingsPage)
    expect(await screen.findByText(/1,200 of 3,400 sentences/)).toBeInTheDocument()
    expect(screen.getByRole('progressbar')).toHaveAttribute('max', '3400')
    expect(screen.getByText('rate limit')).toBeInTheDocument()
    expect(screen.getByText('Next try in 5 minutes.')).toBeInTheDocument()
    expect(screen.getByText('2 hours ago')).toBeInTheDocument()
    expect(screen.getByText('jj is broken')).toBeInTheDocument()
    expect(screen.getByText(/2 files, next commit in 10 minutes/)).toBeInTheDocument()
  })

  it('looks again every few seconds, but not in the background', async () => {
    vi.useFakeTimers()
    const line = (id: number, level: string, text: string): LogLine => ({ id, time: now, level, text })
    const embeddings = { ...working.embeddings!, error: null, next_try: null }
    const routes: Record<string, unknown> = {
      ...base,
      '/api/status': { ...quiet, embeddings: { ...embeddings, state: 'ready' }, commits: { ...quiet.commits, waiting: 1 } },
      '/api/logs?after=0': [line(5, 'INFO', 'one')],
      '/api/logs?after=5': [line(5, 'INFO', 'one'), line(6, 'WARN', 'two')],
      '/api/logs?after=6': [],
    }
    const fetch = mockFetch(routes)
    render(SettingsPage)
    await vi.advanceTimersByTimeAsync(0)
    expect(screen.getByText(/Up to date: 1,200 sentences/)).toBeInTheDocument()
    expect(screen.getByText('1 file')).toBeInTheDocument()
    const log = screen.getByRole('log')
    expect(log.children).toHaveLength(1)

    await vi.advanceTimersByTimeAsync(5000)
    expect([...log.children].map((l) => l.textContent?.replace(/^\S+( \d\S+)? /, ''))).toEqual(['INFO one', 'WARN two'])
    routes['/api/status'] = { ...quiet, embeddings: { ...embeddings, state: 'off', error: 'no memory' } }
    await vi.advanceTimersByTimeAsync(5000)
    expect(screen.getByText(/Can't work/)).toBeInTheDocument()
    expect(screen.getByText('no memory')).toBeInTheDocument()

    const calls = fetch.mock.calls.length
    const visibility = vi.spyOn(document, 'visibilityState', 'get').mockReturnValue('hidden')
    await vi.advanceTimersByTimeAsync(20000)
    expect(fetch.mock.calls).toHaveLength(calls)
    visibility.mockRestore()
    routes['/api/status'] = 500
    await vi.advanceTimersByTimeAsync(5000)
    expect(screen.getByText(/HTTP 500/)).toBeInTheDocument()
  })

  it('blurs the log in privacy mode, as it names pages', async () => {
    privacy.on = true
    mockFetch(base)
    render(SettingsPage)
    await waitFor(() => expect(screen.getByText('None yet')).toBeInTheDocument())
    expect(screen.getByRole('log')).toHaveAttribute('data-veiled')
  })
})
