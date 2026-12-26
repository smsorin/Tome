<script lang="ts">
  // What can be done about a marked word (D-061), below it.
  import { untrack } from 'svelte'

  let {
    anchor,
    word,
    was,
    suggestions,
    onreplace,
    onadd,
    onclose,
  }: {
    /** The marked word on the page. */
    anchor: HTMLElement
    word: string
    /** What it was before it was corrected. */
    was: string | null
    suggestions: string[]
    onreplace: (to: string) => void
    /** The word is right: never report it again. */
    onadd: () => void
    onclose: () => void
  } = $props()

  let menu = $state<HTMLElement>()
  let place = $state({ left: 0, top: 0 })

  $effect(() => {
    const parent = menu!.offsetParent ?? document.body
    const [at, box] = [untrack(() => anchor).getBoundingClientRect(), parent.getBoundingClientRect()]
    const room = box.width - menu!.offsetWidth
    place = { left: Math.max(0, Math.min(at.left - box.left, room)), top: at.bottom - box.top + 4 }
    menu!.querySelector('button')!.focus({ preventScroll: true })
  })

  function onpointerdown(e: Event) {
    if (!menu?.contains(e.target as Node)) onclose()
  }
</script>

<svelte:window {onpointerdown} onkeydown={(e) => e.key === 'Escape' && onclose()} />

<div class="word-menu" role="group" aria-label="Spelling of {word}" bind:this={menu} style:left="{place.left}px" style:top="{place.top}px">
  {#if was !== null}
    <button onclick={onadd}>Back to “{was}”, and keep it</button>
  {:else}
    {#each suggestions as suggestion (suggestion)}
      <button class="suggestion" onclick={() => onreplace(suggestion)}>{suggestion}</button>
    {:else}
      <p>No suggestions</p>
    {/each}
    <button onclick={onadd}>“{word}” is right</button>
  {/if}
</div>
