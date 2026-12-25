<script lang="ts">
  // Search by text (B5, D-044) and, if set up, by meaning and with an AI's answer
  // (D-046). They don't wait for each other: each shows up when it's there. The query lives in the URL, so it survives a
  // reload and is still there when coming back from a result.
  import { api, OfflineError, type SearchResults, type SimilarPage } from '../lib/api'
  import { ask, asked, waiting } from '../lib/ask.svelte'
  import { connection } from '../lib/connection.svelte'
  import { answerMd } from '../lib/markdown'
  import { badgeClass } from '../lib/pages.svelte'
  import { answerKey, searchKey, veiled } from '../lib/privacy.svelte'
  import { pageHref, setQuery } from '../lib/router.svelte'
  import { snippet } from '../lib/snippet'

  /** How long typing must pause before searching. */
  const DELAY = 200

  let { query }: { query: string } = $props()

  let input: HTMLInputElement
  /** `query`: what these are the results of; the box may hold newer text. */
  let found = $state.raw<{ query: string; results: SearchResults } | null>(null)
  let error = $state<string | null>(null)
  let similar = $state.raw<{ query: string; pages: SimilarPage[] } | null>(null)
  let similarError = $state<string | null>(null)
  let ai = $state.raw({ assistant: false, embeddings: false })

  const question = $derived(query.trim())
  const answer = $derived(asked.last?.question === question ? asked.last : null)

  document.title = 'Search · Tracker'

  // Ready to type, unless there are results to look at (a phone's keyboard would cover them).
  $effect(() => {
    if (!query) input.focus()
  })

  $effect(() => {
    if (connection.online) api.ai().then((features) => (ai = features))
  })

  /** Runs `search` once typing pauses. Returns the cleanup for `$effect`. */
  function whenPaused<T>(search: () => Promise<T>, show: (found: T) => void, fail: (error: string) => void) {
    let current = true
    const timer = setTimeout(async () => {
      try {
        const found = await search()
        if (current) show(found)
      } catch (e) {
        // Going offline runs the effects again, which says so.
        if (current && !(e instanceof OfflineError)) fail(String(e))
      }
    }, DELAY)
    return () => {
      current = false
      clearTimeout(timer)
    }
  }

  $effect(() => {
    const text = question
    error = null
    if (!text) {
      found = null
      return
    }
    if (!connection.online) {
      error = "Search needs the server. It works again once you're back online."
      return
    }
    return whenPaused(
      () => api.search(text),
      (results) => (found = { query: text, results }),
      (e) => (error = e),
    )
  })

  $effect(() => {
    const text = question
    similarError = null
    if (!text || !ai.embeddings) {
      similar = null
      return
    }
    if (!connection.online) return
    return whenPaused(
      () => api.similar(text),
      (pages) => (similar = { query: text, pages }),
      (e) => (similarError = e),
    )
  })

  function submit(event: SubmitEvent) {
    event.preventDefault()
    if (ai.assistant && connection.online && question) ask(question)
  }
</script>

<div class="page">
  <header class="page-header"><h1>Search</h1></header>
  <form class="search-form" onsubmit={submit}>
    <input
      bind:this={input}
      class="search-box"
      type="search"
      aria-label="Search the notes"
      placeholder={ai.assistant ? 'Text in your notes, or a question' : 'Text in your notes'}
      autocomplete="off"
      value={query}
      oninput={(e) => setQuery(e.currentTarget.value)}
    />
    {#if ai.assistant}
      <button
        class="ask-button"
        title="Send all notes to the AI to answer this (Enter)"
        disabled={!question || !connection.online || (answer !== null && waiting(answer))}>Ask AI</button
      >
    {/if}
  </form>
  {#if question && answer}
    <section class="answer" aria-live="polite">
      <h2>Answer</h2>
      {#if answer.answer}
        <div class="answer-text" data-veiled={veiled(answerKey)}>{@html answerMd.render(answer.answer.text)}</div>
        <p class="hint">
          {#if answer.answer.truncated}Cut off: the answer got too long.{/if}
          By {answer.answer.model}, from all your notes. It can be wrong.
        </p>
      {:else if answer.error}
        <p class="error">{answer.error}</p>
      {:else}
        <p class="hint">Reading all your notes… This can take a minute.</p>
      {/if}
    </section>
  {/if}
  {#if error}
    <p class={['error', { missing: !connection.online }]}>{error}</p>
  {:else if found}
    {#if ai.embeddings || answer}<h2 class="search-heading">With this text</h2>{/if}
    {#if found.results.pages.length === 0}
      <p class="hint">Nothing found for “{found.query}”.</p>
    {/if}
    <ul class="search-results">
      {#each found.results.pages as hit (hit.title)}
        <li>
          <a class="search-hit" href={pageHref(hit.title)}>
            <span class={['search-title', badgeClass(hit.title)]}>{hit.title}</span>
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
  {#if similarError}
    <h2 class="search-heading">Close in meaning</h2>
    <p class="error">{similarError}</p>
  {:else if similar}
    <h2 class="search-heading">Close in meaning</h2>
    {#if similar.pages.length === 0}
      <p class="hint">Nothing close to “{similar.query}”.</p>
    {/if}
    <ul class="search-results similar">
      {#each similar.pages as { title, text } (title)}
        <li>
          <a class="search-hit" href={pageHref(title)}>
            <span class={['search-title', badgeClass(title)]}>{title}</span>
            {#if text !== title}
              <span class="search-line" data-veiled={veiled(searchKey(title))}>{text}</span>
            {/if}
          </a>
        </li>
      {/each}
    </ul>
  {/if}
</div>
