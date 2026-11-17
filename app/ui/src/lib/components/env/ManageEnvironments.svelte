<script lang="ts">
  import { onMount } from 'svelte';
  import type { KeyValue_Deserialize, KeyValue_Serialize, Variable, Variable_Deserialize } from '../../bindings';
  import { currentLang, t } from '../../i18n';
  import { env } from '../../stores/env';
  import Modal from '../common/Modal.svelte';
  import KvTable from '../kv/KvTable.svelte';
  import { sortedEnvironments } from './sorted';

  // "Manage environments": Globals then every environment on the side; the variables of the chosen one
  // (with the prompt column) on the right, plus rename/delete for an environment. Every write goes
  // through the `env` store, which sends the revision shown.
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

  /**
   * Rows from the table, keeping each row's `prompt` flag when the table did not carry it (bulk text
   * has no prompt column): the flag of the earlier row with the same key.
   */
  function toVariables(rows: KeyValue_Deserialize[]): Variable_Deserialize[] {
    const before = new Map(variables.map((v) => [v.key, v.prompt]));
    return rows.map((r) => {
      const prompt = 'prompt' in r ? r.prompt : before.get(r.key);
      return (prompt === undefined ? r : { ...r, prompt }) as Variable_Deserialize;
    });
  }

  async function saveRows(rows: KeyValue_Deserialize[]) {
    const next = toVariables(rows);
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

  async function confirmDelete() {
    const target = deleting;
    deleting = null;
    if (!target) return;
    await env.remove(target.id);
    if (chosen === target.id) chosen = null;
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

<Modal title={t('env-manage-title')} testid="env-manage-dialog" {onclose}>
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
        />
      {/key}
    </section>
  </div>
</Modal>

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
  .layout {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 3fr);
    gap: var(--space-5);
    min-block-size: 0;
  }
  nav {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    min-inline-size: 0;
    padding-inline-end: var(--space-4);
    border-inline-end: var(--border-width) solid var(--color-border);
  }
  ul {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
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
    background: var(--color-palette-selected);
  }
  section {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    min-inline-size: 0;
  }
  header {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    min-inline-size: 0;
  }
  h3 {
    flex: 1;
    margin: 0;
    overflow: hidden;
    font-size: var(--font-size-chrome);
    font-weight: var(--font-weight-semibold);
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .name-field {
    flex: 1;
    min-inline-size: 0;
  }
  p {
    margin: 0;
    color: var(--color-text-muted);
  }
</style>
