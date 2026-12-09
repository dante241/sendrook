<script lang="ts">
  import type { ExampleSummary_Serialize } from '../../bindings';
  import { t } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import { toasts } from '../../stores/toasts';
  import EmptyState from '../common/EmptyState.svelte';

  // Saved examples of one request: click a row to open it, rename inline (Enter saves, Esc cancels),
  // delete.
  let { requestId, onopen }: { requestId: string; onopen: (id: string) => void } = $props();

  let examples = $state<ExampleSummary_Serialize[]>([]);
  let renaming = $state<string | null>(null);
  let draft = $state('');

  async function load(id: string) {
    try {
      const list = await ipc.call('example_list', { requestId: id });
      if (id === requestId) examples = list;
    } catch (e) {
      toasts.error(errorInfo(e));
    }
  }

  $effect(() => {
    renaming = null;
    load(requestId);
  });

  function startRename(ex: ExampleSummary_Serialize) {
    renaming = ex.id;
    draft = ex.name;
  }

  async function rename(id: string) {
    try {
      const updated = await ipc.call('example_rename', { id, name: draft });
      examples = examples.map((e) => (e.id === id ? updated : e));
      renaming = null;
    } catch (e) {
      toasts.error(errorInfo(e));
    }
  }

  function renameKey(e: KeyboardEvent, id: string) {
    if (e.key === 'Enter') {
      e.preventDefault();
      rename(id);
    } else if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      renaming = null;
    }
  }

  async function remove(id: string) {
    try {
      await ipc.call('example_delete', { id });
      examples = examples.filter((e) => e.id !== id);
    } catch (e) {
      toasts.error(errorInfo(e));
    }
  }

  function focus(el: HTMLInputElement) {
    el.focus();
    el.select();
  }
</script>

<ul class="examples" data-testid="example-list" aria-label={t('docs-examples-title')}>
  {#each examples as ex (ex.id)}
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
    <!-- The row opens the example for the mouse; the name button is the keyboard path. -->
    <li data-testid="example-row" data-id={ex.id} onclick={() => renaming !== ex.id && onopen(ex.id)}>
      <span class="status">{ex.status}</span>
      {#if renaming === ex.id}
        <input
          aria-label={t('docs-example-name')}
          bind:value={draft}
          use:focus
          onclick={(e) => e.stopPropagation()}
          onkeydown={(e) => renameKey(e, ex.id)}
          onblur={() => (renaming = null)}
        />
      {:else}
        <button type="button" class="name" onclick={(e) => (e.stopPropagation(), onopen(ex.id))}>{ex.name}</button>
      {/if}
      <button
        type="button"
        class="action"
        data-testid="example-rename"
        aria-label={t('docs-example-rename')}
        title={t('docs-example-rename')}
        onclick={(e) => (e.stopPropagation(), startRename(ex))}
      >
        {t('docs-example-rename')}
      </button>
      <button
        type="button"
        class="action"
        data-testid="example-delete"
        aria-label={t('docs-example-delete')}
        title={t('docs-example-delete')}
        onclick={(e) => (e.stopPropagation(), remove(ex.id))}
      >
        {t('docs-example-delete')}
      </button>
    </li>
  {/each}
</ul>
{#if examples.length === 0}
  <EmptyState message={t('docs-examples-empty')} />
{/if}

<style>
  .examples {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li {
    display: flex;
    align-items: center;
    gap: var(--s1);
    min-block-size: var(--row-tree);
    padding-inline: var(--s1);
    border-radius: var(--r-xs);
  }
  li:hover {
    background: var(--bg-3);
  }
  .status {
    font-family: var(--mono);
    font-size: var(--fs-small);
    color: var(--fg-2);
  }
  .name {
    flex: 1;
    text-align: start;
    background: none;
    border: none;
    padding: 0;
    font: inherit;
    color: var(--fg);
  }
  .examples input {
    flex: 1;
    font: inherit;
  }
  .action {
    font-size: var(--fs-small);
    color: var(--fg-2);
    background: none;
    border: none;
    padding: var(--s05);
    opacity: 0;
    transition: opacity var(--fast) var(--ease);
  }
  li:hover .action,
  li:focus-within .action {
    opacity: 1;
  }
</style>
