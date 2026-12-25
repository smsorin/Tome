<script lang="ts">
  import { api } from '../lib/api'
  import type { TaskList as Tasks } from '../lib/bindings/TaskList'
  import TaskList from './TaskList.svelte'

  let tasks = $state<Tasks | null>(null)
  let error = $state<string | null>(null)

  $effect(() => {
    document.title = 'Tasks · Tracker'
    api.tasks().then(
      (t) => (tasks = t),
      (e: unknown) => (error = String(e)),
    )
  })
</script>

<div class="page">
  <header class="page-header"><h1>Tasks</h1></header>
  {#if error}
    <p class="error">{error}</p>
  {:else if tasks}
    <TaskList
      title="Needs attention"
      tasks={tasks.attention}
      empty="Nothing needs attention: every open task has a next step and a deadline, or a blocker."
    />
    <TaskList title="Waiting" tasks={tasks.waiting} empty="No tasks are waiting." />
    <TaskList title="Blocked" tasks={tasks.blocked} empty="No tasks are blocked." />
    <TaskList title="Sparks" tasks={tasks.sparks} empty="No sparks yet: give a page “type:: spark” to keep an idea here." />
  {:else}
    <p class="loading">Loading…</p>
  {/if}
</div>
