<script lang="ts">
  // The sidebar's journals: one month at a time, today filled in, days with
  // a journal tinted, in their `color::` when they have one.
  import type { PageSummary } from '../lib/api'
  import { WEEKDAYS, monthDays, monthLabel, monthOf, shiftMonth } from '../lib/calendar'
  import { pageHref } from '../lib/router.svelte'

  let { journals, today }: { journals: PageSummary[]; today: string } = $props()

  /** The month shown, once the user moved away from today's. */
  let shown = $state<string | null>(null)
  const month = $derived(shown ?? monthOf(today))
  const byDate = $derived(new Map(journals.map((j) => [j.journal_date, j])))
  const cells = $derived(
    monthDays(month).map((date) =>
      date === null ? null : { date, day: Number(date.slice(8)), journal: byDate.get(date), isToday: date === today },
    ),
  )
</script>

<section class="calendar" aria-label="Journals">
  <div class="cal-head">
    <button aria-label="Previous month" onclick={() => (shown = shiftMonth(month, -1))}>‹</button>
    <span class="cal-month" aria-live="polite">{monthLabel(month)}</span>
    <button aria-label="Next month" onclick={() => (shown = shiftMonth(month, 1))}>›</button>
  </div>
  <div class="cal-grid">
    {#each WEEKDAYS as w (w)}<span class="cal-weekday" aria-hidden="true">{w}</span>{/each}
    {#each cells as c, i (c?.date ?? `blank-${i}`)}
      {#if c === null}
        <span></span>
      {:else if c.journal}
        <a
          class={['cal-day', 'journal', { colored: c.journal.color, 'is-today': c.isToday }]}
          style:--day={c.journal.color}
          href={pageHref(c.journal.title)}
          aria-label={c.journal.title}>{c.day}</a
        >
      {:else if c.isToday}
        <a class="cal-day is-today" href="/today" aria-label="Today's journal">{c.day}</a>
      {:else}
        <span class="cal-day">{c.day}</span>
      {/if}
    {/each}
  </div>
</section>
