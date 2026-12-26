<script lang="ts" module>
  /** The block being written. */
  export type Writing = { key: number; text: string; parents: string[] }
</script>

<script lang="ts">
  // Fragments of other notes, related to the block being written (D-063). In
  // the free space right of the page, so it never moves the text, and only if
  // there's enough of it.
  import { onDestroy, untrack } from 'svelte'
  import { api, type BacklinkGroup } from '../lib/api'
  import { connection } from '../lib/connection.svelte'
  import { latest, wordsChanged } from '../lib/latest'
  import ReferenceGroups from './ReferenceGroups.svelte'

  /** How long typing must pause before looking for fragments (ms). */
  const DELAY = 1000
  /** How many words must have changed to look again. */
  const MIN_CHANGED = 3
  /** After an error, most likely a rate limit. */
  const PAUSE = 2 * 60_000

  let { title, writing }: { title: string; writing: Writing | null } = $props()

  const screen = window.matchMedia?.('(min-width: 1300px)')
  let wide = $state(screen?.matches ?? false)
  const onresize = () => (wide = screen.matches)
  screen?.addEventListener('change', onresize)
  let destroyed = false
  onDestroy(() => {
    destroyed = true
    screen?.removeEventListener('change', onresize)
  })

  let on = $state.raw({ fragments: false, ranking: false })
  $effect(() => {
    if (wide && connection.online) void api.ai().then((features) => (on = features))
  })

  type Shown = { found: BacklinkGroup[]; ranked: BacklinkGroup[] }
  let shown = $state.raw<Shown>({ found: [], ranked: [] })
  /** What to show once the mouse has left, so that nothing jumps away under it. */
  let waiting: Shown | null = null
  let hovered = false
  const others = $derived(shown.found.filter((f) => !shown.ranked.some((r) => r.title === f.title)))

  function show(change: Partial<Shown>) {
    waiting = { ...(waiting ?? shown), ...change }
    if (!hovered) reveal()
  }

  function reveal() {
    if (waiting) shown = waiting
    waiting = null
  }

  /** The text that was last asked about. */
  let asked = ''
  let pausedUntil = 0

  $effect(() => {
    if (!wide || !on.fragments || !connection.online || !writing) return
    const now = writing
    const timer = setTimeout(() => {
      if (Date.now() < pausedUntil || wordsChanged(asked, now.text) < MIN_CHANGED) return
      asked = now.text
      void find(now)
    }, DELAY)
    return () => clearTimeout(timer)
  })

  /** Another block is being written by now. */
  const left = (block: Writing) => destroyed || (writing !== null && writing.key !== block.key)

  const find = latest(async (block: Writing) => {
    try {
      const found = await api.fragments(title, block.text, block.parents)
      // Until there's something better, the ones from before stay.
      if (left(block) || found.length === 0) return
      show({ found })
      if (untrack(() => on.ranking) && found.length > 1) void rank({ block, found })
    } catch {
      pausedUntil = Date.now() + PAUSE
    }
  })

  const rank = latest(async ({ block, found }: { block: Writing; found: BacklinkGroup[] }) => {
    try {
      const order = await api.rank(block.text, block.parents, found)
      if (!left(block)) show({ ranked: order.map((i) => found[i]) })
    } catch {
      // The ones found are still there.
    }
  })

  /** A click anywhere on a fragment opens its page. */
  function onclick(e: MouseEvent) {
    const target = e.target as Element
    if (target.closest('a') || window.getSelection()?.toString()) return
    target.closest('.backlink-group')?.querySelector('a')?.click()
  }
</script>

{#if wide && shown.found.length}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
  <aside
    class="fragments"
    aria-label="Related notes"
    {onclick}
    onmouseenter={() => (hovered = true)}
    onmouseleave={() => ((hovered = false), reveal())}
  >
    {#if shown.ranked.length}
      <h2>Most relevant</h2>
      <ReferenceGroups groups={shown.ranked} />
    {/if}
    {#if others.length}
      <h2>Related</h2>
      <ReferenceGroups groups={others} />
    {/if}
  </aside>
{/if}
