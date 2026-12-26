<script lang="ts">
  import type { ModelForm } from '../lib/bindings/ModelForm'
  import type { ProviderInfo } from '../lib/bindings/ProviderInfo'
  import type { Snippet } from 'svelte'

  /** One use of the AI in the settings form: on or off, provider and model. */
  let {
    title,
    about,
    value = $bindable(),
    providers,
    defaultModel,
    children,
  }: {
    title: string
    about: string
    value: ModelForm
    /** Those that can do it. */
    providers: ProviderInfo[]
    defaultModel: (p: ProviderInfo) => string | null
    children?: Snippet
  } = $props()

  const provider = $derived(providers.find((p) => p.name === value.provider))
  const NAMES: Record<string, string> = { claude: 'Anthropic Claude', gemini: 'Google Gemini' }
</script>

<fieldset>
  <legend><label><input type="checkbox" bind:checked={value.on} />{title}</label></legend>
  <p class="hint">{about}</p>
  {#if value.on}
    <label class="setting">
      <span>Provider</span>
      <!-- Another provider doesn't have this one's models. -->
      <select bind:value={() => value.provider, (name) => ((value.provider = name), (value.model = null))}>
        {#each providers as p (p.name)}<option value={p.name}>{NAMES[p.name] ?? p.name}</option>{/each}
      </select>
    </label>
    {#if provider && !provider.has_key}
      <p class="warning">Stays off for now: {provider.key_variable} isn't set in the server's environment.</p>
    {/if}
    <label class="setting">
      <span>Model</span>
      <input
        type="text"
        autocomplete="off"
        autocapitalize="off"
        spellcheck="false"
        placeholder={provider && `${defaultModel(provider)} (default)`}
        bind:value={() => value.model ?? '', (text) => (value.model = text.trim() || null)}
      />
    </label>
    {@render children?.()}
  {/if}
</fieldset>
