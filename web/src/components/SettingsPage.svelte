<script lang="ts">
  import { onMount } from 'svelte'
  import { api, type LogLine, type Settings, type Status } from '../lib/api'
  import type { SettingsForm } from '../lib/bindings/SettingsForm'
  import { clock, relative } from '../lib/moment'
  import { logKey, veiled } from '../lib/privacy.svelte'
  import CleanUp from './CleanUp.svelte'
  import ModelSettings from './ModelSettings.svelte'

  /** How often the status and the log are looked at again. */
  const POLL_MS = 5000
  /** As many as the server keeps. */
  const MAX_LINES = 1000

  let settings = $state<Settings | null>(null)
  // What's being edited. Only sent with Save, as a change can cost money.
  let form = $state<SettingsForm | null>(null)
  let text = $state('')
  /** The text of "Your words" while it's edited. */
  let words = $state<string | null>(null)
  let raw = $state(false)
  let error = $state<string | null>(null)
  let busy = $state(false)
  let saved = $state(false)

  let status = $state<Status | null>(null)
  let statusError = $state<string | null>(null)
  let lines = $state.raw<LogLine[]>([])
  let log = $state<HTMLElement>()

  const changed = $derived(
    settings !== null && (raw ? text !== settings.text : JSON.stringify(form) !== JSON.stringify(settings.form)),
  )

  /** An emptied number field has no value. */
  const complete = $derived(raw || typeof form?.min_similarity === 'number')

  function show(s: Settings) {
    settings = s
    form = $state.snapshot(s.form)
    text = s.text
    words = null
    if (!s.form) raw = true // only the text can be fixed
  }

  async function load() {
    try {
      show(await api.settings())
      error = null
    } catch (e) {
      error = String(e)
    }
  }

  async function save() {
    busy = true
    try {
      const change = raw ? { text } : { form: $state.snapshot(form)! }
      show(await api.saveSettings(settings!.text, change))
      error = null
      saved = true
      await look()
    } catch (e) {
      error = String(e)
    } finally {
      busy = false
    }
  }

  function edited() {
    saved = false
    error = null
  }

  async function look() {
    try {
      const [now, more] = await Promise.all([api.status(), api.logs(lines.at(-1)?.id ?? 0)])
      status = now
      statusError = null
      // Follows the end, unless the user has scrolled up. Two looks at the same
      // time (after saving) can bring the same lines.
      const follow = !log || log.scrollHeight - log.scrollTop - log.clientHeight < 20
      const last = lines.at(-1)?.id ?? 0
      const fresh = more.filter((l) => l.id > last)
      if (fresh.length) lines = [...lines, ...fresh].slice(-MAX_LINES)
      if (follow) requestAnimationFrame(() => log && (log.scrollTop = log.scrollHeight))
    } catch (e) {
      statusError = String(e)
    }
  }

  onMount(() => {
    document.title = 'Settings · Tracker'
    void load()
    void look()
    const timer = setInterval(() => {
      if (document.visibilityState === 'visible') void look()
    }, POLL_MS)
    return () => clearInterval(timer)
  })

  const e = $derived(status?.embeddings)
  const c = $derived(status?.commits)
  const count = (n: number) => n.toLocaleString('en-US')
</script>

<div class="page settings">
  <header class="page-header">
    <h1>Settings</h1>
    {#if settings?.form}
      <button
        class="view-toggle"
        aria-pressed={raw}
        disabled={changed}
        title={changed ? 'Save or undo your changes first' : undefined}
        onclick={() => ((raw = !raw), edited())}>{raw ? 'Rendered' : 'Raw'}</button
      >
    {/if}
  </header>

  {#if settings}
    <section oninput={edited}>
      {#if settings.error}
        <p class="error">There's a mistake in .tracker, so the server won't start with it: {settings.error}</p>
      {/if}
      {#if raw}
        <textarea aria-label=".tracker" rows="14" spellcheck="false" autocapitalize="off" bind:value={text}></textarea>
        <p class="hint">
          The file .tracker in your notes. It's versioned with them, so never put an API key in it: those go in the
          server's environment.
        </p>
      {:else if form}
        <ModelSettings
          title="Ask AI"
          about="Answers questions on the search page. Each question sends all your notes to the provider."
          bind:value={form.assistant}
          providers={settings.providers}
          defaultModel={(p) => p.default_model}
        />
        <ModelSettings
          title="Find by meaning"
          about="Suggests related pages while you type, and in the search. Sends each sentence of your notes to the provider once."
          bind:value={form.embeddings}
          providers={settings.providers.filter((p) => p.default_embedding_model !== null)}
          defaultModel={(p) => p.default_embedding_model}
        >
          <label class="setting">
            <span>Least similarity</span>
            <input type="number" min="0" max="1" step="0.01" bind:value={form.min_similarity} />
          </label>
          <p class="hint">From 0 to 1. Higher gives fewer pages, but closer ones.</p>
          <label class="check"
            ><input type="checkbox" bind:checked={form.fragments} />Show related notes next to the text while writing, in
            wide windows</label
          >
        </ModelSettings>
        {#if form.embeddings.on && form.fragments}
          <ModelSettings
            title="Most relevant notes"
            about="Has a fast model pick the most helpful of the notes shown while writing. Sends the entry you're writing and these notes to the provider each time you pause."
            bind:value={form.ranking}
            providers={settings.providers}
            defaultModel={(p) => p.default_quick_model}
          />
        {/if}
        <fieldset>
          <legend><label><input type="checkbox" bind:checked={form.spelling} />Spelling</label></legend>
          <p class="hint">
            Corrects common mistakes once you leave an entry, and underlines other words it doesn't know. Without AI:
            nothing leaves your server.
          </p>
          {#if form.spelling}
            <label class="setting words">
              <span>Your words</span>
              <textarea
                rows="3"
                spellcheck="false"
                autocapitalize="off"
                bind:value={() => words ?? form!.words.join('\n'), (text) => ((words = text), (form!.words = text.split(/\s+/).filter(Boolean)))}
              ></textarea>
            </label>
            <p class="hint">
              One per line. For another language, put a Hunspell dictionary (.dic and .aff) in the folder dictionaries
              of your notes. A Plover dictionary (.json) there gives suggestions for raw steno.
            </p>
          {/if}
        </fieldset>
      {/if}
      <div class="settings-actions">
        <button class="primary" disabled={!changed || !complete || busy} onclick={save}>Save</button>
        {#if changed}<button disabled={busy} onclick={() => (show(settings!), edited())}>Undo</button>{/if}
        {#if saved && !changed}<span class="hint" role="status">Saved, and in effect.</span>{/if}
      </div>
    </section>
  {/if}
  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}

  <section>
    <h2>Status</h2>
    {#if statusError}
      <p class="error">{statusError}</p>
    {:else if status && c}
      <dl class="status-list">
        <dt>Find by meaning</dt>
        <dd>
          {#if !e}
            Off
          {:else}
            {#if e.state === 'ready'}
              Up to date: {count(e.done)} sentences
            {:else if e.state === 'off'}
              Can't work
            {:else}
              {count(e.done)} of {count(e.total)} sentences
              <progress value={e.done} max={e.total || 1}></progress>
            {/if}
            {#if e.error}
              <p class="error">{e.error}</p>
              {#if e.next_try}<p class="hint">Next try {relative(e.next_try)}.</p>{/if}
            {/if}
          {/if}
        </dd>
        <dt>Last commit</dt>
        <dd>
          {#if c.last}<span title={clock(c.last)}>{relative(c.last)}</span>{:else}None yet{/if}
          {#if c.error}<p class="error">{c.error}</p>{/if}
        </dd>
        <dt>Not committed</dt>
        <dd>
          {#if c.waiting}
            {c.waiting === 1 ? '1 file' : `${count(c.waiting)} files`}{#if c.due}, next commit {relative(c.due)}{/if}
          {:else}
            Nothing edited here
          {/if}
        </dd>
      </dl>
    {:else}
      <p class="loading">Loading…</p>
    {/if}
  </section>

  <CleanUp />

  <section>
    <h2>Log</h2>
    <!-- Names pages, so it's blurred in privacy mode. Scrolls, so the keyboard has to reach it. -->
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <div class="log" role="log" aria-label="Log" tabindex="0" bind:this={log} data-veiled={veiled(logKey)}>
      {#each lines as l (l.id)}
        <div><time>{clock(l.time)}</time> <span class="level-{l.level.toLowerCase()}">{l.level}</span> {l.text}</div>
      {/each}
    </div>
    <p class="hint">The latest 1,000 lines since the server was started.</p>
  </section>
</div>
