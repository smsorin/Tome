<script lang="ts">
  import type { TaskSummary } from '../lib/bindings/TaskSummary'
  import { md } from '../lib/markdown'
  import { pageHref } from '../lib/router.svelte'
  import { blocksLabel, REASON_LABEL, relativeDeadline } from '../lib/tasks'

  let { title, tasks, empty }: { title: string; tasks: TaskSummary[]; empty: string } = $props()
</script>

<section class="task-section">
  <h2>{title} <span class="count">{tasks.length}</span></h2>
  {#if tasks.length === 0}
    <p class="hint">{empty}</p>
  {:else}
    <ul class="task-list">
      {#each tasks as t (t.title)}
        <li class="task-item state-{t.task.state}">
          <div class="task-line">
            <a class="task-title" href={pageHref(t.title)}>{t.title}</a>
            {#if t.task.kind === 'spark' && t.task.state !== 'idea'}<span class="task-label">SPARK</span>{/if}
            {#if t.task.deadline}
              <span class="task-deadline">{[t.task.deadline, relativeDeadline(t.task)].filter(Boolean).join(' · ')}</span>
            {/if}
            {#if t.blocks}<span class="task-blocks">{blocksLabel(t.blocks)}</span>{/if}
          </div>
          {#if t.task.blocker}
            <div class="task-next"><span class="task-key">Blocked by</span> {@html md.renderInline(t.task.blocker)}</div>
          {/if}
          {#if t.task.next}<div class="task-next">{@html md.renderInline(t.task.next)}</div>{/if}
          {#if t.task.reasons.length}
            <div class="task-reasons">
              {#each t.task.reasons as reason (reason)}<span class="task-reason">{REASON_LABEL[reason]}</span>{/each}
            </div>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
</section>
