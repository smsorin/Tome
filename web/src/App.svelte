<script lang="ts">
  import { api, type PageSummary } from './lib/api'

  let pages = $state<PageSummary[]>([])
  let error = $state<string | null>(null)

  api.pages().then(
    (p) => (pages = p),
    (e: unknown) => (error = String(e)),
  )

  const journals = $derived(
    pages.filter((p) => p.kind === 'journal').sort((a, b) => b.id.localeCompare(a.id)),
  )
  const others = $derived(pages.filter((p) => p.kind === 'page'))
</script>

<div class="layout">
  <nav class="sidebar">
    <button class="today" disabled title="Not implemented yet">Today</button>
    <h2>Journals</h2>
    <ul>
      {#each journals as j (j.id)}<li>{j.title}</li>{/each}
    </ul>
    <h2>Pages</h2>
    <ul>
      {#each others as p (p.id)}<li>{p.title}</li>{/each}
    </ul>
  </nav>
  <main>
    {#if error}
      <p class="error">{error}</p>
    {:else}
      <p>{pages.length} pages loaded.</p>
    {/if}
  </main>
</div>
