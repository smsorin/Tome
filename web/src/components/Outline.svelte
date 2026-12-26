<script lang="ts">
  // A page's content rendered as page properties + an outline of blocks.
  // With `onedit`, clicking a block edits it (`before` is the rendered text
  // before the click, see lib/click.ts); the block being edited
  // (segment index `editing`, see lib/edit.ts) shows the `editor` snippet.
  // With `onswitch`, clicking a block's task marker switches it (M7).
  // With `onmove`, a block can be dragged by its dot (D-062).
  import { onDestroy, type Snippet } from 'svelte'
  import { blockTree, parsePage } from '../lib/outline'
  import BlockContent from './BlockContent.svelte'
  import BlockItem from './BlockItem.svelte'
  import { clickToEdit } from '../lib/click'
  import { dropAt, scrollStep, type Drop, type Row } from '../lib/drag'
  import { blockKey, propsKey, veiled } from '../lib/privacy.svelte'

  let {
    title,
    content,
    hideProps = [],
    editing = null,
    editor,
    onedit,
    onswitch,
    onword,
    ongrab,
    onmove,
  }: {
    /** The page's title: names its blocks in privacy mode. */
    title: string
    content: string
    hideProps?: string[]
    editing?: number | null
    editor?: Snippet
    onedit?: (segment: number, before: string | null) => void
    onswitch?: (segment: number) => void
    onword?: (segment: number, n: number, word: HTMLElement) => void
    /** A dot was pressed (true) or let go: the blocks have to stay as they are meanwhile. */
    ongrab?: (held: boolean) => void
    /** Puts a block before segment `before`, at `depth`. */
    onmove?: (segment: number, before: number, depth: number) => void
  } = $props()

  const parsed = $derived(parsePage(content))
  const pageProps = $derived(
    parsed.page_properties.filter(([key]) => !hideProps.includes(key.toLowerCase())),
  )
  const offset = $derived(parsed.page_properties.length ? 1 : 0)
  const tree = $derived(blockTree(parsed.blocks))

  /** A dot moved less than this (px) isn't dragged. */
  const MIN_MOVE = 4

  let list: HTMLElement
  /** `from`: the dragged segment, once it moved. */
  let grab: { item: HTMLElement; x: number; y: number; from: number | null } | null = null
  let drop = $state.raw<(Drop & { left: number; top: number }) | null>(null)
  let pointer = { x: 0, y: 0 }
  let frame = 0

  function onpointerdown(e: PointerEvent) {
    const handle = e.target as HTMLElement
    if (!onmove || grab || e.button !== 0 || !handle.classList.contains('handle')) return
    ongrab?.(true)
    grab = { item: handle.parentElement!, x: e.clientX, y: e.clientY, from: null }
  }

  function onpointermove(e: PointerEvent) {
    if (!grab) return
    pointer = { x: e.clientX, y: e.clientY }
    if (grab.from === null) {
      if (Math.hypot(pointer.x - grab.x, pointer.y - grab.y) < MIN_MOVE) return
      grab.from = Number(grab.item.dataset.segment)
      grab.item.classList.add('dragged')
      frame = requestAnimationFrame(scroll)
    }
    aim()
  }

  /** Finds the place for where the pointer is. */
  function aim() {
    const items = [...list.querySelectorAll<HTMLElement>('.block:not(.preamble)')]
    const depthOf = (item: HTMLElement) => parsed.blocks[Number(item.dataset.segment) - offset].depth
    const rows = items
      .filter((item) => !grab!.item.contains(item))
      .map((item): Row => {
        const { top, bottom } = item.querySelector(':scope > :not(.handle)')!.getBoundingClientRect()
        return { segment: Number(item.dataset.segment), depth: depthOf(item), top, bottom }
      })
    // One level is as wide as it's drawn; if there's none, as in the style sheet.
    const nested = list.querySelector('.block .block')
    const box = list.getBoundingClientRect()
    const step = nested
      ? nested.getBoundingClientRect().left - nested.parentElement!.parentElement!.getBoundingClientRect().left
      : 2.65 * parseFloat(getComputedStyle(document.documentElement).fontSize || '16')
    const depth = depthOf(grab!.item) + Math.round((pointer.x - grab!.x) / (step || 1))
    const found = dropAt(rows, pointer.y, depth, parsed.blocks.length + offset)
    drop = found && { ...found, left: found.depth * step, top: found.y - box.top }
  }

  /** Scrolls while the pointer is near the top or bottom, even if it doesn't move. */
  function scroll() {
    const step = scrollStep(pointer.y, window.innerHeight)
    if (step) {
      window.scrollBy(0, step)
      aim()
    }
    frame = requestAnimationFrame(scroll)
  }

  function release(move: boolean) {
    if (!grab) return
    const { item, from } = grab
    cancelAnimationFrame(frame)
    item.classList.remove('dragged')
    grab = null
    if (move && from !== null && drop) onmove!(from, drop.before, drop.depth)
    drop = null
    ongrab?.(false)
  }
  onDestroy(() => cancelAnimationFrame(frame))
</script>

{#if editing === 0 && offset && editor}
  <div class="page-props editing">{@render editor()}</div>
{:else if pageProps.length}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="page-props" data-veiled={veiled(propsKey(title))} onclick={(e) => onedit && clickToEdit(e, (before) => onedit(0, before))}>
    <BlockContent text="" properties={pageProps} />
  </div>
{/if}
<svelte:window
  onkeydown={(e) => e.key === 'Escape' && release(false)}
  {onpointermove}
  onpointerup={() => release(true)}
  onpointercancel={() => release(false)}
/>
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<ul class="blocks root" bind:this={list} {onpointerdown}>
  {#each tree as node (node.block.line)}
    <BlockItem
      {node}
      {offset}
      {editing}
      {editor}
      {onedit}
      {onswitch}
      {onword}
      movable={!!onmove}
      veil={veiled(blockKey(title, node.index))}
    />
  {/each}
  {#if drop}<li class="drop" style:left="{drop.left}px" style:top="{drop.top}px" aria-hidden="true"></li>{/if}
</ul>
