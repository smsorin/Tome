<script lang="ts" module>
  export type EditorKey = 'enter' | 'indent' | 'outdent' | 'mergeUp' | 'mergeDown' | 'up' | 'down' | 'pageUp' | 'pageDown' | 'escape' | 'undo'
</script>

<script lang="ts">
  // A CodeMirror 6 editor over one block's raw text (or the whole file).
  // Outline keys are reported to the parent, which turns them into edits.
  import {
    autocompletion,
    completionKeymap,
    completionStatus,
    startCompletion,
    type CompletionContext,
  } from '@codemirror/autocomplete'
  import { defaultKeymap, history, historyKeymap, insertTab, undoDepth } from '@codemirror/commands'
  import { EditorState } from '@codemirror/state'
  import { EditorView, keymap, type KeyBinding } from '@codemirror/view'
  import { untrack } from 'svelte'
  import { api } from '../lib/api'
  import { nameMatches, refQuery, withRelated, type Completion } from '../lib/complete'

  /** How long typing must pause before related pages are looked up. */
  const RELATED_DELAY = 300

  let {
    text,
    cursor = text.length,
    outline = false,
    label,
    titles = () => [],
    unwritten = () => [],
    focus = true,
    onchange,
    onkey = () => false,
    onblur = () => {},
    onclick = () => {},
  }: {
    text: string
    cursor?: number
    /** Outline block: Enter, Tab, Shift-Tab, Backspace and Delete act on blocks. */
    outline?: boolean
    label: string
    titles?: () => string[]
    /** Names that are linked to but have no page yet, to complete as well. */
    unwritten?: () => string[]
    /** Take the focus right away. */
    focus?: boolean
    onchange: (text: string) => void
    onkey?: (key: EditorKey, text: string, cursor: number) => boolean
    onblur?: (text: string) => void
    onclick?: () => void
  } = $props()

  let host: HTMLDivElement

  function complete(ctx: CompletionContext) {
    const line = ctx.state.doc.lineAt(ctx.pos)
    const offset = ctx.pos - line.from
    const query = refQuery(line.text.slice(0, offset), line.text.slice(offset))
    if (!query) return null
    const from = line.from + query.from
    const key = `${ctx.pos} ${line.text}`
    // Asked again when the related pages have arrived. The matches by name
    // stay the same objects, so CodeMirror keeps the selected one.
    if (last?.key === key) {
      last.options = withRelated(query, last.byName, last.related)
    } else {
      const byName = nameMatches(query, titles(), unwritten())
      last = { key, byName, related: [], options: byName }
      if (query.text && ctx.view) findRelated(ctx.view, query.text, last)
    }
    return { from, options: last.options, filter: false }
  }

  /** The last lookup: at which place, and what was found. */
  type Lookup = { key: string; byName: Completion[]; related: string[]; options: Completion[] }
  let last: Lookup | null = null
  let timer: ReturnType<typeof setTimeout> | undefined
  let closed = false

  /** Looks up related pages once typing pauses, then opens the popup with them. */
  function findRelated(view: EditorView, text: string, lookup: Lookup) {
    clearTimeout(timer)
    // CodeMirror may still ask for completions just after it's destroyed.
    if (closed) return
    timer = setTimeout(async () => {
      const related = await api.related(text)
      // Not if something else was typed, or the popup closed, in the meantime.
      if (last !== lookup || related.length === 0) return
      lookup.related = related
      startCompletion(view)
    }, RELATED_DELAY)
  }

  function forgetRelated() {
    clearTimeout(timer)
    last = null
  }

  $effect(() => {
    const send = (key: EditorKey) => (view: EditorView) => {
      const sel = view.state.selection.main
      return onkey(key, view.state.doc.toString(), sel.head)
    }
    const atStart = (view: EditorView) => view.state.selection.main.empty && view.state.selection.main.head === 0
    const atEnd = (view: EditorView) =>
      view.state.selection.main.empty && view.state.selection.main.head === view.state.doc.length
    /** The cursor is in the same row as the position `end`, as shown: long lines take up several. */
    const inRowOf = (view: EditorView, end: number) => {
      const { head, assoc } = view.state.selection.main
      const cursor = view.coordsAtPos(head, assoc || 1)
      const other = view.coordsAtPos(end)
      // Nothing is laid out: by the lines of the text.
      if (!cursor || !other) return view.state.doc.lineAt(head).number === view.state.doc.lineAt(end).number
      return Math.abs(cursor.top - other.top) < (cursor.bottom - cursor.top) / 2
    }
    const keys: KeyBinding[] = [
      // Nothing left to undo here: what was done before, on the page.
      { key: 'Mod-z', run: (v) => undoDepth(v.state) === 0 && send('undo')(v) },
      { key: 'ArrowUp', run: (v) => inRowOf(v, 0) && send('up')(v) },
      { key: 'ArrowDown', run: (v) => inRowOf(v, v.state.doc.length) && send('down')(v) },
      // An open completion popup takes them first, to scroll.
      { key: 'PageUp', run: send('pageUp') },
      { key: 'PageDown', run: send('pageDown') },
      ...(outline
        ? [
            { key: 'Enter', run: send('enter') },
            { key: 'Tab', run: (v: EditorView) => (send('indent')(v), true) },
            { key: 'Shift-Tab', run: (v: EditorView) => (send('outdent')(v), true) },
            { key: 'Backspace', run: (v: EditorView) => atStart(v) && send('mergeUp')(v) },
            { key: 'Delete', run: (v: EditorView) => atEnd(v) && send('mergeDown')(v) },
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
          autocompletion({
            override: [complete],
            icons: false,
            defaultKeymap: false,
            optionClass: (c) => (c.detail === 'related' ? 'related' : ''),
          }),
          // Escape closes an open completion popup, else stops editing. The
          // completion keymap's Escape would also swallow it while a lookup
          // is pending (just after typing a letter), so it's bound here, with
          // the extension's own highest-precedence keymap turned off.
          keymap.of([
            { key: 'Escape', run: () => (forgetRelated(), false) },
            { key: 'Escape', run: (v) => completionStatus(v.state) !== 'active' && send('escape')(v) },
            ...completionKeymap,
            ...keys,
            ...defaultKeymap,
            ...historyKeymap,
          ]),
          EditorView.updateListener.of((u) => {
            if (u.docChanged || u.selectionSet) forgetRelated()
            if (u.docChanged) onchange(u.state.doc.toString())
          }),
          EditorView.domEventHandlers({
            mousedown: () => onclick(),
            blur: (_e, v) => {
              // Ignore focus moving into the completion popup.
              if (!v.dom.contains(document.activeElement)) blur(v.state.doc.toString())
            },
          }),
        ],
      }),
    })
    if (focus) view.focus()
    return () => {
      closed = true
      forgetRelated()
      view.destroy()
    }
  })
</script>

<div class="editor" bind:this={host}></div>
