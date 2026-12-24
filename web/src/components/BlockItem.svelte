<script lang="ts">
  import type { Snippet } from 'svelte'
  import type { BlockNode } from '../lib/outline'
  import BlockContent from './BlockContent.svelte'
  import BlockItem from './BlockItem.svelte'
  import { clickToEdit } from '../lib/click'

  let {
    node,
    offset = 0,
    editing = null,
    editor,
    onedit,
    onswitch,
    veil,
  }: {
    node: BlockNode
    offset?: number
    editing?: number | null
    editor?: Snippet
    onedit?: (segment: number, before: string | null) => void
    onswitch?: (segment: number) => void
    /** Top-level blocks: set when blurred (lib/privacy.svelte.ts). */
    veil?: string
  } = $props()

  const segment = $derived(node.index + offset)
</script>

<li class={["block", { preamble: node.block.preamble, editing: editing === segment }]} data-veiled={veil}>
  {#if editing === segment && editor}
    {@render editor()}
  {:else}
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <div class="block-body" onclick={(e) => onedit && clickToEdit(e, (before) => onedit(segment, before))}>
      <BlockContent text={node.block.text} properties={node.block.properties} onswitch={onswitch && (() => onswitch(segment))} />
    </div>
  {/if}
  {#if node.children.length}
    <ul class="blocks">
      {#each node.children as child (child.block.line)}
        <BlockItem node={child} {offset} {editing} {editor} {onedit} {onswitch} />
      {/each}
    </ul>
  {/if}
</li>
