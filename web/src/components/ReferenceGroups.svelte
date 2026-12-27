<script lang="ts">
  // Blocks from several pages, under the title of the page they're on.
  // With `onswitch`, their task markers can be clicked.
  import type { BacklinkBlock } from '../lib/bindings/BacklinkBlock'
  import type { BacklinkGroup } from '../lib/bindings/BacklinkGroup'
  import { md } from '../lib/markdown'
  import { splitMarker } from '../lib/outline'
  import { badgeClass } from '../lib/pages.svelte'
  import { referenceKey, veiled } from '../lib/privacy.svelte'
  import { pageHref } from '../lib/router.svelte'
  import BlockContent from './BlockContent.svelte'

  let { groups, onswitch }: { groups: BacklinkGroup[]; onswitch?: (page: string, block: BacklinkBlock) => void } = $props()

  const crumb = (text: string) => md.renderInline(splitMarker(text).text)
</script>

{#each groups as group (`${group.kind}:${group.title}`)}
  <div class="backlink-group">
    <h3><a class={badgeClass(group.title)} href={pageHref(group.title)}>{group.title}</a></h3>
    <ul>
      {#each group.blocks as block, i (i)}
        <li class="backlink" data-veiled={veiled(referenceKey(group.title, block.line))}>
          {#if block.breadcrumbs.length}
            <div class="breadcrumbs">
              {#each block.breadcrumbs as text, i (i)}
                {#if i > 0}<span class="sep">›</span>{/if}<span>{@html crumb(text)}</span>
              {/each}
            </div>
          {/if}
          <BlockContent text={block.text} properties={block.properties} onswitch={onswitch && (() => onswitch(group.title, block))} />
        </li>
      {/each}
    </ul>
  </div>
{/each}
