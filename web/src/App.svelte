<script lang="ts">
  import { api } from './lib/api'
  import { localToday } from './lib/calendar'
  import { requestPeriodicSync, requestSync } from './lib/background'
  import { refresh } from './lib/changes.svelte'
  import { connection, retryWhileOffline } from './lib/connection.svelte'
  import { track } from './lib/inflight'
  import { prune } from './lib/offline'
  import { count, reportBackground, sync, syncAll } from './lib/outbox.svelte'
  import { prefetchJournals } from './lib/prefetch'
  import { loadPages, pageList } from './lib/pages.svelte'
  import { byRecency } from './lib/recency'
  import { update } from './lib/update.svelte'
  import { holdFocus, privacy, revealOnClick, togglePrivacy } from './lib/privacy.svelte'
  import { interceptLinkClick, location, pageHref, parseRoute } from './lib/router.svelte'
  import Calendar from './components/Calendar.svelte'
  import Icon from './components/Icon.svelte'
  import PageView from './components/PageView.svelte'
  import SearchPage from './components/SearchPage.svelte'
  import SettingsPage from './components/SettingsPage.svelte'
  import TasksPage from './components/TasksPage.svelte'

  let menuOpen = $state(false)
  const SORT_KEY = 'tracker:pages-sort'
  // Most recent first unless the user chose names.
  let recent = $state(localStorage.getItem(SORT_KEY) !== 'name')
  const PAGES_KEY = 'tracker:pages-open'
  /** The page list in the sidebar. On phones it's in the menu, and always open. */
  let pagesOpen = $state(localStorage.getItem(PAGES_KEY) === '1')
  // The server's date (D-009); the browser's until it arrives.
  let today = $state(localToday())

  const loadToday = () =>
    api.todayDate().then(
      (t) => void (today = t.date),
      () => {},
    )
  const dated = loadToday()
  void requestPeriodicSync()
  void count()
  // Tracked, so tests can wait for it (lib/inflight.ts).
  void track(
    Promise.all([loadPages(), dated]).then(() =>
      Promise.all([prune(), prefetchJournals(pageList.pages, today), syncQueued()]),
    ),
  )

  /** Sends edits kept on this device (O5); pages may have been created. */
  async function syncQueued() {
    await reportBackground()
    if (await syncAll()) await loadPages()
  }

  // Back online: send what was kept here, and refresh what may have changed meanwhile.
  let wasOnline = true
  $effect(() => {
    const online = connection.online
    if (online && !wasOnline) {
      refresh.count++
      void track(Promise.all([syncQueued(), Promise.all([loadPages(), loadToday()]).then(() => prefetchJournals(pageList.pages, today))]))
    }
    wasOnline = online
  })

  // Going to the background, the browser may stop the app: have the service
  // worker send what's waiting. Shown again, what's on screen may be old
  // (D-049). If it was offline, `retryWhileOffline` checks the connection first.
  function onvisibilitychange() {
    if (document.visibilityState === 'hidden') {
      if (sync.pending) void requestSync()
    } else if (connection.online) {
      refresh.count++
      const day = today
      void track(
        Promise.all([syncQueued(), loadPages(), loadToday()]).then(() =>
          today === day ? undefined : prefetchJournals(pageList.pages, today),
        ),
      )
    }
  }

  const waiting = $derived(sync.pending === 1 ? '1 page is waiting to sync.' : `${sync.pending} pages are waiting to sync.`)
  $effect(() => retryWhileOffline(api.ping))

  const pages = $derived(pageList.pages)
  const error = $derived(pageList.error)
  const route = $derived(parseRoute(location.path, location.search))
  // Journals are in the calendar; ones without a date (odd file names) are listed with the pages.
  const journals = $derived(pages.filter((p) => p.journal_date !== null))
  const others = $derived.by(() => {
    const list = pages.filter((p) => p.journal_date === null)
    return recent ? list.sort(byRecency) : list
  })

  // Another page starts with everything blurred (in privacy mode).
  $effect.pre(() => {
    void location.path
    privacy.open = null
  })

  function toggleSort() {
    recent = !recent
    localStorage.setItem(SORT_KEY, recent ? 'recent' : 'name')
  }

  function togglePages() {
    pagesOpen = !pagesOpen
    localStorage.setItem(PAGES_KEY, pagesOpen ? '1' : '0')
  }

  function onclick(event: MouseEvent) {
    if (interceptLinkClick(event)) menuOpen = false
  }
</script>

<svelte:document {onvisibilitychange} />

{#snippet navButtons()}
  <a
    class="icon-button today"
    href="/today"
    aria-label="Today"
    title="Today's journal"
    aria-current={route.name === 'today' || route.name === 'home' ? 'page' : undefined}><Icon name="calendar" /></a
  >
  <a
    class="icon-button"
    href="/tasks"
    aria-label="Tasks"
    title="Tasks"
    aria-current={route.name === 'tasks' ? 'page' : undefined}><Icon name="tasks" /></a
  >
  <a
    class="icon-button"
    href="/search"
    aria-label="Search"
    title="Search the notes"
    aria-current={route.name === 'search' ? 'page' : undefined}><Icon name="search" /></a
  >
  <!-- mousedown is cancelled so that the cursor stays in the block being edited. -->
  <button
    class="icon-button"
    aria-label="Privacy"
    aria-pressed={privacy.on}
    title={privacy.on ? 'Notes are blurred. Click to show them.' : 'Blur the notes, except the point you are in.'}
    onmousedown={(e) => e.preventDefault()}
    onclick={togglePrivacy}><Icon name={privacy.on ? 'eye-off' : 'eye'} /></button
  >
  <a
    class="icon-button"
    href="/settings"
    aria-label="Settings"
    title="Settings and logs"
    aria-current={route.name === 'settings' ? 'page' : undefined}><Icon name="settings" /></a
  >
{/snippet}

{#if connection.denied}
  <main class="denied">
    <h1>Access denied</h1>
    <p>This device isn't approved to use Tracker yet. Its code is <strong class="device-code">{connection.denied}</strong>.</p>
    <p>To approve it, run this on the server, then reload this page:</p>
    <pre><code>tracker devices allow {connection.denied} --name NAME</code></pre>
  </main>
{:else}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="layout" {onclick} onclickcapture={revealOnClick} onmousedowncapture={holdFocus}>
    <header class="topbar">
      <button class="menu" aria-expanded={menuOpen} onclick={() => (menuOpen = !menuOpen)}>Menu</button>
      <a class="topbar-tasks" href="/tasks" aria-current={route.name === 'tasks' ? 'page' : undefined}>Tasks</a>
      <div class="nav-buttons">{@render navButtons()}</div>
    </header>
    <nav class={["sidebar", { open: menuOpen }]}>
      <div class="sidebar-top nav-buttons">{@render navButtons()}</div>
      <h2>Journals</h2>
      <Calendar {journals} {today} />
      <div class={['pages-head', { closed: !pagesOpen }]}>
        <h2 class="phone-only">Pages</h2>
        <h2 class="desktop-only"><button class="pages-toggle" aria-expanded={pagesOpen} onclick={togglePages}>Pages</button></h2>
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
          Offline: showing the copies saved on this device. Edits are kept here and sync when you're back online.
          {#if sync.pending}<span class="pending">{waiting}</span>{/if}
        </p>
      {/if}
      {#each sync.conflicts as title (title)}
        <p class="sync-bar" role="alert">
          Your offline edit of <a href={pageHref(title)}>{title}</a> conflicted with a change made elsewhere. Both
          versions are in the page.
          <button onclick={() => (sync.conflicts = sync.conflicts.filter((t) => t !== title))}>Dismiss</button>
        </p>
      {/each}
      {#each sync.failed as f (f.title)}
        <p class="sync-bar" role="alert">
          Couldn't sync <a href={pageHref(f.title)}>{f.title}</a>: {f.error}. Your edit is kept on this device.
          <button onclick={() => (sync.failed = sync.failed.filter((x) => x !== f))}>Dismiss</button>
        </p>
      {/each}
      {#if update.ready}
        <p class="update-bar" role="status">
          A new version of Tracker is ready. <button onclick={update.apply}>Reload</button>
        </p>
      {/if}
      {#if error}
        <p class="error">{error}</p>
      {/if}
      {#if route.name === 'today'}
        <PageView today write />
      {:else if route.name === 'tasks'}
        <TasksPage />
      {:else if route.name === 'search'}
        <SearchPage query={route.query} />
      {:else if route.name === 'settings'}
        <SettingsPage />
      {:else if route.name === 'page'}
        {#key route.title}
          <PageView title={route.title} />
        {/key}
      {:else}
        <!-- No cursor, or phones would open the keyboard each time the app is opened. -->
        <PageView today />
      {/if}
    </main>
  </div>
{/if}
