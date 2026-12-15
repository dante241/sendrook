<script lang="ts">
  import { onDestroy } from 'svelte';
  import type { EnvColor, EnvSources, SecretScope, Variable_Deserialize, Variable_Serialize } from '../../bindings';
  import { currentLang, t } from '../../i18n';
  import { errorInfo } from '../../ipc';
  import { isMac } from '../../shortcuts';
  import { env } from '../../stores/env';
  import { notify } from '../../stores/notify';
  import { secrets } from '../../stores/secrets';
  import Button from '../../ui/Button.svelte';
  import Card from '../../ui/Card.svelte';
  import Empty from '../../ui/Empty.svelte';
  import FormRow from '../../ui/FormRow.svelte';
  import Icon from '../../ui/Icon.svelte';
  import PopUp from '../../ui/PopUp.svelte';
  import StatusPill from '../../ui/StatusPill.svelte';
  import Table from '../../ui/Table.svelte';
  import Tag from '../../ui/Tag.svelte';
  import TemplateSuggest from '../template/TemplateSuggest.svelte';
  import { envContext } from './env-context';
  import { credentialName, envFilter, envMode, envScope, removeEnvironment } from './env-view';
  import { sortedEnvironments } from './sorted';

  // The content area of the environments view, for the scope chosen in the sidebar: the variables of
  // the globals or of an environment (enabled, name, shared value, this device's value, type), the
  // card of the chosen variable (or of the scope: name, colour, delete) and which layer wins; the text
  // of an environment's file in YAML mode; the pairs of a read-only source. Every write goes through
  // the `env` store, which sends the revision shown; secret values go to the secret store and are only
  // shown on request. Escape leaves the view (`onclose`).
  let { onclose }: { onclose: () => void } = $props();

  type Kind = 'text' | 'secret' | 'prompt';
  type ColorChoice = '' | Exclude<EnvColor, 'gray'>;

  const snapshot = env.snapshot;
  const environments = $derived(sortedEnvironments($snapshot?.environments ?? [], currentLang()));
  const scope = $derived($envScope);
  /** The chosen environment; `null` shows the globals (also when the chosen one is gone). */
  const selected = $derived(scope.kind === 'env' ? (environments.find((e) => e.id === scope.id) ?? null) : null);
  const variables = $derived<Variable_Serialize[]>(
    (selected ? (selected.variables ?? []) : ($snapshot?.globals ?? [])) as Variable_Serialize[],
  );
  const local = $derived(selected ? ($snapshot?.local?.[selected.id] ?? {}) : {});
  const query = $derived($envFilter.trim().toLowerCase());
  /** The rows shown, each with its place in `variables` (what a save writes back). */
  const shown = $derived(
    variables
      .map((v, index) => ({ v, index }))
      .filter(({ v }) => !query || v.key.toLowerCase().includes(query) || (!v.secret && v.value.toLowerCase().includes(query))),
  );
  const secretScope = $derived<SecretScope>(selected ? { type: 'environment', id: selected.id } : { type: 'globals' });
  /** The `{{` suggestions of a value: the globals, and the chosen environment's variables over them. */
  const suggestContext = $derived(envContext($snapshot, selected?.id ?? null));
  /** The value field being edited; the one suggestion list follows it. */
  let valueInput = $state<HTMLInputElement>();

  let picked = $state<string | null>(null);
  const variable = $derived(picked === null ? undefined : variables.find((v) => v.key === picked));
  let usage = $state<number | null>(null);
  let revealed = $state<{ key: string; value: string | null } | null>(null);
  let settingSecret = $state(false);
  let secretDraft = $state('');
  let renaming = $state(false);
  let draft = $state('');
  let yaml = $state<string | null>(null);
  let sources = $state<EnvSources | null>(null);
  /** Source variables with a credential-like name whose value the user chose to show. */
  let unmasked = $state<string[]>([]);

  const mac = isMac();
  const kindOf = (v: Variable_Serialize): Kind => (v.secret ? 'secret' : v.prompt ? 'prompt' : 'text');
  const kindOptions = $derived<{ value: Kind; label: string }[]>([
    { value: 'text', label: t('env-type-text') },
    { value: 'secret', label: t(mac ? 'env-type-secret-mac' : 'env-type-secret') },
    { value: 'prompt', label: t('env-type-prompt') },
  ]);
  const colorOptions = $derived<{ value: ColorChoice; label: string }[]>([
    { value: '', label: t('env-color-none') },
    { value: 'green', label: t('env-color-green') },
    { value: 'amber', label: t('env-color-amber') },
    { value: 'red', label: t('env-color-red') },
  ]);
  /** Gray is no tint of its own: the pop-up shows it as None. */
  const color = $derived<ColorChoice>(!selected?.color || selected.color === 'gray' ? '' : selected.color);
  const layers = ['env-layer-global', 'env-layer-collection', 'env-layer-folder', 'env-layer-environment', 'env-layer-dotenv', 'env-layer-prompt'];

  // Another scope or variable: forget what was shown for the previous one.
  $effect(() => {
    void scope;
    picked = null;
    renaming = false;
    unmasked = [];
  });
  $effect(() => {
    void picked;
    revealed = null;
    settingSecret = false;
  });

  $effect(() => {
    const id = selected?.id;
    const key = picked;
    usage = null;
    if (!id || key === null) return;
    void env.usage(id, key).then((n) => {
      if (selected?.id === id && picked === key) usage = n;
    });
  });

  $effect(() => {
    const id = selected?.id;
    yaml = null;
    if (!id || $envMode !== 'yaml') return;
    void env.yaml(id).then((text) => {
      if (selected?.id === id) yaml = text;
    });
  });

  $effect(() => {
    if (scope.kind === 'source' && sources === null) void env.sources().then((s) => (sources = s));
  });

  // Leaving the view starts it again on the globals.
  onDestroy(() => {
    envScope.set({ kind: 'globals' });
    envMode.set('table');
  });

  function focusInput(node: HTMLInputElement) {
    node.focus();
    node.select();
  }

  async function saveRows(next: Variable_Serialize[]) {
    const rows = next as Variable_Deserialize[];
    if (selected) await env.save({ ...selected, variables: rows });
    else await env.setGlobals(rows);
  }

  const patch = (index: number, change: Partial<Variable_Serialize>) =>
    saveRows(variables.map((v, i) => (i === index ? ({ ...v, ...change } as Variable_Serialize) : v)));

  function setKind(index: number, kind: Kind) {
    const v = variables[index];
    if (!v || kindOf(v) === kind) return;
    // A row turned secret keeps no value in the file: its value goes to the secret store instead.
    if (kind === 'secret') void patch(index, { secret: true, prompt: false, value: '' });
    else void patch(index, { secret: false, prompt: kind === 'prompt' });
  }

  function setText(index: number, field: 'key' | 'value', value: string) {
    const v = variables[index];
    if (!v || v[field] === value) return;
    if (field === 'key' && picked === v.key) picked = value;
    void patch(index, { [field]: value });
  }

  function setLocal(key: string, value: string) {
    if (!selected || (local[key] ?? '') === value) return;
    void env.setLocal(selected.id, key, value === '' ? null : value);
  }

  function add(el: HTMLInputElement) {
    const key = el.value.trim();
    el.value = '';
    if (!key) return;
    void saveRows([...variables, { key, value: '', enabled: true } as Variable_Serialize]);
    picked = key;
  }

  async function toggleReveal(key: string) {
    if (revealed?.key === key) {
      revealed = null;
      return;
    }
    try {
      revealed = { key, value: await secrets.reveal(secretScope, key) };
    } catch (e) {
      notify.error(errorInfo(e));
    }
  }

  async function saveSecret(key: string) {
    const value = secretDraft;
    secretDraft = '';
    settingSecret = false;
    try {
      await secrets.set(secretScope, key, value);
      if (revealed?.key === key) revealed = { key, value };
    } catch (e) {
      notify.error(errorInfo(e));
    }
  }

  /** Commits the name being typed (Enter or leaving the field); an empty or unchanged name does nothing. */
  async function commitName() {
    if (!renaming) return;
    renaming = false;
    const name = draft.trim();
    if (selected && name && name !== selected.name) await env.save({ ...selected, name });
  }

  function onRowKey(e: KeyboardEvent, key: string) {
    if ((e.key === 'Enter' || e.key === ' ') && e.target === e.currentTarget) {
      e.preventDefault();
      picked = key;
    }
  }
</script>

{#snippet empty()}<span class="dim">{t('env-no-value')}</span>{/snippet}

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div
  class="environments-view"
  data-testid="environments-view"
  role="region"
  aria-label={t('env-manage-title')}
  onkeydown={(e) => {
    if (e.key === 'Escape' && !e.defaultPrevented) onclose();
  }}
>
  {#if scope.kind === 'source'}
    {@const pairs = Object.entries((scope.source === 'dotenv' ? sources?.dotenv : sources?.os) ?? {}).filter(
      ([k, v]) => !query || k.toLowerCase().includes(query) || (!credentialName(k) && v.toLowerCase().includes(query)),
    )}
    {#if pairs.length === 0}
      <Empty data-testid="env-source-empty">{t('env-source-empty')}</Empty>
    {:else}
      <Card>
        <Table testid="env-source-table" aria-label={t(scope.source === 'dotenv' ? 'env-source-dotenv' : 'env-source-os')}>
          <thead><tr><th class="key">{t('env-col-variable')}</th><th>{t('env-value')}</th></tr></thead>
          <tbody>
            {#each pairs as [key, value] (key)}
              <tr>
                <td class="mono">{key}</td>
                <td class="mono">
                  {#if !credentialName(key)}
                    {value}
                  {:else}
                    {@const open = unmasked.includes(key)}
                    <span class="source-value">
                      {#if open}
                        <span data-testid="env-source-value">{value}</span>
                      {:else}
                        <span data-testid="env-source-value" aria-label={t('secrets-masked', { name: key })}>••••</span>
                      {/if}
                      <Button
                        size="sm"
                        testid="env-source-reveal"
                        aria-label={t(open ? 'secrets-hide-label' : 'secrets-reveal-label', { name: key })}
                        onclick={() => (unmasked = open ? unmasked.filter((k) => k !== key) : [...unmasked, key])}
                        >{t(open ? 'env-hide' : 'env-show')}</Button
                      >
                    </span>
                  {/if}
                </td>
              </tr>
            {/each}
          </tbody>
        </Table>
      </Card>
    {/if}
  {:else if selected && $envMode === 'yaml'}
    <Card>
      <pre class="yaml" data-testid="env-yaml" aria-label={t('env-variables', { name: selected.name })}>{yaml ?? ''}</pre>
    </Card>
  {:else}
    <Card>
      <Table testid="kv-table" aria-label={selected ? t('env-variables', { name: selected.name }) : t('env-globals')}>
        <thead>
          <tr>
            <th class="cc"></th>
            <th class="key">{t('env-col-variable')}</th>
            <th>{t('env-col-shared')} <span class="paren">{t('env-col-shared-note')}</span></th>
            <th>{t('env-col-local')} <span class="paren">{t('env-col-local-note')}</span></th>
            <th class="type">{t('env-col-type')}</th>
          </tr>
        </thead>
        <tbody>
          {#each shown as { v, index } (index)}
            {@const kind = kindOf(v)}
            {@const off = !(v.enabled ?? true)}
            <!-- svelte-ignore a11y_click_events_have_key_events -->
            <tr
              class={[picked === v.key && 'on', off && 'off']}
              data-testid="kv-row"
              data-key={v.key}
              tabindex="0"
              aria-selected={picked === v.key}
              onclick={() => (picked = v.key)}
              onkeydown={(e) => onRowKey(e, v.key)}
            >
              <td class="cc">
                <input
                  type="checkbox"
                  checked={!off}
                  aria-label={t('env-col-enabled', { name: v.key })}
                  data-testid="kv-enabled"
                  onchange={() => void patch(index, { enabled: off })}
                />
              </td>
              <td class="mono">
                <input
                  class="cell"
                  data-field="key"
                  value={v.key}
                  aria-label={t('env-key-label', { name: v.key })}
                  spellcheck="false"
                  autocomplete="off"
                  onchange={(e) => setText(index, 'key', e.currentTarget.value)}
                />
              </td>
              <td class="mono">
                {#if kind === 'secret'}
                  {@render empty()}
                {:else}
                  <input
                    class="cell"
                    data-field="value"
                    value={v.value}
                    placeholder={t('env-no-value')}
                    aria-label={t('env-shared-label', { name: v.key })}
                    spellcheck="false"
                    autocomplete="off"
                    onfocus={(e) => (valueInput = e.currentTarget)}
                    onchange={(e) => setText(index, 'value', e.currentTarget.value)}
                  />
                {/if}
              </td>
              <td class="mono">
                {#if kind === 'secret'}
                  {#if revealed?.key === v.key}
                    <span data-testid="kv-secret-value">{revealed.value ?? t('secrets-not-set')}</span>
                  {:else}
                    <span data-testid="kv-secret-value" aria-label={t('secrets-masked', { name: v.key })}>••••••••••••</span>
                  {/if}
                {:else if selected && kind === 'text'}
                  <input
                    class="cell"
                    data-field="local"
                    value={local[v.key] ?? ''}
                    placeholder={t('env-no-value')}
                    aria-label={t('env-local-label', { name: v.key })}
                    spellcheck="false"
                    autocomplete="off"
                    onfocus={(e) => (valueInput = e.currentTarget)}
                    onchange={(e) => setLocal(v.key, e.currentTarget.value)}
                  />
                {:else}
                  {@render empty()}
                {/if}
              </td>
              <td class="type">
                <!-- Reads as plain text; the pop-up opens over it. -->
                <span class="kind">
                  <span>{kindOptions.find((o) => o.value === kind)?.label}</span>
                  <select
                    value={kind}
                    data-testid="env-type"
                    aria-label={t('env-type-label', { name: v.key })}
                    onchange={(e) => setKind(index, e.currentTarget.value as Kind)}
                  >
                    {#each kindOptions as o (o.value)}<option value={o.value}>{o.label}</option>{/each}
                  </select>
                </span>
              </td>
            </tr>
          {/each}
          <tr class="add">
            <td class="cc"><span class="add-mark" aria-hidden="true"><Icon name="plus" size={12} /></span></td>
            <td>
              <input
                class="cell"
                data-field="new"
                placeholder={t('env-new-variable')}
                aria-label={t('env-new-variable')}
                data-testid="env-new-variable"
                spellcheck="false"
                autocomplete="off"
                onchange={(e) => add(e.currentTarget)}
              />
            </td>
            <td></td>
            <td></td>
            <td></td>
          </tr>
        </tbody>
      </Table>
    </Card>
    <TemplateSuggest input={valueInput} context={suggestContext} />

    <div class="cards">
      {#if variable}
        {@const kind = kindOf(variable)}
        <Card testid="env-variable-card">
          <FormRow
            heading
            label={variable.key}
            hint={t(kind === 'secret' ? 'env-var-secret-note' : kind === 'prompt' ? 'env-var-prompt-note' : 'env-var-text-note')}
          />
          <FormRow label={t('env-stored-in')}>
            <span>{t(kind === 'secret' ? (mac ? 'env-stored-keychain' : 'env-stored-secret') : 'env-stored-file')}</span>
          </FormRow>
          {#if selected}
            <FormRow label={t('env-used-by')} testid="env-used-by">
              <span>{usage === null ? '' : t('env-used-count', { count: usage })}</span>
            </FormRow>
          {/if}
          {#if kind === 'secret'}
            <FormRow label={t('env-value')}>
              {#if settingSecret}
                <input
                  class="secret-input"
                  type="password"
                  data-testid="kv-secret-input"
                  aria-label={t('secrets-input-label', { name: variable.key })}
                  bind:value={secretDraft}
                  use:focusInput
                  onkeydown={(e) => {
                    if (e.key === 'Enter') void saveSecret(variable.key);
                    else if (e.key === 'Escape') {
                      e.preventDefault();
                      settingSecret = false;
                    }
                  }}
                />
                <Button testid="kv-secret-save" onclick={() => void saveSecret(variable.key)}>{t('secrets-save')}</Button>
              {:else}
                <Button
                  testid="kv-secret-reveal"
                  aria-label={t(revealed ? 'secrets-hide-label' : 'secrets-reveal-label', { name: variable.key })}
                  onclick={() => void toggleReveal(variable.key)}>{t(revealed ? 'env-hide' : 'env-reveal')}</Button
                >
                <Button
                  testid="kv-secret-set"
                  aria-label={t('secrets-set-label', { name: variable.key })}
                  onclick={() => {
                    secretDraft = '';
                    settingSecret = true;
                  }}>{t('env-change')}</Button
                >
              {/if}
            </FormRow>
          {/if}
        </Card>
      {:else}
        <Card testid="env-scope-card">
          <FormRow heading label={selected?.name ?? t('env-globals')} hint={t(selected ? 'env-env-note' : 'env-globals-note')} />
          {#if selected}
            <FormRow label={t('env-name')}>
              {#if renaming}
                <input
                  class="name-field"
                  aria-label={t('env-name-label')}
                  bind:value={draft}
                  use:focusInput
                  onkeydown={(e) => {
                    if (e.key === 'Enter') {
                      e.preventDefault();
                      void commitName();
                    }
                  }}
                  onblur={() => void commitName()}
                  autocomplete="off"
                  spellcheck="false"
                />
              {:else}
                <Button
                  testid="env-rename"
                  onclick={() => {
                    draft = selected.name;
                    renaming = true;
                  }}>{t('env-rename')}</Button
                >
              {/if}
            </FormRow>
            <FormRow label={t('env-color-label')}>
              <PopUp
                value={color}
                options={colorOptions}
                testid="env-color"
                aria-label={t('env-color-label')}
                onchange={(c) => void env.save({ ...selected, color: c || null })}
              />
            </FormRow>
            <FormRow>
              <Button testid="env-delete" onclick={() => void removeEnvironment({ id: selected.id, name: selected.name })}>
                {t('env-delete')}
              </Button>
            </FormRow>
          {/if}
        </Card>
      {/if}
      <Card testid="env-wins">
        <FormRow heading label={t('env-wins-title')} hint={t('env-wins-note')} />
        <div class="chain">
          {#each layers as key, i (key)}
            {#if i > 0}<span class="sep" aria-hidden="true">›</span>{/if}
            <Tag filled={key === 'env-layer-environment' && selected !== null}>{t(key)}</Tag>
          {/each}
        </div>
        <FormRow label={t('env-undefined')} hint={t('env-undefined-note', { token: '{{x}}' })}>
          <StatusPill tone="warn">{t('env-undefined-level')}</StatusPill>
        </FormRow>
      </Card>
    </div>
  {/if}
</div>

<style>
  .environments-view {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: calc(var(--s1) * 4.5);
    min-block-size: 0;
    overflow: auto;
    padding: var(--s4);
  }
  .key {
    inline-size: 18%;
  }
  .type {
    inline-size: calc(var(--s1) * 30);
  }
  /* Same header and add row as the request's key-value tables (KvTable). */
  th {
    font-weight: var(--fw-semibold);
    border-block-end-color: var(--sep-strong);
  }
  .paren {
    font-weight: var(--fw-regular);
  }
  .add-mark {
    display: inline-flex;
    color: var(--fg-2);
  }
  .add .cell::placeholder {
    color: var(--fg-ph);
  }
  .cell {
    inline-size: 100%;
    padding: 0;
    border: 0;
    background: transparent;
    color: inherit;
    font: inherit;
    outline: none;
  }
  .cell::placeholder {
    color: var(--fg-2);
  }
  tr[aria-selected='true'] .cell::placeholder {
    color: inherit;
  }
  /* On the accent fill a dash stays full white; the table's 0.85 opacity would drop it under 4.5:1. */
  tr[aria-selected='true'] .dim {
    opacity: 1;
  }
  .off td,
  .off .cell {
    color: var(--fg-2);
  }
  .kind {
    position: relative;
    display: block;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .kind select {
    position: absolute;
    inset: 0;
    opacity: 0;
  }
  tr {
    cursor: default;
  }
  .cards {
    display: flex;
    flex-wrap: wrap;
    gap: var(--s4);
  }
  .cards > :global(*) {
    flex: 1 1 calc(var(--s1) * 90);
  }
  .chain {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--s15);
    min-block-size: calc(var(--s1) * 11);
    padding: 0 var(--s4);
    border-block-end: var(--hairline) solid var(--sep);
    font-size: var(--fs-mono);
  }
  .sep {
    color: var(--fg-2);
    font-size: var(--fs-small);
  }
  .yaml {
    margin: 0;
    padding: var(--s3) var(--s4);
    font-family: var(--mono);
    font-size: var(--fs-mono);
    white-space: pre-wrap;
    user-select: text;
  }
  .secret-input,
  .name-field {
    min-inline-size: 0;
  }
  .source-value {
    display: inline-flex;
    align-items: center;
    gap: var(--s2);
  }
</style>
