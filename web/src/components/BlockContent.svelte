<script lang="ts">
  // One block's text (with task marker) and its properties, rendered.
  import type { Property } from '../lib/bindings/Property'
  import { md } from '../lib/markdown'
  import { splitMarker } from '../lib/outline'
  import { pageHref } from '../lib/router.svelte'

  let { text, properties = [] }: { text: string; properties?: Property[] } = $props()

  const parts = $derived(splitMarker(text))
  const html = $derived(md.render(parts.text))
  const isList = (key: string) => ['tags', 'alias'].includes(key.toLowerCase())
  const names = (value: string) =>
    value
      .split(',')
      .map((v) => v.trim().replace(/^#/, '').replace(/^\[\[(.*)\]\]$/, '$1').trim())
      .filter(Boolean)
</script>

<div class={['block-content', { done: parts.marker === 'DONE' || parts.marker?.startsWith('CANCEL') }]}>
  {#if parts.marker}<span class="marker marker-{parts.marker.toLowerCase()}">{parts.marker}</span>{/if}
  <div class="md">{@html html}</div>
</div>
{#if properties.length}
  <div class="props">
    {#each properties as [key, value], i (i)}
      <div class="prop">
        <span class="prop-key">{key}</span>
        <span class="prop-value">
          {#if isList(key)}
            {#each names(value) as name, j (j)}<a class="ref" href={pageHref(name)}>{name}</a>{/each}
          {:else}
            {@html md.renderInline(value)}
          {/if}
        </span>
      </div>
    {/each}
  </div>
{/if}
