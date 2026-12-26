<script lang="ts">
  import type { TaskInfo } from '../lib/bindings/TaskInfo'
  import { md } from '../lib/markdown'
  import { blocksLabel, KIND_LABEL, REASON_LABEL, STATE_LABEL, relativeDeadline } from '../lib/tasks'

  // With `onedit`, clicking the banner edits the task's properties; `key`
  // is the property clicked (next, blocker, deadline), null for the rest.
  // `onmove` adds the Mark done / Reopen button; `disabled` greys it out (offline).
  // `veil` is set when the fields are blurred (lib/privacy.svelte.ts).
  // `blocks`: how many others name it as their blocker.
  let {
    task,
    blocks = 0,
    onedit,
    onmove,
    disabled = false,
    veil,
  }: { task: TaskInfo; blocks?: number; onedit?: (key: string | null) => void; onmove?: () => void; disabled?: boolean; veil?: string } = $props()
  const done = $derived(task.state === 'done')
  const kind = $derived(KIND_LABEL[task.kind] ?? KIND_LABEL.task) // offline copies from before D-045 have none
  // Only a task that nothing blocks must have a next step and a deadline: that they're missing is shown.
  const required = $derived(task.kind !== 'spark' && !task.blocker)
  // Not required, but an open task shows that it can have one.
  const blockable = $derived(task.kind !== 'spark' && !done)
  const relative = $derived(relativeDeadline(task))

  function click(e: MouseEvent) {
    if (!onedit || (e.target as Element).closest('a, button') || window.getSelection()?.toString()) return
    onedit((e.target as Element).closest<HTMLElement>('[data-key]')?.dataset.key ?? null)
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
<section class={['task-banner', `state-${task.state}`, { editable: onedit }]} aria-label={kind} onclick={click}>
  <div class="task-head">
    <span class="task-label">{kind.toUpperCase()}</span>
    <span class="task-state">{STATE_LABEL[task.state]}</span>
    {#each task.reasons as reason (reason)}<span class="task-reason">{REASON_LABEL[reason]}</span>{/each}
    {#if blocks}<span class="task-blocks">{blocksLabel(blocks)}</span>{/if}
    {#if onmove}
      <button class="move-task" onclick={onmove} {disabled} title={disabled ? 'Not possible right now' : null}>
        {done ? 'Reopen' : 'Mark done'}
      </button>
    {/if}
  </div>
  {#if required || task.next || task.blocker || task.deadline}
    <dl class="task-fields" data-veiled={veil}>
      {#if blockable || task.blocker}
        <dt data-key="blocker">Blocker</dt>
        <dd data-key="blocker">
          {#if task.blocker}{@html md.renderInline(task.blocker)}{:else}<span class="missing">—</span>{/if}
        </dd>
      {/if}
      {#if required || task.next}
        <dt data-key="next">Next</dt>
        <dd data-key="next">
          {#if task.next}{@html md.renderInline(task.next)}{:else}<span class="missing">—</span>{/if}
        </dd>
      {/if}
      {#if required || task.deadline}
        <dt data-key="deadline">Deadline</dt>
        <dd data-key="deadline">
          {#if task.deadline}
            {task.deadline}{#if relative}<span class="relative">{relative}</span>{/if}
          {:else}<span class="missing">—</span>{/if}
        </dd>
      {/if}
    </dl>
  {/if}
</section>
