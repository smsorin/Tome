<script lang="ts">
  // A page's content rendered as page properties + an outline of blocks.
  // With `onedit`, clicking a block edits it (`before` is the rendered text
  // before the click, see lib/click.ts); the block being edited
  // (segment index `editing`, see lib/edit.ts) shows the `editor` snippet.
  // With `onswitch`, clicking a block's task marker switches it (M7).
  import type { Snippet } from 'svelte'
  import { blockTree, parsePage } from '../lib/outline'
  import BlockContent from './BlockContent.svelte'
  import BlockItem from './BlockItem.svelte'
  import { clickToEdit } from '../lib/click'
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
  } = $props()

  const parsed = $derived(parsePage(content))
  const pageProps = $derived(
    parsed.page_properties.filter(([key]) => !hideProps.includes(key.toLowerCase())),
  )
  const offset = $derived(parsed.page_properties.length ? 1 : 0)
  const tree = $derived(blockTree(parsed.blocks))
</script>

{#if editing === 0 && offset && editor}
  <div class="page-props editing">{@render editor()}</div>
{:else if pageProps.length}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="page-props" data-veiled={veiled(propsKey(title))} onclick={(e) => onedit && clickToEdit(e, (before) => onedit(0, before))}>
    <BlockContent text="" properties={pageProps} />
  </div>
{/if}
<ul class="blocks root">
  {#each tree as node (node.block.line)}
    <BlockItem {node} {offset} {editing} {editor} {onedit} {onswitch} {onword} veil={veiled(blockKey(title, node.index))} />
  {/each}
</ul>
