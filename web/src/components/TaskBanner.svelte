<script lang="ts">
  import type { TaskInfo } from '../lib/bindings/TaskInfo'
  import { md } from '../lib/markdown'
  import { REASON_LABEL, STATE_LABEL, relativeDeadline } from '../lib/tasks'

  let { task }: { task: TaskInfo } = $props()
  const relative = $derived(relativeDeadline(task))
</script>

<section class="task-banner state-{task.state}" aria-label="Task">
  <div class="task-head">
    <span class="task-label">TASK</span>
    <span class="task-state">{STATE_LABEL[task.state]}</span>
    {#each task.reasons as reason (reason)}<span class="task-reason">{REASON_LABEL[reason]}</span>{/each}
  </div>
  <dl class="task-fields">
    <dt>Next</dt>
    <dd>
      {#if task.next}{@html md.renderInline(task.next)}{:else}<span class="missing">—</span>{/if}
    </dd>
    <dt>Deadline</dt>
    <dd>
      {#if task.deadline}
        {task.deadline}{#if relative}<span class="relative">{relative}</span>{/if}
      {:else}<span class="missing">—</span>{/if}
    </dd>
  </dl>
</section>
