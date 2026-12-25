<script lang="ts">
  // Text search (B5, D-044). The query lives in the URL, so it survives a
  // reload and is still there when coming back from a result.
  import { api, OfflineError, type SearchResults } from '../lib/api'
  import { connection } from '../lib/connection.svelte'
  import { isTask } from '../lib/pages.svelte'
  import { searchKey, veiled } from '../lib/privacy.svelte'
  import { pageHref, setQuery } from '../lib/router.svelte'
  import { snippet } from '../lib/snippet'

  /** How long typing must pause before searching. */
  const DELAY = 200

  let { query }: { query: string } = $props()

  let input: HTMLInputElement
  /** `query`: what these are the results of; the box may hold newer text. */
  let found = $state.raw<{ query: string; results: SearchResults } | null>(null)
  let error = $state<string | null>(null)

  document.title = 'Search · Tracker'

  // Ready to type, unless there are results to look at (a phone's keyboard would cover them).
  $effect(() => {
    if (!query) input.focus()
  })

  $effect(() => {
    const text = query.trim()
    error = null
    if (!text) {
      found = null
      return
    }
    if (!connection.online) {
      error = "Search needs the server. It works again once you're back online."
      return
    }
    let current = true
    const timer = setTimeout(async () => {
      try {
        const results = await api.search(text)
        if (current) found = { query: text, results }
      } catch (e) {
        // Going offline runs this effect again, which says so.
        if (current && !(e instanceof OfflineError)) error = String(e)
      }
    }, DELAY)
    return () => {
      current = false
      clearTimeout(timer)
    }
  })
</script>

<div class="page">
  <header class="page-header"><h1>Search</h1></header>
  <input
    bind:this={input}
    class="search-box"
    type="search"
    aria-label="Search the notes"
    placeholder="Text in your notes"
    autocomplete="off"
    value={query}
    oninput={(e) => setQuery(e.currentTarget.value)}
  />
  {#if error}
    <p class={['error', { missing: !connection.online }]}>{error}</p>
  {:else if found}
    {#if found.results.pages.length === 0}
      <p class="hint">Nothing found for “{found.query}”.</p>
    {/if}
    <ul class="search-results">
      {#each found.results.pages as hit (hit.title)}
        <li>
          <a class="search-hit" href={pageHref(hit.title)}>
            <span class={['search-title', { 'to-task': isTask(hit.title) }]}>{hit.title}</span>
            <span data-veiled={veiled(searchKey(hit.title))}>
              {#each hit.lines as { line, text } (line)}
                <span class="search-line"
                  >{#each snippet(text, found.query) as part, i (i)}{#if part.hit}<mark>{part.text}</mark
                      >{:else}{part.text}{/if}{/each}</span
                >
              {/each}
            </span>
          </a>
        </li>
      {/each}
    </ul>
    {#if found.results.more}
      <p class="hint">Only the first {found.results.pages.length} pages are shown.</p>
    {/if}
  {/if}
</div>
