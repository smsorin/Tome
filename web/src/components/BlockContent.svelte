<script lang="ts">
  // One block's text (with task marker) and its properties, rendered.
  // With `onswitch`, clicking a marker that switches (lib/cycle.ts) calls it (M7).
  import type { Property } from '../lib/bindings/Property'
  import { nextMarker } from '../lib/cycle'
  import { md } from '../lib/markdown'
  import { splitMarker } from '../lib/outline'
  import { badgeClass } from '../lib/pages.svelte'
  import { propertyRefs } from '../lib/refs'
  import { pageHref } from '../lib/router.svelte'
  import { showMarks } from '../lib/spelling'

  let {
    text,
    properties = [],
    onswitch,
  }: { text: string; properties?: Property[]; onswitch?: () => void } = $props()

  const parts = $derived(splitMarker(text))
  const markerClass = $derived(`marker marker-${parts.marker?.toLowerCase()}`)
  const next = $derived(nextMarker(text))
  const html = $derived(showMarks(md.render(parts.text)))
  const isList = (key: string) => ['tags', 'alias'].includes(key.toLowerCase())
</script>

<div class={['block-content', { done: parts.marker === 'DONE' || parts.marker?.startsWith('CANCEL') }]}>
  {#if next && onswitch}
    <button class={markerClass} title="Switch to {next}" onclick={onswitch}>{parts.marker}</button>
  {:else if parts.marker}
    <span class={markerClass}>{parts.marker}</span>
  {/if}
  <div class="md">{@html html}</div>
</div>
{#if properties.length}
  <div class="props">
    {#each properties as [key, value], i (i)}
      <div class="prop">
        <span class="prop-key">{key}</span>
        <span class="prop-value">
          {#if isList(key)}
            {#each propertyRefs([key, value]) as name, j (j)}<a class={['ref', badgeClass(name)]} href={pageHref(name)}>{name}</a>{/each}
          {:else}
            {@html md.renderInline(value)}
          {/if}
        </span>
      </div>
    {/each}
  </div>
{/if}
