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
    onword,
    movable = false,
    veil,
  }: {
    node: BlockNode
    offset?: number
    editing?: number | null
    editor?: Snippet
    onedit?: (segment: number, before: string | null) => void
    onswitch?: (segment: number) => void
    /** A word marked by lib/spelling.ts was clicked: the `n`-th in the block. */
    onword?: (segment: number, n: number, word: HTMLElement) => void
    /** Its dot can be dragged (Outline.svelte). */
    movable?: boolean
    /** Top-level blocks: set when blurred (lib/privacy.svelte.ts). */
    veil?: string
  } = $props()

  const segment = $derived(node.index + offset)

  function openWord(e: Event) {
    const word = (e.target as Element).closest<HTMLElement>('.spelling')
    if (word) onword?.(segment, [...(e.currentTarget as Element).querySelectorAll('.spelling')].indexOf(word), word)
  }

  function onclick(e: MouseEvent) {
    openWord(e)
    if (onedit) clickToEdit(e, (before) => onedit(segment, before))
  }
</script>

<li class={["block", { preamble: node.block.preamble, editing: editing === segment }]} data-veiled={veil} data-segment={segment}>
  {#if movable && !node.block.preamble}<span class="handle" aria-hidden="true"></span>{/if}
  {#if editing === segment && editor}
    {@render editor()}
  {:else}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="block-body" {onclick} onkeydown={(e) => e.key === 'Enter' && openWord(e)}>
      <BlockContent text={node.block.text} properties={node.block.properties} onswitch={onswitch && (() => onswitch(segment))} />
    </div>
  {/if}
  {#if node.children.length}
    <ul class="blocks">
      {#each node.children as child (child.block.line)}
        <BlockItem node={child} {offset} {editing} {editor} {onedit} {onswitch} {onword} {movable} />
      {/each}
    </ul>
  {/if}
</li>
