<script lang="ts">
  // Removes the empty bullets that piled up in all notes (D-060). First says
  // how many there are, as this changes files that weren't opened.
  import { api, type EmptyBullets } from '../lib/api'

  let found = $state<EmptyBullets | null>(null)
  let removed = $state(false)
  let busy = $state(false)
  let error = $state<string | null>(null)

  async function run(work: () => Promise<EmptyBullets>, removes: boolean) {
    busy = true
    error = null
    try {
      found = await work()
      removed = removes
    } catch (e) {
      error = String(e)
    }
    busy = false
  }

  const count = (n: number, thing: string) => `${n.toLocaleString('en-US')} ${thing}${n === 1 ? '' : 's'}`
</script>

<section>
  <h2>Empty bullets</h2>
  <p class="hint">
    Those on a page you edit are removed when you leave it. This removes the ones on all other pages, in a commit of its
    own. A bullet with text under it stays.
  </p>
  {#if found}
    <p role="status">
      {#if found.bullets === 0}
        There are none.
      {:else}
        {removed ? 'Removed' : 'Found'} {count(found.bullets, 'empty bullet')} on {count(found.pages, 'page')}.
      {/if}
    </p>
  {/if}
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  <div class="settings-actions">
    {#if found?.bullets && !removed}
      <button class="primary" disabled={busy} onclick={() => run(api.removeEmptyBullets, true)}>Remove them</button>
      <button disabled={busy} onclick={() => (found = null)}>Cancel</button>
    {:else}
      <button disabled={busy} onclick={() => run(api.emptyBullets, false)}>Look for them</button>
    {/if}
  </div>
</section>
