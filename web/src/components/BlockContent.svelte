<script lang="ts">
  // One block's text (with task marker) and its properties, rendered.
  // With `onswitch`, clicking a LATER/NOW/TODO/DOING marker calls it (M7).
  import type { Property } from '../lib/bindings/Property'
  import { md } from '../lib/markdown'
  import { splitMarker, switchedMarker } from '../lib/outline'
  import { isTask } from '../lib/pages.svelte'
  import { pageHref } from '../lib/router.svelte'

  let {
    text,
    properties = [],
    onswitch,
  }: { text: string; properties?: Property[]; onswitch?: () => void } = $props()

  const parts = $derived(splitMarker(text))
  const markerClass = $derived(`marker marker-${parts.marker?.toLowerCase()}`)
  const next = $derived(switchedMarker(parts.marker))
  const html = $derived(md.render(parts.text))
  const isList = (key: string) => ['tags', 'alias'].includes(key.toLowerCase())
  const names = (value: string) =>
    value
      .split(',')
      .map((v) => v.trim().replace(/^#/, '').replace(/^\[\[(.*)\]\]$/, '$1').trim())
      .filter(Boolean)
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
            {#each names(value) as name, j (j)}<a class={['ref', { 'to-task': isTask(name) }]} href={pageHref(name)}>{name}</a>{/each}
          {:else}
            {@html md.renderInline(value)}
          {/if}
        </span>
      </div>
    {/each}
  </div>
{/if}
