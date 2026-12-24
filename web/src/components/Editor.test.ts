import { acceptCompletion, currentCompletions, startCompletion } from '@codemirror/autocomplete'
import { EditorView } from '@codemirror/view'
import { render, screen, waitFor } from '@testing-library/svelte'
import { describe, expect, it, vi } from 'vitest'
import Editor from './Editor.svelte'

function view(): EditorView {
  const box = screen.getByRole('textbox', { name: 'Edit' })
  return EditorView.findFromDOM(box.closest('.cm-editor') as HTMLElement)!
}

const typeText = (ed: EditorView, text: string) =>
  ed.dispatch(ed.state.update({ ...ed.state.replaceSelection(text), userEvent: 'input.type' }))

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

  it('offers nothing outside references', async () => {
    render(Editor, { text: 'plain', label: 'Edit', onchange: () => {} })
    const ed = view()
    startCompletion(ed)
    await new Promise((r) => setTimeout(r, 50))
    expect(currentCompletions(ed.state)).toEqual([])
  })
})
