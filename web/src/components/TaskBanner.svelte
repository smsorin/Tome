<script lang="ts">
  import type { TaskInfo } from '../lib/bindings/TaskInfo'
  import { md } from '../lib/markdown'
  import { REASON_LABEL, STATE_LABEL, relativeDeadline } from '../lib/tasks'

  // With `onedit`, clicking the banner edits the task's properties; `key`
  // is the property clicked (next, deadline), null for the rest.
  let { task, onedit }: { task: TaskInfo; onedit?: (key: string | null) => void } = $props()
  const relative = $derived(relativeDeadline(task))

  function click(e: MouseEvent) {
    if (!onedit || (e.target as Element).closest('a') || window.getSelection()?.toString()) return
    onedit((e.target as Element).closest<HTMLElement>('[data-key]')?.dataset.key ?? null)
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
<section class={['task-banner', `state-${task.state}`, { editable: onedit }]} aria-label="Task" onclick={click}>
  <div class="task-head">
    <span class="task-label">TASK</span>
    <span class="task-state">{STATE_LABEL[task.state]}</span>
    {#each task.reasons as reason (reason)}<span class="task-reason">{REASON_LABEL[reason]}</span>{/each}
  </div>
  <dl class="task-fields">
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
