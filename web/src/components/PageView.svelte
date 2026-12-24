<script lang="ts">
  import { api, type PageView } from '../lib/api'
  import Backlinks from './Backlinks.svelte'
  import Outline from './Outline.svelte'
  import TaskBanner from './TaskBanner.svelte'

  // Shown in the task banner instead of as page properties.
  const TASK_KEYS = ['type', 'next', 'deadline']

  let { title }: { title: string } = $props()

  let page = $state<PageView | null>(null)
  let error = $state<string | null>(null)
  let raw = $state(false)

  const rawKey = (t: string) => `tracker:raw:${t.toLowerCase()}`

  // App re-creates this component per title ({#key}), so one load suffices.
  $effect(() => {
    raw = localStorage.getItem(rawKey(title)) === '1'
    api.page(title).then(
      (p) => {
        page = p
        document.title = `${p.title} · Tracker`
      },
      (e: unknown) => (error = String(e)),
    )
  })

  function toggleRaw() {
    raw = !raw
    localStorage.setItem(rawKey(title), raw ? '1' : '0')
  }
</script>

{#if error}
  <p class="error">{error}</p>
{:else if page}
  <article class="page">
    <header class="page-header">
      <h1>{page.title}</h1>
      <button class="view-toggle" onclick={toggleRaw} aria-pressed={raw}>
        {raw ? 'Rendered' : 'Raw'}
      </button>
    </header>
    {#if page.aliases.length}
      <p class="aliases">Also known as {page.aliases.join(', ')}</p>
    {/if}
    {#if page.task}
      <TaskBanner task={page.task} />
    {/if}
    {#if page.path === null}
      <p class="empty">This page doesn't exist yet.</p>
    {:else if raw}
      <pre class="raw">{page.content}</pre>
    {:else}
      <Outline content={page.content} hideProps={page.task ? TASK_KEYS : []} />
    {/if}
    {#if page.backlinks.length}
      <Backlinks groups={page.backlinks} />
    {/if}
  </article>
{:else}
  <p class="loading">Loading…</p>
{/if}
