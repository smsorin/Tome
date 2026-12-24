<script lang="ts" module>
  export type EditorKey = 'enter' | 'indent' | 'outdent' | 'mergeUp' | 'up' | 'down' | 'escape'
</script>

<script lang="ts">
  // A CodeMirror 6 editor over one block's raw text (or the whole file).
  // Outline keys are reported to the parent, which turns them into edits.
  import { autocompletion, completionKeymap, completionStatus, type CompletionContext } from '@codemirror/autocomplete'
  import { defaultKeymap, history, historyKeymap, insertTab } from '@codemirror/commands'
  import { EditorState } from '@codemirror/state'
  import { EditorView, keymap, type KeyBinding } from '@codemirror/view'
  import { untrack } from 'svelte'
  import { refCompletions } from '../lib/complete'

  let {
    text,
    cursor = text.length,
    outline = false,
    label,
    titles = () => [],
    onchange,
    onkey = () => false,
    onblur = () => {},
  }: {
    text: string
    cursor?: number
    /** Outline block: Enter, Tab, Shift-Tab and Backspace act on blocks. */
    outline?: boolean
    label: string
    titles?: () => string[]
    onchange: (text: string) => void
    onkey?: (key: EditorKey, text: string, cursor: number) => boolean
    onblur?: (text: string) => void
  } = $props()

  let host: HTMLDivElement

  function complete(ctx: CompletionContext) {
    const line = ctx.state.doc.lineAt(ctx.pos)
    const offset = ctx.pos - line.from
    const found = refCompletions(line.text.slice(0, offset), line.text.slice(offset), titles())
    if (!found) return null
    return { from: line.from + found.from, options: found.options, filter: false }
  }

  $effect(() => {
    const send = (key: EditorKey) => (view: EditorView) => {
      const sel = view.state.selection.main
      return onkey(key, view.state.doc.toString(), sel.head)
    }
    const atStart = (view: EditorView) => view.state.selection.main.empty && view.state.selection.main.head === 0
    const onFirstLine = (view: EditorView) => view.state.doc.lineAt(view.state.selection.main.head).number === 1
    const onLastLine = (view: EditorView) =>
      view.state.doc.lineAt(view.state.selection.main.head).number === view.state.doc.lines
    const keys: KeyBinding[] = [
      { key: 'ArrowUp', run: (v) => onFirstLine(v) && send('up')(v) },
      { key: 'ArrowDown', run: (v) => onLastLine(v) && send('down')(v) },
      ...(outline
        ? [
            { key: 'Enter', run: send('enter') },
            { key: 'Tab', run: (v: EditorView) => (send('indent')(v), true) },
            { key: 'Shift-Tab', run: (v: EditorView) => (send('outdent')(v), true) },
            { key: 'Backspace', run: (v: EditorView) => atStart(v) && send('mergeUp')(v) },
          ]
        : [{ key: 'Tab', run: insertTab }]),
    ]
    const initial = untrack(() => text)
    // Handlers from mount time: the parent identifies editors by them.
    const blur = untrack(() => onblur)
    const view = new EditorView({
      parent: host,
      state: EditorState.create({
        doc: initial,
        selection: { anchor: Math.min(untrack(() => cursor), initial.length) },
        extensions: [
          history(),
          EditorView.lineWrapping,
          EditorView.contentAttributes.of({ 'aria-label': untrack(() => label) }),
          autocompletion({ override: [complete], icons: false, defaultKeymap: false }),
          // Escape closes an open completion popup, else stops editing. The
          // completion keymap's Escape would also swallow it while a lookup
          // is pending (just after typing a letter), so it's bound here, with
          // the extension's own highest-precedence keymap turned off.
          keymap.of([
            { key: 'Escape', run: (v) => completionStatus(v.state) !== 'active' && send('escape')(v) },
            ...completionKeymap,
            ...keys,
            ...defaultKeymap,
            ...historyKeymap,
          ]),
          EditorView.updateListener.of((u) => {
            if (u.docChanged) onchange(u.state.doc.toString())
          }),
          EditorView.domEventHandlers({
            blur: (_e, v) => {
              // Ignore focus moving into the completion popup.
              if (!v.dom.contains(document.activeElement)) blur(v.state.doc.toString())
            },
          }),
        ],
      }),
    })
    view.focus()
    return () => view.destroy()
  })
</script>

<div class="editor" bind:this={host}></div>
