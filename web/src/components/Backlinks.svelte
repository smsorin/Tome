<script lang="ts">
  import type { BacklinkGroup } from '../lib/bindings/BacklinkGroup'
  import { md } from '../lib/markdown'
  import { splitMarker } from '../lib/outline'
  import { isTask } from '../lib/pages.svelte'
  import { referenceKey, veiled } from '../lib/privacy.svelte'
  import { pageHref } from '../lib/router.svelte'
  import BlockContent from './BlockContent.svelte'

  let { groups }: { groups: BacklinkGroup[] } = $props()

  const count = $derived(groups.reduce((n, g) => n + g.blocks.length, 0))
  const crumb = (text: string) => md.renderInline(splitMarker(text).text)
</script>

<section class="backlinks">
  <h2>{count} Linked reference{count === 1 ? '' : 's'}</h2>
  {#each groups as group (group.title)}
    <div class="backlink-group">
      <h3><a class={{ 'to-task': isTask(group.title) }} href={pageHref(group.title)}>{group.title}</a></h3>
      <ul>
        {#each group.blocks as block (block.line)}
          <li class="backlink" data-veiled={veiled(referenceKey(group.title, block.line))}>
            {#if block.breadcrumbs.length}
              <div class="breadcrumbs">
                {#each block.breadcrumbs as text, i (i)}
                  {#if i > 0}<span class="sep">›</span>{/if}<span>{@html crumb(text)}</span>
                {/each}
              </div>
            {/if}
            <BlockContent text={block.text} properties={block.properties} />
          </li>
        {/each}
      </ul>
    </div>
  {/each}
</section>
