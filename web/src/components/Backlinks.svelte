<script lang="ts">
  import type { BacklinkGroup } from '../lib/bindings/BacklinkGroup'
  import ReferenceGroups from './ReferenceGroups.svelte'

  let { groups }: { groups: BacklinkGroup[] } = $props()

  const count = $derived(groups.reduce((n, g) => n + g.blocks.length, 0))
</script>

<section class="backlinks">
  <h2>{count} Linked reference{count === 1 ? '' : 's'}</h2>
  <ReferenceGroups {groups} />
</section>
