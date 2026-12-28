import {
  acceptCompletion,
  completionStatus,
  currentCompletions,
  moveCompletionSelection,
  selectedCompletion,
  startCompletion,
} from '@codemirror/autocomplete'
import { EditorView } from '@codemirror/view'
import { fireEvent, render, screen, waitFor } from '@testing-library/svelte'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { api } from '../lib/api'
import Editor from './Editor.svelte'

function view(): EditorView {
  const box = screen.getByRole('textbox', { name: 'Edit' })
  return EditorView.findFromDOM(box.closest('.cm-editor') as HTMLElement)!
}

const typeText = (ed: EditorView, text: string) =>
  ed.dispatch(ed.state.update({ ...ed.state.replaceSelection(text), userEvent: 'input.type' }))

const labels = (ed: EditorView) => currentCompletions(ed.state).map((c) => c.label)
const pause = (ms: number) => new Promise((r) => setTimeout(r, ms))

beforeEach(() => {
  vi.spyOn(api, 'related').mockResolvedValue([])
})
afterEach(() => vi.restoreAllMocks())

describe('Editor', () => {
  it('autocompletes page references from the titles', async () => {
    const onchange = vi.fn()
    render(Editor, { text: 'see ', label: 'Edit', titles: () => ['Project Alpha', 'Books'], onchange })
    const ed = view()
    expect(ed.hasFocus).toBe(true)
    typeText(ed, '[[pro')
    await waitFor(() => expect(currentCompletions(ed.state).map((c) => c.label)).toEqual(['Project Alpha']))
    // Completions only accept once they've been open briefly (interactionDelay).
    await new Promise((r) => setTimeout(r, 100))
    expect(acceptCompletion(ed)).toBe(true)
    expect(ed.state.doc.toString()).toBe('see [[Project Alpha]]')
    expect(onchange).toHaveBeenLastCalledWith('see [[Project Alpha]]')
  })

  it('offers names without a page yet, and says so', async () => {
    render(Editor, { text: '', label: 'Edit', titles: () => ['Gardens of Rome'], unwritten: () => ['Garden'], onchange: () => {} })
    const ed = view()
    typeText(ed, '#gard')
    await waitFor(() => expect(currentCompletions(ed.state).map((c) => c.label)).toEqual(['Gardens of Rome', 'Garden']))
    const options = [...document.querySelectorAll('.cm-tooltip-autocomplete li')]
    expect(options.map((li) => li.querySelector('.cm-completionDetail')?.textContent)).toEqual([undefined, 'no page yet'])
  })

  it('offers nothing outside references', async () => {
    render(Editor, { text: 'plain', label: 'Edit', onchange: () => {} })
    const ed = view()
    startCompletion(ed)
    await new Promise((r) => setTimeout(r, 50))
    expect(currentCompletions(ed.state)).toEqual([])
  })

  it('Page Down scrolls an open popup, else goes to the next block', async () => {
    // jsdom has no layout; CodeMirror counts the options that fit in the popup.
    vi.spyOn(HTMLElement.prototype, 'offsetHeight', 'get').mockReturnValue(20)
    const onkey = vi.fn(() => true)
    render(Editor, { text: '', label: 'Edit', titles: () => ['Project Alpha', 'Project Beta'], onchange: () => {}, onkey })
    const ed = view()
    typeText(ed, '[[pro')
    await waitFor(() => expect(completionStatus(ed.state)).toBe('active'))
    await pause(100)
    await fireEvent.keyDown(ed.contentDOM, { key: 'PageDown' })
    expect(selectedCompletion(ed.state)?.label).toBe('Project Beta')
    expect(onkey).not.toHaveBeenCalled()

    await fireEvent.keyDown(ed.contentDOM, { key: 'Escape' })
    await fireEvent.keyDown(ed.contentDOM, { key: 'PageDown' })
    expect(onkey).toHaveBeenCalledExactlyOnceWith('pageDown', '[[pro', 5)
  })

  it('Escape closes an open popup, else stops editing even while a lookup is pending', async () => {
    const onkey = vi.fn(() => true)
    render(Editor, { text: '', label: 'Edit', titles: () => ['Project Alpha'], onchange: () => {}, onkey })
    const ed = view()
    typeText(ed, '[[pro')
    await waitFor(() => expect(completionStatus(ed.state)).toBe('active'))
    await fireEvent.keyDown(ed.contentDOM, { key: 'Escape' })
    expect(completionStatus(ed.state)).toBeNull()
    expect(onkey).not.toHaveBeenCalled()

    // Just typed a letter: the lookup is still pending.
    typeText(ed, 'j')
    expect(completionStatus(ed.state)).toBe('pending')
    await fireEvent.keyDown(ed.contentDOM, { key: 'Escape' })
    expect(onkey).toHaveBeenCalledWith('escape', '[[proj', 6)
  })
})

describe('related pages', () => {
  const start = (props = {}) => {
    render(Editor, { text: '', label: 'Edit', titles: () => ['Gifted', 'A gift'], onchange: () => {}, ...props })
    return view()
  }

  it('are added below the matches by name, keeping the selected one', async () => {
    vi.mocked(api.related).mockResolvedValue(['Christmas', 'Gifted'])
    const ed = start()
    typeText(ed, '#gi')
    await waitFor(() => expect(labels(ed)).toEqual(['Gifted', 'A gift']))
    await pause(100)
    expect(moveCompletionSelection(true)(ed)).toBe(true)
    expect(selectedCompletion(ed.state)?.label).toBe('A gift')

    await waitFor(() => expect(labels(ed)).toEqual(['Gifted', 'A gift', 'Christmas']))
    expect(selectedCompletion(ed.state)?.label).toBe('A gift')
    const options = [...document.querySelectorAll('.cm-tooltip-autocomplete li')]
    expect(options.map((li) => li.classList.contains('related'))).toEqual([false, false, true])
    expect(options[2]).toHaveTextContent('related')
    expect(api.related).toHaveBeenCalledExactlyOnceWith('gi')
  })

  it('are never what Enter picks, unless chosen', async () => {
    vi.mocked(api.related).mockResolvedValue(['Christmas'])
    const ed = start()
    typeText(ed, '[[presents')
    await waitFor(() => expect(labels(ed)).toEqual(['presents', 'Christmas']))
    expect(selectedCompletion(ed.state)?.label).toBe('presents')
    await pause(100)
    moveCompletionSelection(true)(ed)
    expect(acceptCompletion(ed)).toBe(true)
    expect(ed.state.doc.toString()).toBe('[[Christmas]]')
  })

  it('are looked up once typing pauses, and dropped if it goes on', async () => {
    let answer = (_: string[]) => {}
    vi.mocked(api.related).mockImplementation(() => new Promise((resolve) => (answer = resolve)))
    const ed = start()
    typeText(ed, '#pre')
    await pause(100)
    typeText(ed, 's')
    await waitFor(() => expect(api.related).toHaveBeenCalledExactlyOnceWith('pres'))
    typeText(ed, ' ')
    answer(['Christmas'])
    await pause(100)
    expect(labels(ed)).toEqual([])
  })

  it("don't reopen a popup closed with Escape", async () => {
    vi.mocked(api.related).mockResolvedValue(['Christmas'])
    const ed = start()
    typeText(ed, '#gi')
    await waitFor(() => expect(completionStatus(ed.state)).toBe('active'))
    await fireEvent.keyDown(ed.contentDOM, { key: 'Escape' })
    await pause(450)
    expect(completionStatus(ed.state)).toBeNull()
    expect(api.related).not.toHaveBeenCalled()
  })
})
