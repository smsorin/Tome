<script lang="ts">
  import { api } from './lib/api'
  import { localToday } from './lib/calendar'
  import { connection, retryWhileOffline } from './lib/connection.svelte'
  import { prune } from './lib/offline'
  import { prefetchJournals } from './lib/prefetch'
  import { loadPages, pageList } from './lib/pages.svelte'
  import { byRecency } from './lib/recency'
  import { update } from './lib/update.svelte'
  import { interceptLinkClick, location, pageHref, parseRoute } from './lib/router.svelte'
  import Calendar from './components/Calendar.svelte'
  import PageView from './components/PageView.svelte'
  import TasksPage from './components/TasksPage.svelte'

  let menuOpen = $state(false)
  const SORT_KEY = 'tracker:pages-sort'
  // Most recent first unless the user chose names.
  let recent = $state(localStorage.getItem(SORT_KEY) !== 'name')
  // The server's date (D-009); the browser's until it arrives.
  let today = $state(localToday())

  const dated = api.todayDate().then(
    (t) => void (today = t.date),
    () => {},
  )
  void Promise.all([loadPages(), dated]).then(() => {
    void prune()
    void prefetchJournals(pageList.pages, today)
  })

  // Back online: refresh what may have changed meanwhile.
  let wasOnline = true
  $effect(() => {
    const online = connection.online
    if (online && !wasOnline) void loadPages().then(() => prefetchJournals(pageList.pages, today))
    wasOnline = online
  })
  $effect(() => retryWhileOffline(api.ping))

  const pages = $derived(pageList.pages)
  const error = $derived(pageList.error)
  const route = $derived(parseRoute(location.path))
  // Journals are in the calendar; ones without a date (odd file names) are listed with the pages.
  const journals = $derived(pages.filter((p) => p.journal_date !== null))
  const others = $derived.by(() => {
    const list = pages.filter((p) => p.journal_date === null)
    return recent ? list.sort(byRecency) : list
  })

  function toggleSort() {
    recent = !recent
    localStorage.setItem(SORT_KEY, recent ? 'recent' : 'name')
  }

  function onclick(event: MouseEvent) {
    if (interceptLinkClick(event)) menuOpen = false
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="layout" {onclick}>
  <header class="topbar">
    <button class="menu" aria-expanded={menuOpen} onclick={() => (menuOpen = !menuOpen)}>Menu</button>
    <a class="brand" href="/">Tracker</a>
    <a class="today" href="/today">Today</a>
  </header>
  <nav class={["sidebar", { open: menuOpen }]}>
    <a class="today" href="/today" aria-current={route.name === 'today' ? 'page' : undefined}>Today</a>
    <a class="nav-tasks" href="/tasks" aria-current={route.name === 'tasks' ? 'page' : undefined}>Tasks</a>
    <h2>Journals</h2>
    <Calendar {journals} {today} />
    <div class="pages-head">
      <h2>Pages</h2>
      <button
        class="sort-toggle"
        aria-pressed={recent}
        title={recent ? 'Most recently edited or mentioned first. Click to sort by name.' : 'Sorted by name. Click to show the most recently edited or mentioned first.'}
        onclick={toggleSort}>Recent</button
      >
    </div>
    <ul>
      {#each others as p (p.id)}<li><a href={pageHref(p.title)}>{p.title}</a></li>{/each}
    </ul>
  </nav>
  <main>
    {#if !connection.online}
      <p class="offline-bar" role="status">
        Offline: showing the copies saved on this device. Edits can't be saved until you're back online.
      </p>
    {/if}
    {#if update.ready}
      <p class="update-bar" role="status">
        A new version of Tracker is ready. <button onclick={update.apply}>Reload</button>
      </p>
    {/if}
    {#if error}
      <p class="error">{error}</p>
    {:else if route.name === 'today'}
      <PageView today />
    {:else if route.name === 'tasks'}
      <TasksPage />
    {:else if route.name === 'page'}
      {#key route.title}
        <PageView title={route.title} />
      {/key}
    {:else}
      <p class="hint">Pick a page or journal from the sidebar.</p>
    {/if}
  </main>
</div>
