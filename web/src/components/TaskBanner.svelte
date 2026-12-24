<script lang="ts">
  import type { TaskInfo } from '../lib/bindings/TaskInfo'
  import { md } from '../lib/markdown'
  import { REASON_LABEL, STATE_LABEL, relativeDeadline } from '../lib/tasks'

  // With `onedit`, clicking the banner edits the task's properties; `key`
  // is the property clicked (next, deadline), null for the rest.
  // `onmove` adds the Mark done / Reopen button; `disabled` greys it out (offline).
  // `veil` is set when the fields are blurred (lib/privacy.svelte.ts).
  let {
    task,
    onedit,
    onmove,
    disabled = false,
    veil,
  }: { task: TaskInfo; onedit?: (key: string | null) => void; onmove?: () => void; disabled?: boolean; veil?: string } = $props()
  const done = $derived(task.state === 'done')
  const relative = $derived(relativeDeadline(task))

  function click(e: MouseEvent) {
    if (!onedit || (e.target as Element).closest('a, button') || window.getSelection()?.toString()) return
    onedit((e.target as Element).closest<HTMLElement>('[data-key]')?.dataset.key ?? null)
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
<section class={['task-banner', `state-${task.state}`, { editable: onedit }]} aria-label="Task" onclick={click}>
  <div class="task-head">
    <span class="task-label">TASK</span>
    <span class="task-state">{STATE_LABEL[task.state]}</span>
    {#each task.reasons as reason (reason)}<span class="task-reason">{REASON_LABEL[reason]}</span>{/each}
    {#if onmove}
      <button class="move-task" onclick={onmove} {disabled} title={disabled ? 'Not possible right now' : null}>
        {done ? 'Reopen' : 'Mark done'}
      </button>
    {/if}
  </div>
  <dl class="task-fields" data-veiled={veil}>
    <dt data-key="next">Next</dt>
    <dd data-key="next">
      {#if task.next}{@html md.renderInline(task.next)}{:else}<span class="missing">—</span>{/if}
    </dd>
    <dt data-key="deadline">Deadline</dt>
    <dd data-key="deadline">
      {#if task.deadline}
        {task.deadline}{#if relative}<span class="relative">{relative}</span>{/if}
      {:else}<span class="missing">—</span>{/if}
    </dd>
  </dl>
</section>
