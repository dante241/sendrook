<script lang="ts">
  import { onMount } from 'svelte';
  import type { EnvColor, KeyValue_Deserialize, KeyValue_Serialize, Variable, Variable_Deserialize } from '../../bindings';
  import { currentLang, t, tCode } from '../../i18n';
  import { env } from '../../stores/env';
  import { notify } from '../../stores/notify';
  import Button from '../../ui/Button.svelte';
  import Icon from '../../ui/Icon.svelte';
  import PopUp from '../../ui/PopUp.svelte';
  import KvTable from '../kv/KvTable.svelte';
  import { sortedEnvironments } from './sorted';

  // The environments view of the content area: Globals then every environment (colour dot, active mark)
  // on the side; the variables of the chosen one (with the prompt and secret columns) on the right, plus
  // Use This Environment, the colour pop-up, rename and delete (no question: the status message offers
  // Undo). Every write goes through the `env` store, which sends the revision shown; secret values go to
  // the secret store and are never shown. Escape leaves the view (`onclose`).
  let { onclose }: { onclose: () => void } = $props();

  /** The colours the pop-up offers; `''` is None. */
  type ColorChoice = '' | Exclude<EnvColor, 'gray'>;

  const snapshot = env.snapshot;
  const environments = $derived(sortedEnvironments($snapshot?.environments ?? [], currentLang()));
  const active = $derived($snapshot?.active ?? null);
  let chosen = $state<string | null>(null);
  /** The chosen environment; `null` shows the globals (also when the chosen one is gone). */
  const selected = $derived(environments.find((e) => e.id === chosen) ?? null);
  const variables = $derived<Variable[]>(selected ? (selected.variables ?? []) : ($snapshot?.globals ?? []));
  /** The variables as table rows (a variable is a key-value row plus `prompt`; no description is `undefined`). */
  const rows = $derived<KeyValue_Serialize[]>(
    variables.map(({ description, ...v }) => (description == null ? v : { ...v, description }) as KeyValue_Serialize),
  );
  const colorOptions = $derived<{ value: ColorChoice; label: string }[]>([
    { value: '', label: t('env-color-none') },
    { value: 'green', label: t('env-color-green') },
    { value: 'amber', label: t('env-color-amber') },
    { value: 'red', label: t('env-color-red') },
  ]);
  /** Gray is no tint of its own: the pop-up shows it as None. */
  const color = $derived<ColorChoice>(!selected?.color || selected.color === 'gray' ? '' : selected.color);

  let adding = $state(false);
  let renaming = $state(false);
  let draft = $state('');

  onMount(() => void env.load());

  function focusInput(node: HTMLInputElement) {
    node.focus();
    node.select();
  }

  /** The table's rows are the variables: it keeps each row's `prompt` and `secret` flags, also through bulk text. */
  async function saveRows(rows: KeyValue_Deserialize[]) {
    const next = rows as Variable_Deserialize[];
    if (selected) await env.save({ ...selected, variables: next });
    else await env.setGlobals(next);
  }

  async function saveColor(choice: ColorChoice) {
    if (selected) await env.save({ ...selected, color: choice || null });
  }

  function startAdd() {
    renaming = false;
    draft = '';
    adding = true;
  }

  function startRename() {
    if (!selected) return;
    adding = false;
    draft = selected.name;
    renaming = true;
  }

  /** Commits the name being typed (Enter or leaving the field); an empty or unchanged name does nothing. */
  async function commitName() {
    const name = draft.trim();
    const target = selected;
    const wasAdding = adding;
    if (!adding && !renaming) return;
    adding = renaming = false;
    if (!name) return;
    if (wasAdding) {
      const known = new Set(environments.map((e) => e.id));
      await env.create(name);
      chosen = ($snapshot?.environments ?? []).find((e) => !known.has(e.id))?.id ?? chosen;
    } else if (target && name !== target.name) {
      await env.save({ ...target, name });
    }
  }

  function onNameKey(e: KeyboardEvent) {
    if (e.key === 'Enter') {
      e.preventDefault();
      void commitName();
    }
  }

  /** Deletes without asking; Undo restores it (selected again, its id is still chosen). A failed delete keeps
   *  the selection; a deleted one falls back to the globals. When the engine could not use the Trash, the
   *  message says so. */
  async function remove(target: { id: string; name: string }) {
    const receipt = await env.remove(target.id);
    if (!receipt) return;
    const deleted = { name: target.name };
    const opts = { undo: () => env.restore(receipt.undo), warnings: receipt.warnings };
    const [first] = receipt.warnings;
    if (first) {
      const warning = tCode(first.code, first.args ?? undefined);
      notify.status('env-deleted-warned', { deleted: t('notify-env-deleted', deleted), warning }, opts);
    } else notify.status('notify-env-deleted', deleted, opts);
  }
</script>

{#snippet nameField(label: string)}
  <input
    class="name-field"
    aria-label={label}
    bind:value={draft}
    use:focusInput
    onkeydown={onNameKey}
    onblur={() => void commitName()}
    autocomplete="off"
    spellcheck="false"
  />
{/snippet}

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
  <nav aria-label={t('env-list-label')}>
    <button
      type="button"
      class="entry"
      class:chosen={!selected}
      aria-current={!selected}
      data-testid="env-globals"
      onclick={() => (chosen = null)}
    >
      <Icon name="globe" size={12} />
      <span class="name">{t('env-globals')}</span>
    </button>
    <ul>
      {#each environments as e (e.id)}
        <li>
          <button
            type="button"
            class="entry"
            class:chosen={selected?.id === e.id}
            aria-current={selected?.id === e.id}
            data-testid="env-list-item"
            data-env-color={e.color ?? undefined}
            title={e.name}
            onclick={() => (chosen = e.id)}
          >
            <span class={['dotc', `env-${e.color ?? 'gray'}`]} aria-hidden="true"></span>
            <span class="name">{e.name}</span>
            {#if e.id === active}
              <span class="active" role="img" data-testid="env-active" aria-label={t('env-active')} title={t('env-active')}>
                <Icon name="check" size={12} />
              </span>
            {/if}
          </button>
        </li>
      {/each}
    </ul>
    {#if adding}
      {@render nameField(t('env-name-label'))}
    {:else}
      <Button variant="plain" size="sm" testid="env-add" onclick={startAdd}>
        <Icon name="plus" size={12} />
        {t('env-add')}
      </Button>
    {/if}
  </nav>

  <section>
    <header>
      {#if renaming && selected}
        {@render nameField(t('env-name-label'))}
      {:else}
        <h3 title={selected?.name ?? t('env-globals')}>{selected?.name ?? t('env-globals')}</h3>
        {#if selected}
          <Button variant="plain" size="sm" testid="env-rename" onclick={startRename}>{t('env-rename')}</Button>
          <Button variant="plain" size="sm" testid="env-delete" onclick={() => void remove({ id: selected.id, name: selected.name })}>
            {t('env-delete')}
          </Button>
        {/if}
      {/if}
    </header>
    {#if selected}
      <div class="controls">
        <span class="color-label">{t('env-color-label')}</span>
        <PopUp
          value={color}
          options={colorOptions}
          size="sm"
          testid="env-color"
          aria-label={t('env-color-label')}
          onchange={(c) => void saveColor(c)}
        />
        <span class="sp"></span>
        <Button size="sm" testid="env-use" disabled={selected.id === active} onclick={() => void env.select(selected.id)}>
          {t(selected.id === active ? 'env-in-use' : 'env-use')}
        </Button>
      </div>
    {/if}
    {#key selected?.id ?? ''}
      <KvTable
        {rows}
        label={selected ? t('env-variables', { name: selected.name }) : t('env-globals')}
        onchange={saveRows}
        promptColumn
        secretColumn
        secretScope={selected ? { type: 'environment', id: selected.id } : { type: 'globals' }}
      />
    {/key}
  </section>
</div>

<style>
  .environments-view {
    display: grid;
    grid-template-columns: minmax(calc(var(--s8) * 4), 1fr) minmax(0, 3fr);
    flex: 1;
    min-block-size: 0;
    overflow: auto;
  }
  nav {
    display: flex;
    flex-direction: column;
    gap: var(--s05);
    min-inline-size: 0;
    padding: var(--s3) var(--s2);
    border-inline-end: var(--hairline) solid var(--sep);
  }
  ul {
    display: flex;
    flex-direction: column;
    gap: var(--s05);
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .entry {
    display: flex;
    align-items: center;
    gap: var(--s15);
    inline-size: 100%;
    padding: var(--s1) var(--s3);
    border-radius: var(--r-sm);
    background: transparent;
    text-align: start;
  }
  .entry:hover {
    background: var(--fill-1);
  }
  .entry.chosen {
    background: var(--accent-soft);
  }
  .name {
    flex: 1;
    min-inline-size: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .active {
    display: inline-flex;
    flex: none;
    color: var(--link);
  }
  section {
    display: flex;
    flex-direction: column;
    gap: var(--s2);
    min-inline-size: 0;
    padding: var(--s3) var(--s4);
  }
  header,
  .controls {
    display: flex;
    align-items: center;
    gap: var(--s1);
    min-inline-size: 0;
  }
  h3 {
    flex: 1;
    margin: 0;
    overflow: hidden;
    font-size: var(--fs-title);
    font-weight: var(--fw-semibold);
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .color-label {
    color: var(--fg-2);
  }
  .sp {
    flex: 1;
  }
  .name-field {
    flex: 1;
    min-inline-size: 0;
  }
</style>
