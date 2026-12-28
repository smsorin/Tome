<script lang="ts">
  // One page: rendered outline with inline block editing (E1, E3), or the
  // whole file in a raw editor (E2). Edits autosave (E5).
  import { onDestroy, untrack } from 'svelte'
  import { api, OfflineError, type PageData, type SaveResult } from '../lib/api'
  import {
    appendBlock,
    hasConflict,
    indentBlock,
    mergeDown,
    mergeUp,
    moveBlock,
    outdentBlock,
    segments,
    segmentText,
    segmentTexts,
    setSegmentText,
    splitBlock,
    switchMarker,
    tidy,
    type Edit,
  } from '../lib/edit'
  import { pageRefs, parsePage, rootBlock } from '../lib/outline'
  import { blockKey, privacy, propsKey, rawKey as rawPrivacyKey, veiled } from '../lib/privacy.svelte'
  import { forgetCycles } from '../lib/cycle'
  import { sourceOffset } from '../lib/click'
  import { TypedDeadline } from '../lib/deadline'
  import { loadPages, loadUnwritten, pageList } from '../lib/pages.svelte'
  import { pageHref, redirect } from '../lib/router.svelte'
  import { refresh } from '../lib/changes.svelte'
  import { connection } from '../lib/connection.svelte'
  import { rememberPage } from '../lib/offline'
  import { pendingFor } from '../lib/outbox.svelte'
  import { Saver } from '../lib/saver.svelte'
  import { correct, replaceWord, withMarks, wordOf, type Mark, type Marked } from '../lib/spelling'
  import Backlinks from './Backlinks.svelte'
  import Fragments, { type Writing } from './Fragments.svelte'
  import Icon from './Icon.svelte'
  import Editor, { type EditorKey } from './Editor.svelte'
  import Outline from './Outline.svelte'
  import PageTitle from './PageTitle.svelte'
  import TaskBanner from './TaskBanner.svelte'
  import WordMenu from './WordMenu.svelte'

  /** How long nothing must be edited before changes from elsewhere are shown (ms). */
  const SETTLE_MS = 300
  // Shown in the task banner instead of as page properties.
  const TASK_KEYS = ['type', 'next', 'blocker', 'deadline']

  /** `today`: open today's journal (server date), and with `write`, put the cursor in a new block at the end (J1). */
  let { title = '', today = false, write = false }: { title?: string; today?: boolean; write?: boolean } = $props()

  let page = $state<PageData | null>(null)
  let error = $state<string | null>(null)
  /** Offline, with no copy of the page: expected, so not shown as an error. */
  let missing = $state(false)
  let content = $state('')
  let raw = $state(false)
  let saver = $state<Saver | null>(null)
  /** The segment being edited; `key` changes whenever the editor must be re-created. */
  let editing = $state<{ index: number; cursor: number; key: number } | null>(null)
  let rawKey = $state(0)
  /** Whether the raw editor takes the focus when it's created. */
  let rawFocus = true
  /** The raw editor was clicked or typed into, and still has the focus. */
  let rawUsed = false
  let moving = $state(false)
  let moveError = $state<string | null>(null)
  /** Content before an empty block was added for typing into; restored if nothing was typed. */
  let beforeAppend: string | null = null
  /**
   * The editor's text, when it has changes not yet in `content`. They're put
   * there when the editor is left. Until then autosaves send them, but leave
   * `content` and the editor alone: what's being typed may not be part of the
   * edited block yet (a new line, a half-typed property name).
   */
  let draft: string | null = null
  /** Turns a deadline typed in words into a date, in what's saved and when the editor is left (D-050). */
  const deadline = new TypedDeadline()
  /** Content before it was edited in the raw view; null if it wasn't. */
  let rawBefore: string | null = null
  let keys = 0
  /** What `content` was before each change made here, and what was edited then: to undo them (D-062). */
  let steps = $state.raw<{ content: string; editing: { index: number; cursor: number } | null }[]>([])
  const MAX_STEPS = 100
  /** A block's dot is pressed: the blocks stay where they are. */
  let grabbed = false
  /** Edited since it was opened: only then is it tidied when it's left. */
  let edited = false
  /** The text in the editor with this key, once it was typed into. */
  let typed = $state.raw<{ key: number; text: string } | null>(null)
  /** What's being edited was typed into: its spelling is checked when it's left. */
  let touched = false
  /** The marked words of blocks, by the block's text. */
  let marks = $state.raw(new Map<string, Mark[]>())
  /** The marked word that was clicked, and the block it's in. */
  let word = $state.raw<{ in: Marked; mark: Mark; anchor: HTMLElement } | null>(null)
  /** The page is being left: what's saved is tidied. */
  let leaving = false

  const segs = $derived(segments(content))
  // Segment 0 is the page properties. The task banner edits those: the task's keys are there.
  const hasProps = $derived(segs[0]?.kind === 'props')
  const conflict = $derived(hasConflict(content))
  const rawView = $derived(raw || conflict)
  const titles = () => pageList.pages.map((p) => p.title)
  const unwritten = () => [...pageList.unwritten]
  /** The names that the page on the server links to. */
  let links = ''
  const rawStorageKey = (t: string) => `tracker:raw:${t.toLowerCase()}`

  const fetchPage = (t = title) => (today ? api.today() : api.page(t))

  /** Loads the page and shows it, in place of any other. */
  function load(): Promise<void> {
    return fetchPage().then(show, (e: unknown) => {
      error = String(e)
      missing = e instanceof OfflineError
    })
  }

  async function show(p: PageData) {
    // An edit of this page that hasn't reached the server yet (O5) wins
    // over what was loaded: it's newer, and it's sent again from its base.
    const queued = await pendingFor(p.title).catch(() => undefined)
    if (destroyed) return
    error = null
    missing = false
    page = p
    links = pageRefs(p.content)
    content = queued?.content ?? p.content
    steps = []
    rawBefore = null
    document.title = `${p.title} · Tome`
    raw = localStorage.getItem(rawStorageKey(p.title)) === '1'
    saver?.dispose()
    saver = new Saver({ title: p.title, version: queued?.base ?? p.version, content: currentContent, saved, typing, queued })
    void saver.retry()
    if (write && !hasConflict(content)) {
      raw = false
      startAppend()
    }
  }

  // App re-creates this component per title ({#key}).
  forgetCycles()
  $effect(() => void load())

  let destroyed = false
  const flushOnHide = () => {
    if (edited) {
      const text = currentContent()
      leaving = true
      if (currentContent() !== text) saver?.change()
    }
    void saver?.flush(true)
  }
  // Phones often stop an app in the background without a `pagehide`.
  const flushInBackground = () => {
    if (document.visibilityState === 'hidden') void saver?.flush()
  }
  window.addEventListener('pagehide', flushOnHide)
  document.addEventListener('visibilitychange', flushInBackground)
  onDestroy(() => {
    destroyed = true
    clearTimeout(settling)
    window.removeEventListener('pagehide', flushOnHide)
    document.removeEventListener('visibilitychange', flushInBackground)
    flushOnHide()
    saver?.dispose()
  })

  // Back online, or shown again: send what was kept on this device meanwhile,
  // and show what changed elsewhere (D-049).
  $effect(() => {
    void refresh.count
    if (connection.online) untrack(() => void reload())
  })

  /** Something here isn't on the server yet, or is being typed: then it's left alone, and merged when saved. */
  const busy = () => destroyed || moving || grabbed || !saver!.clean || typing()

  /** The cursor is in a new block at the end that nothing was typed into yet. */
  const appending = () => editing !== null && beforeAppend !== null && segs[editing.index].kind === 'block'

  /** Something has the user's focus: then nothing but the user changes the page (D-056). */
  const typing = () => (editing !== null && !appending()) || rawUsed

  /** A reload was skipped because of what's being edited. */
  let missed = false
  let settling: ReturnType<typeof setTimeout> | undefined

  /** Soon, unless something is edited again by then: shows what came from elsewhere meanwhile.
   * Not at once, as the page would move under a click that has just ended the editing. */
  function settle() {
    clearTimeout(settling)
    settling = setTimeout(() => {
      if (!saver || busy()) return
      if (saver.held) {
        const text = saver.held.content
        saver.shown()
        replace(text)
      }
      if (missed) void reload()
    }, SETTLE_MS)
  }

  /** Shows the page's new content from the server. */
  function replace(text: string) {
    const again = appending()
    content = text
    steps = [] // they'd undo what came from elsewhere
    rawBefore = null
    draft = null
    editing = null
    beforeAppend = null
    privacy.open = null // blocks may have moved
    if (rawView) {
      rawFocus = false // it may be elsewhere by now
      rawKey++
    } else if (again) startAppend()
  }

  let reloading = false
  async function reload() {
    if (reloading) return
    reloading = true
    try {
      if (!page) {
        if (missing) await load()
        return
      }
      await saver!.retry()
      missed = typing()
      if (busy()) return
      const version = saver!.version
      // By its title now, if it was renamed on another device since.
      const p = await fetchPage(page.title).catch(() => null)
      // A copy from this device is no news.
      missed = typing()
      if (!p || !connection.online || busy() || saver!.version !== version) return
      if (p.title !== page.title) {
        // Today is another day by now.
        editing = null
        beforeAppend = null
        await show(p)
        return
      }
      const unchanged = p.content === (beforeAppend ?? content)
      page = p
      saver!.shown(p.version)
      if (!unchanged) replace(p.content)
    } finally {
      reloading = false
    }
  }

  /** In privacy mode, what's being edited stays readable: its top-level block, or the page properties. */
  function reveal() {
    if (!page || !editing) return
    const block = editing.index - (hasProps ? 1 : 0)
    privacy.open = block < 0 ? propsKey(page.title) : blockKey(page.title, rootBlock(parsePage(content).blocks, block))
  }
  $effect.pre(reveal)

  /** `content`, with the marked words. */
  const shown = $derived.by(() => {
    if (marks.size === 0) return content
    return segmentTexts(content).reduce((out, text, i) => {
      const found = i === editing?.index ? undefined : marks.get(text)
      return found?.length ? setSegmentText(out, i, withMarks({ text, marks: found })) : out
    }, content)
  })

  /** The block being written, for finding related notes. */
  const writing = $derived.by((): Writing | null => {
    if (!editing || rawView || segs[editing.index]?.kind !== 'block') return null
    const texts = segmentTexts(content)
    const parents: string[] = []
    for (let p = segs[editing.index].parent; p !== null; p = segs[p].parent) parents.unshift(texts[p])
    return { key: editing.key, text: typed?.key === editing.key ? typed.text : texts[editing.index], parents }
  })

  /** Corrects and marks the words in a block that was just left (D-061). */
  async function checkSpelling(text: string) {
    if (text.trim() === '') return
    const found = await api.spelling(page!.title, text)
    if (found.length) rewrite(text, correct(text, found))
  }

  /** Changes the block with the text `old`, unless it was changed since, or is being edited. */
  function rewrite(old: string, { text, marks: found }: Marked) {
    if (destroyed || moving || rawView) return
    const i = segmentTexts(content).findIndex((text, i) => i !== editing?.index && text === old)
    if (i < 0) return
    marks = new Map(marks).set(text, found)
    if (text === old) return
    const appended = beforeAppend && setSegmentText(beforeAppend, i, text)
    if (appended === null) change(setSegmentText(content, i, text))
    else {
      const all = setSegmentText(content, i, text)
      change(appended)
      content = all
      beforeAppend = appended
    }
    changed()
  }

  function openWord(index: number, n: number, anchor: HTMLElement) {
    const text = segmentText(content, index)
    const found = marks.get(text)
    if (found?.[n]) word = { in: { text, marks: found }, mark: found[n], anchor }
  }

  function replaceIt(to: string) {
    rewrite(word!.in.text, replaceWord(word!.in, word!.mark, to))
    word = null
  }

  /** The word is right as it was written: puts it back if it was corrected, and never reports it again. */
  function keepWord() {
    const right = word!.mark.was ?? wordOf(word!.in.text, word!.mark)
    replaceIt(right)
    api.addWord(right).catch((e: Error) => (moveError = `“${right}” isn't kept as a word: ${e.message}`))
  }

  /** Puts the editor's pending text into `content`, when leaving the editor. */
  function commit() {
    putDraft()
    if (touched && editing && segs[editing.index].kind !== 'props') void checkSpelling(segmentText(content, editing.index))
    touched = false
  }

  /** Changes `content` in a way that can be undone. An empty block added for typing into is no change. */
  function change(text: string) {
    const before = beforeAppend ?? content
    content = text
    if (text === before) return
    const at = editing && { index: editing.index, cursor: editing.cursor }
    steps = [...steps.slice(1 - MAX_STEPS), { content: before, editing: at }]
  }

  /** Takes the last change back. `edit`: goes on editing where that was. */
  function undo(edit = false) {
    commit()
    const last = steps.at(-1)
    if (!last || rawView) return
    steps = steps.slice(0, -1)
    word = null
    editing = null
    beforeAppend = null
    content = last.content
    if (edit && last.editing && last.editing.index < segs.length) editing = { ...last.editing, key: ++keys }
    changed()
    if (!editing) leave()
  }

  function onUndoKey(e: KeyboardEvent) {
    if (e.key !== 'z' || !(e.ctrlKey || e.metaKey) || e.shiftKey || e.altKey || e.defaultPrevented) return
    // Text fields have an undo of their own; the block editor calls `undo` itself.
    if ((e.target as Element).closest?.('input, textarea, [contenteditable]') || steps.length === 0) return
    e.preventDefault()
    undo()
  }

  /** Drops a dragged block. */
  function move(index: number, before: number, depth: number) {
    const moved = moveBlock(content, index, before, depth)
    if (!moved || moved.content === content) return
    change(moved.content)
    privacy.open = null // blocks have moved
    changed()
    leave()
  }

  function grab(held: boolean) {
    if (held && editing) stopEdit()
    grabbed = held
    if (!held) settle()
  }

  function putDraft() {
    if (!editing || draft === null) return
    const text = draft
    draft = null
    change(deadline.resolve(setSegmentText(content, editing.index, text), content))
    // Clearing page properties or text before the first bullet removes that segment.
    if (segs.length === 0) editing = null
    else editing.index = Math.min(editing.index, segs.length - 1)
  }

  /** The page with what's been typed so far, for saving. */
  function currentContent() {
    const text =
      editing && draft !== null
        ? deadline.resolve(setSegmentText(content, editing.index, draft), content)
        : rawBefore === null
          ? content
          : deadline.resolve(content, rawBefore)
    return leaving ? tidy(text) : text
  }

  /** The page was edited: save it soon. */
  function changed() {
    edited = true
    leaving = false // the browser brought a closed page back
    saver?.change()
  }

  function saved(result: SaveResult) {
    const linksBefore = links
    links = pageRefs(result.content)
    if (page && result.renamed_to) {
      // Renamed on another device. Only the title changes, not what's being edited.
      page.title = result.renamed_to
      document.title = `${page.title} · Tome`
      history.replaceState({}, '', pageHref(page.title))
      void loadPages()
    }
    const kindChanged = !!page && page.task?.kind !== result.task?.kind
    if (page) {
      page.task = result.task
      page.color = result.color
      // Keep the sidebar calendar's color in step.
      const listed = pageList.pages.find((p) => p.path === result.path)
      if (listed) {
        listed.color = result.color
        // For the "Recent" order: just edited. (New mentions show on the next load.)
        listed.edited = Math.floor(Date.now() / 1000)
      }
    }
    if (page && page.path === null && result.path !== null) {
      page.path = result.path
      void loadPages()
    } else if (kindChanged) {
      // Became a task or spark, or stopped being one: the badge on links to it changes.
      void loadPages()
    } else if (links !== linksBefore) {
      // Autocomplete offers names as soon as they're used, also without a page.
      void loadUnwritten()
    }
    // The offline copy: what the server now has, at the version it has it.
    if (page) void rememberPage({ ...$state.snapshot(page), content: result.content, version: result.version })
    settle()
  }

  function startEdit(index: number, cursor?: number) {
    // Cleared page properties or text before the first bullet are gone once left: what's below moves up.
    if (editing && draft === '' && segs[editing.index].kind !== 'block' && index > editing.index) index--
    commit()
    // Something added for typing into, but left empty, is dropped.
    if (beforeAppend !== null) content = beforeAppend
    beforeAppend = null
    // An unclosed code fence takes in the blocks below it.
    index = Math.min(index, segs.length - 1)
    editing = { index, cursor: cursor ?? segmentText(content, index).length, key: ++keys }
  }

  /** Edits a clicked block with the cursor where the click was (`before`: see lib/click.ts). */
  function clickEdit(index: number, before: string | null) {
    commit()
    const text = segmentText(content, index)
    editing = { index, cursor: before === null ? text.length : sourceOffset(text, before), key: ++keys }
  }

  /** Switches a clicked task marker (M7), without opening the editor. */
  function clickMarker(index: number) {
    if (editing) stopEdit()
    const switched = switchMarker(content, index)
    if (switched === null) return
    change(switched)
    changed()
  }

  /** Marks the task done or reopens it: saves what's unsaved, then the server moves its file. */
  async function moveTask() {
    const to = page!.task!.state === 'done' ? 'open' : 'done'
    moving = true
    moveError = null
    stopEdit()
    await saver!.flush()
    // Not saved, or with a conflict to resolve first: the page says so.
    if (!['queued', 'error'].includes(saver!.status) && !hasConflict(saver!.held?.content ?? content)) {
      try {
        const moved = await api.moveTask(page!.title, to)
        // Only what the move changed: edits made meanwhile stay, and are
        // merged into the moved file from the version they're based on.
        Object.assign(page!, { path: moved.path, task: moved.task, blocks: moved.blocks, backlinks: moved.backlinks })
        void loadPages()
      } catch (e) {
        moveError = `${to === 'done' ? 'Not marked done' : 'Not reopened'}: ${e instanceof Error ? e.message : String(e)}`
      }
    }
    moving = false
    settle()
  }

  /** Saves what's unsaved, then has the server rename the page and the links to it, and goes there. */
  async function rename(to: string): Promise<string | null> {
    moving = true
    stopEdit()
    await saver!.flush()
    let error: string | null = null
    if (['queued', 'error'].includes(saver!.status)) error = "this page's last changes couldn't be saved."
    else {
      try {
        const renamed = await api.rename(page!.title, to)
        void loadPages()
        redirect(pageHref(renamed.title)) // opens it anew
      } catch (e) {
        error = e instanceof Error ? e.message : String(e)
      }
    }
    moving = false
    settle()
    return error
  }

  /** Edits the page properties from the task banner, at the end of property `key`'s line.
   * If there is none, it's added, but only kept once something is typed. */
  function bannerEdit(key: string | null) {
    commit()
    let text = segmentText(content, 0)
    const line = key === null ? -1 : text.split('\n').findIndex((l) => l.toLowerCase().startsWith(`${key}::`))
    if (key !== null && line < 0) {
      beforeAppend = content
      content = setSegmentText(content, 0, `${text}\n${key}:: `)
      text = segmentText(content, 0)
    }
    const cursor = line < 0 ? text.length : text.split('\n').slice(0, line + 1).join('\n').length
    editing = { index: 0, cursor, key: ++keys }
  }

  function apply(edit: Edit) {
    draft = null
    change(edit.content)
    beforeAppend = null
    editing = { index: edit.focus, cursor: edit.cursor, key: ++keys }
    changed()
  }

  /** Edits a new empty block at the end of the page, without saving it yet. */
  function startAppend() {
    const edit = appendBlock(content)
    if (edit.content !== content) beforeAppend = content
    content = edit.content
    editing = { index: edit.focus, cursor: 0, key: ++keys }
  }

  /** Click below the last entry: a new one there. */
  function addBelow() {
    stopEdit()
    startAppend()
  }

  function onchange(text: string) {
    draft = text
    typed = { key: editing!.key, text }
    touched = true
    if (editing!.index === 0) deadline.typed(text) // the page properties, if any
    beforeAppend = null
    changed()
  }

  function onkey(key: EditorKey, text: string, cursor: number): boolean {
    const i = editing!.index
    const block = segs[i].kind === 'block'
    switch (key) {
      case 'enter':
        apply(splitBlock(content, i, text, cursor))
        if (touched && editing!.index !== i) void checkSpelling(segmentText(content, i))
        return true
      case 'indent':
      case 'outdent': {
        const edit = (key === 'indent' ? indentBlock : outdentBlock)(content, i, text, cursor)
        if (edit) apply(edit)
        return true
      }
      case 'mergeUp': {
        const edit = block ? mergeUp(content, i, text) : null
        if (edit) apply(edit)
        return edit !== null
      }
      case 'mergeDown': {
        const edit = mergeDown(content, i, text)
        if (edit) apply(edit)
        return edit !== null
      }
      case 'up':
      case 'down':
      case 'pageUp':
      case 'pageDown': {
        const next = key === 'up' || key === 'pageUp' ? i - 1 : i + 1
        if (next < 0 || next >= segs.length) return false
        startEdit(next, key === 'down' ? 0 : undefined)
        return true
      }
      case 'escape':
        stopEdit()
        return true
      case 'undo':
        if (steps.length) undo(true)
        return true
    }
  }

  function stopEdit() {
    commit()
    reveal() // `commit` can move the block
    editing = null
    if (beforeAppend !== null) content = beforeAppend
    beforeAppend = null
    leave()
  }

  /** Nothing is edited any more: saves it, and shows what came from elsewhere. */
  function leave() {
    void (saver?.held ? saver.retry() : saver?.flush())
    settle()
  }

  function leaveRaw() {
    rawUsed = false
    leave()
  }

  /** Blur handler for the editor with `key`: only the current editor's blur ends editing. */
  const blurFor = (key: number) => () => {
    if (editing?.key === key) stopEdit()
  }

  function onRawChange(text: string) {
    rawUsed = true
    rawBefore ??= content
    content = text
    deadline.typed(text)
    privacy.open = rawPrivacyKey(page!.title) // never type into blurred text
    changed()
  }

  function toggleRaw() {
    stopEdit()
    const text = currentContent()
    if (rawBefore !== null) content = rawBefore
    change(text)
    rawBefore = null
    raw = !raw
    rawFocus = true
    rawUsed = false
    localStorage.setItem(rawStorageKey(page!.title), raw ? '1' : '0')
  }

  const statusText = $derived.by(() => {
    switch (saver?.status) {
      case 'dirty':
        return 'Unsaved'
      case 'saving':
        return 'Saving…'
      case 'saved':
        if (saver.conflict) return conflict ? 'Saved with a conflict' : 'Saved. Also changed elsewhere: both versions kept'
        return saver.merged ? 'Saved (merged with changes made elsewhere)' : 'Saved'
      case 'queued':
        return 'Saved on this device'
      case 'error':
        return `Not saved: ${saver.error}`
      default:
        return null
    }
  })
</script>

<svelte:window onkeydown={onUndoKey} />

{#snippet blockEditor()}
  {#key editing!.key}
    <Editor
      text={segmentText(content, editing!.index)}
      cursor={editing!.cursor}
      outline={segs[editing!.index].kind === 'block'}
      label="Edit block"
      {titles}
      {unwritten}
      {onchange}
      {onkey}
      onblur={blurFor(editing!.key)}
    />
  {/key}
{/snippet}

{#if error}
  <p class={['error', { missing }]}>{error}</p>
{:else if page}
  <article class="page">
    <header class={['page-header', { 'day-colored': page.color }]} style:--day={page.color}>
      <PageTitle
        title={page.title}
        links={page.backlinks.length}
        onrename={page.kind === 'page' && connection.online && !moving && !conflict && (page.path !== null || page.backlinks.length)
          ? rename
          : undefined}
      />
      {#if statusText}
        <span class={['save-status', saver!.status]} role="status">{statusText}</span>
      {/if}
      {#if !conflict}
        <button class="view-toggle" onclick={toggleRaw} aria-pressed={raw}>
          {raw ? 'Rendered' : 'Raw'}
        </button>
      {/if}
    </header>
    {#if page.renamed_to && page.path === null}
      <p class="aliases">This page was renamed to <a href={pageHref(page.renamed_to)}>{page.renamed_to}</a>.</p>
    {/if}
    {#if page.aliases.length}
      <p class="aliases">Also known as {page.aliases.join(', ')}</p>
    {/if}
    {#if page.task && editing?.index !== 0}
      <TaskBanner
        task={page.task}
        blocks={page.blocks}
        onedit={hasProps && !rawView ? bannerEdit : undefined}
        onmove={page.kind === 'page' && !conflict ? moveTask : undefined}
        disabled={moving || !connection.online}
        veil={veiled(propsKey(page.title))}
      />
    {/if}
    {#if moveError}<p class="error" role="alert">{moveError}</p>{/if}
    {#if conflict}
      <section class="conflict-banner" aria-label="Conflict">
        <strong>Conflict.</strong> This page was changed in two places at once. Both versions are kept between
        <code>&lt;&lt;&lt;&lt;&lt;&lt;&lt;</code> and <code>&gt;&gt;&gt;&gt;&gt;&gt;&gt;</code> markers: edit the text
        to keep what you want and remove the markers.
      </section>
    {/if}
    {#if rawView}
      {#key rawKey}
        <div class="raw" data-veiled={veiled(rawPrivacyKey(page.title))}>
          <Editor
            text={content}
            cursor={0}
            label="Edit page"
            {titles}
            {unwritten}
            focus={rawFocus}
            onchange={onRawChange}
            onclick={() => (rawUsed = true)}
            onblur={leaveRaw}
          />
        </div>
      {/key}
    {:else if segs.length === 0 && !editing}
      <button class="empty" onclick={startAppend}>
        {page.path === null ? "This page doesn't exist yet. Click to start writing." : 'Empty page. Click to start writing.'}
      </button>
    {:else}
      <Outline
        title={page.title}
        content={shown}
        hideProps={page.task ? TASK_KEYS : []}
        editing={editing?.index ?? null}
        editor={blockEditor}
        onedit={clickEdit}
        onswitch={clickMarker}
        onword={openWord}
        ongrab={grab}
        onmove={move}
      />
      {#if word}
        {#key word}
          <WordMenu
            anchor={word.anchor}
            word={wordOf(word.in.text, word.mark)}
            was={word.mark.was}
            suggestions={word.mark.suggestions}
            onreplace={replaceIt}
            onadd={keepWord}
            onclose={() => (word = null)}
          />
        {/key}
      {/if}
    {/if}
    {#if editing && !rawView}
      <div class="edit-toolbar" role="toolbar" aria-label="Block">
        <button onmousedown={(e) => e.preventDefault()} onclick={() => onkey('outdent', draft ?? segmentText(content, editing!.index), editing!.cursor)}>Outdent</button>
        <button onmousedown={(e) => e.preventDefault()} onclick={() => onkey('indent', draft ?? segmentText(content, editing!.index), editing!.cursor)}>Indent</button>
        <button onmousedown={(e) => e.preventDefault()} onclick={() => undo(true)}>Undo</button>
        <button onmousedown={(e) => e.preventDefault()} onclick={stopEdit}>Done</button>
      </div>
    {/if}
    {#if !rawView && (segs.length > 0 || editing)}
      <!-- mousedown is cancelled so that an open editor doesn't close, and move this, before the click. -->
      <button class="add-below" aria-label="Add an entry at the end" onmousedown={(e) => e.preventDefault()} onclick={addBelow}></button>
    {/if}
    {#if page.backlinks.length}
      <Backlinks groups={page.backlinks} />
    {/if}
    <Fragments title={page.title} {writing} />
    {#if steps.length && !rawView}
      <button class="undo" title="Undo" aria-label="Undo the last change" onclick={() => undo()}><Icon name="undo" /></button>
    {/if}
  </article>
{:else}
  <p class="loading">Loading…</p>
{/if}
