<script lang="ts">
  import { onMount } from 'svelte';
  import type { KeyValue_Deserialize, KeyValue_Serialize, Variable, Variable_Deserialize } from '../../bindings';
  import { currentLang, t } from '../../i18n';
  import { env } from '../../stores/env';
  import Modal from '../common/Modal.svelte';
  import KvTable from '../kv/KvTable.svelte';
  import { sortedEnvironments } from './sorted';

  // The environments view of the content area: Globals then every environment on the side; the variables
  // of the chosen one (with the prompt and secret columns) on the right, plus rename/delete for an
  // environment. Every write goes through the `env` store, which sends the revision shown; secret values
  // go to the secret store. Escape leaves the view (`onclose`).
  let { onclose }: { onclose: () => void } = $props();

  const snapshot = env.snapshot;
  const environments = $derived(sortedEnvironments($snapshot?.environments ?? [], currentLang()));
  let chosen = $state<string | null>(null);
  /** The chosen environment; `null` shows the globals (also when the chosen one is gone). */
  const selected = $derived(environments.find((e) => e.id === chosen) ?? null);
  const variables = $derived<Variable[]>(selected ? (selected.variables ?? []) : ($snapshot?.globals ?? []));
  /** The variables as table rows (a variable is a key-value row plus `prompt`; no description is `undefined`). */
  const rows = $derived<KeyValue_Serialize[]>(
    variables.map(({ description, ...v }) => (description == null ? v : { ...v, description }) as KeyValue_Serialize),
  );

  let adding = $state(false);
  let renaming = $state(false);
  let draft = $state('');
  let deleting = $state<{ id: string; name: string } | null>(null);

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

  /** A failed delete (stale, already gone) keeps the selection; a deleted one falls back to the globals. */
  async function confirmDelete() {
    const target = deleting;
    deleting = null;
    if (!target) return;
    await env.remove(target.id);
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
    if (e.key === 'Escape' && !e.defaultPrevented && !deleting) onclose();
  }}
>
  <div class="layout">
    <nav aria-label={t('env-list-label')}>
      <button
        type="button"
        class="entry"
        class:chosen={!selected}
        aria-current={!selected}
        data-testid="env-globals"
        onclick={() => (chosen = null)}
      >
        {t('env-globals')}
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
              title={e.name}
              onclick={() => (chosen = e.id)}
            >
              {e.name}
            </button>
          </li>
        {/each}
      </ul>
      {#if adding}
        {@render nameField(t('env-name-label'))}
      {:else}
        <button type="button" class="subtle" data-testid="env-add" onclick={startAdd}>{t('env-add')}</button>
      {/if}
    </nav>

    <section>
      <header>
        {#if renaming && selected}
          {@render nameField(t('env-name-label'))}
        {:else}
          <h3 title={selected?.name ?? t('env-globals')}>{selected?.name ?? t('env-globals')}</h3>
          {#if selected}
            <button type="button" class="subtle" data-testid="env-rename" onclick={startRename}>{t('env-rename')}</button>
            <button
              type="button"
              class="subtle"
              data-testid="env-delete"
              onclick={() => (deleting = { id: selected.id, name: selected.name })}
            >
              {t('env-delete')}
            </button>
          {/if}
        {/if}
      </header>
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
</div>

{#if deleting}
  <Modal title={t('env-delete-title', { name: deleting.name })} testid="confirm-dialog" onclose={() => (deleting = null)}>
    <p>{t('env-delete-body')}</p>
    {#snippet footer()}
      <button type="button" data-testid="confirm-cancel" onclick={() => (deleting = null)}>{t('app-confirm-cancel')}</button>
      <button type="button" class="primary" data-testid="confirm-delete" onclick={confirmDelete}>
        {t('env-delete')}
      </button>
    {/snippet}
  </Modal>
{/if}

<style>
  .environments-view {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-block-size: 0;
    padding: var(--s4);
    overflow: auto;
  }
  .layout {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 3fr);
    gap: var(--s3);
    min-block-size: 0;
  }
  nav {
    display: flex;
    flex-direction: column;
    gap: var(--s05);
    min-inline-size: 0;
    padding-inline-end: var(--s2);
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
    inline-size: 100%;
    overflow: hidden;
    border-color: transparent;
    background: transparent;
    text-align: start;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .entry.chosen {
    background: var(--accent-soft);
  }
  section {
    display: flex;
    flex-direction: column;
    gap: var(--s15);
    min-inline-size: 0;
  }
  header {
    display: flex;
    align-items: center;
    gap: var(--s1);
    min-inline-size: 0;
  }
  h3 {
    flex: 1;
    margin: 0;
    overflow: hidden;
    font-size: var(--fs-chrome);
    font-weight: var(--fw-semibold);
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .name-field {
    flex: 1;
    min-inline-size: 0;
  }
  p {
    margin: 0;
    color: var(--fg-2);
  }
</style>
