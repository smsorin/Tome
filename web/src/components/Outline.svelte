<script lang="ts">
  // A page's content rendered as page properties + an outline of blocks.
  import { blockTree, parsePage } from '../lib/outline'
  import BlockContent from './BlockContent.svelte'
  import BlockItem from './BlockItem.svelte'

  let { content, hideProps = [] }: { content: string; hideProps?: string[] } = $props()

  const parsed = $derived(parsePage(content))
  const pageProps = $derived(
    parsed.page_properties.filter(([key]) => !hideProps.includes(key.toLowerCase())),
  )
  const tree = $derived(blockTree(parsed.blocks))
</script>

{#if pageProps.length}
  <div class="page-props">
    <BlockContent text="" properties={pageProps} />
  </div>
{/if}
<ul class="blocks root">
  {#each tree as node (node.block.line)}
    <BlockItem {node} />
  {/each}
</ul>
