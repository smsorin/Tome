<script lang="ts">
  // A page's title. A click edits it (R8), if `onrename` is given.
  import { tick } from 'svelte'

  let {
    title,
    links,
    onrename,
  }: {
    title: string
    /** How many pages link to it. */
    links: number
    /** Renames the page. Resolves to why it didn't work, if it didn't. */
    onrename?: (title: string) => Promise<string | null>
  } = $props()

  let editing = $state(false)
  let text = $state('')
  let busy = $state(false)
  let error = $state<string | null>(null)
  let input = $state<HTMLInputElement>()

  async function edit() {
    text = title
    error = null
    editing = true
    await tick()
    input!.focus()
  }

  async function submit(event: SubmitEvent) {
    event.preventDefault()
    if (text.trim() === title) {
      editing = false
      return
    }
    busy = true
    error = await onrename!(text.trim())
    busy = false
    if (error === null) editing = false
  }
</script>

{#if editing}
  <form class="rename" onsubmit={submit}>
    <input
      bind:this={input}
      bind:value={text}
      aria-label="Title"
      autocomplete="off"
      disabled={busy}
      onkeydown={(e) => e.key === 'Escape' && (editing = false)}
    />
    <button class="primary" disabled={busy || !text.trim()}>Rename</button>
    <button type="button" disabled={busy} onclick={() => (editing = false)}>Cancel</button>
    <p class="hint">
      {links === 0 ? 'No page links to it.' : `The links to it on ${links === 1 ? '1 page' : `${links} pages`} are changed too.`}
    </p>
    {#if error}<p class="error" role="alert">Not renamed: {error}</p>{/if}
  </form>
{:else}
  <h1>
    <!-- Not a <button>: those wrap long titles differently. -->
    {#if onrename}<span
        class="title"
        role="button"
        tabindex="0"
        title="Click to rename"
        onclick={edit}
        onkeydown={(e) => e.key === 'Enter' && (e.preventDefault(), void edit())}>{title}</span
      >{:else}{title}{/if}
  </h1>
{/if}
