<script lang="ts">
  import type { BlockNode } from '../lib/outline'
  import BlockContent from './BlockContent.svelte'
  import BlockItem from './BlockItem.svelte'

  let { node }: { node: BlockNode } = $props()
</script>

<li class={["block", { preamble: node.block.preamble }]}>
  <BlockContent text={node.block.text} properties={node.block.properties} />
  {#if node.children.length}
    <ul class="blocks">
      {#each node.children as child (child.block.line)}
        <BlockItem node={child} />
      {/each}
    </ul>
  {/if}
</li>
