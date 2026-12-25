<script lang="ts">
  // The open to-dos in the notes (TODO, LATER, ...), most recent first (D-051).
  import { api, type TodoList } from '../lib/api'
  import { changes, refresh } from '../lib/changes.svelte'
  import ReferenceGroups from './ReferenceGroups.svelte'

  /** How many are shown at first, and added by each "Show more". */
  const STEP = 15

  let limit = $state(STEP)
  /** Counts clicks on "Show more", so that clicking it again retries. */
  let asked = $state(0)
  let todos = $state<TodoList | null>(null)
  let error = $state<string | null>(null)
  const shown = $derived(todos?.groups.reduce((n, g) => n + g.blocks.length, 0) ?? 0)
  const left = $derived((todos?.total ?? 0) - shown)

  function more() {
    limit = shown + STEP
    asked++
  }

  $effect(() => {
    void changes.count // as on the tasks page: again after each save
    void refresh.count
    void asked
    let current = true
    api.todos(limit).then(
      (t) => {
        if (!current) return
        todos = t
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
  <h2>To-dos in notes {#if todos}<span class="count">{todos.total}</span>{/if}</h2>
  {#if todos}
    {#if todos.total === 0}
      <p class="hint">No open to-dos: blocks starting with TODO, DOING, LATER, NOW or WAITING show up here.</p>
    {/if}
    <ReferenceGroups groups={todos.groups} />
    {#if left > 0}
      <button class="show-more" onclick={more}>Show {Math.min(left, STEP)} more</button>
    {/if}
  {/if}
  {#if error}<p class="error">{error}</p>{/if}
</section>
