<script lang="ts">
  // The open to-dos in the notes (TODO, LATER, ...), most recent first (D-051).
  // Their markers can be clicked (D-065). From then on the list keeps its order,
  // and what was clicked, until the page is left.
  import { untrack } from 'svelte'
  import { api } from '../lib/api'
  import { changes, refresh } from '../lib/changes.svelte'
  import { clickMarker, forgetCycles } from '../lib/cycle'
  import { track } from '../lib/inflight'
  import { splitMarker } from '../lib/outline'
  import { countBlocks, switchTodo, update, type Todo, type TodoGroup } from '../lib/todos'
  import ReferenceGroups from './ReferenceGroups.svelte'

  /** How many are shown at first, and added by each "Show more". */
  const STEP = 15
  /** More than there ever are. */
  const ALL = 1_000_000

  let limit = $state(STEP)
  /** Counts clicks on "Show more", so that clicking it again retries. */
  let asked = $state(0)
  /** The ones shown, and how many more there are. */
  let todos = $state<{ groups: TodoGroup[]; hidden: number } | null>(null)
  let error = $state<string | null>(null)
  let switchError = $state<string | null>(null)
  const blocks = $derived(todos?.groups.flatMap((g) => g.blocks) ?? [])
  const open = $derived((todos?.hidden ?? 0) + blocks.filter((b) => splitMarker(b.text).marker !== 'DONE').length)

  forgetCycles()

  function more() {
    limit = blocks.length + STEP
    asked++
  }

  /** One switch after the other: each starts from the text the last one left. */
  let switching: Promise<void> = Promise.resolve()

  function onswitch(page: string, block: Todo) {
    const { line, text } = block
    const marker = clickMarker(text)!
    const switched = marker + text.slice(splitMarker(text).marker!.length)
    block.text = switched
    block.clicked = true
    switchError = null
    const done = switching
      .then(() => switchTodo(page, { line, text }, marker))
      .catch((e: unknown) => {
        switchError = `Not switched to ${marker}: ${e instanceof Error ? e.message : String(e)}`
        // As it is on its page.
        block.text = text
        block.clicked = false
        asked++
      })
    switching = track(done)
  }

  $effect(() => {
    void changes.count // as on the tasks page: again after each save
    void refresh.count
    void asked
    let current = true
    const max = limit
    const clicked = () => blocks.some((b: Todo) => b.clicked)
    api.todos(untrack(clicked) ? ALL : max).then(
      (t) => {
        if (!current) return
        if (!clicked()) todos = { groups: t.groups, hidden: t.total - countBlocks(t.groups) }
        // Clicked since this was asked for: the next answer is on its way.
        else if (countBlocks(t.groups) === t.total) todos = update(todos!.groups, t.groups, max)
        error = null
      },
      (e: unknown) => {
        if (current) error = String(e)
      },
    )
    return () => (current = false)
  })
</script>

<section class="task-section todos">
  <h2>To-dos in notes {#if todos}<span class="count">{open}</span>{/if}</h2>
  {#if todos}
    {#if open === 0 && blocks.length === 0}
      <p class="hint">No open to-dos: blocks starting with TODO, DOING, LATER, NOW or WAITING show up here.</p>
    {/if}
    <ReferenceGroups groups={todos.groups} {onswitch} />
    {#if switchError}<p class="error" role="alert">{switchError}</p>{/if}
    {#if todos.hidden > 0}
      <button class="show-more" onclick={more}>Show {Math.min(todos.hidden, STEP)} more</button>
    {/if}
  {/if}
  {#if error}<p class="error">{error}</p>{/if}
</section>
