<script lang="ts">
  // A page's content rendered as page properties + an outline of blocks.
  import { blockTree, parsePage } from '../lib/outline'
  import BlockContent from './BlockContent.svelte'
  import BlockItem from './BlockItem.svelte'

  let { content }: { content: string } = $props()

  const parsed = $derived(parsePage(content))
  const tree = $derived(blockTree(parsed.blocks))
</script>

{#if parsed.page_properties.length}
  <div class="page-props">
    <BlockContent text="" properties={parsed.page_properties} />
  </div>
{/if}
<ul class="blocks root">
  {#each tree as node (node.block.line)}
    <BlockItem {node} />
  {/each}
</ul>
