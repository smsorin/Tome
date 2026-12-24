<script lang="ts">
  import { api } from './lib/api'
  import { localToday } from './lib/calendar'
  import { loadPages, pageList } from './lib/pages.svelte'
  import { interceptLinkClick, location, pageHref, parseRoute } from './lib/router.svelte'
  import Calendar from './components/Calendar.svelte'
  import PageView from './components/PageView.svelte'
  import TasksPage from './components/TasksPage.svelte'

  let menuOpen = $state(false)
  // The server's date (D-009); the browser's until it arrives.
  let today = $state(localToday())

  void loadPages()
  api.todayDate().then(
    (t) => (today = t.date),
    () => {},
  )

  const pages = $derived(pageList.pages)
  const error = $derived(pageList.error)
  const route = $derived(parseRoute(location.path))
  // Journals are in the calendar; ones without a date (odd file names) are listed with the pages.
  const journals = $derived(pages.filter((p) => p.journal_date !== null))
  const others = $derived(pages.filter((p) => p.journal_date === null))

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
    <h2>Pages</h2>
    <ul>
      {#each others as p (p.id)}<li><a href={pageHref(p.title)}>{p.title}</a></li>{/each}
    </ul>
  </nav>
  <main>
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
