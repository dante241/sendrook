<script lang="ts">
  import type { ExampleSummary_Serialize } from '../../bindings';
  import { t } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import { toasts } from '../../stores/toasts';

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
  {:else}
    <li class="empty">{t('docs-examples-empty')}</li>
  {/each}
</ul>

<style>
  .examples {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    min-block-size: var(--size-row-tree);
    padding-inline: var(--space-2);
    border-radius: var(--radius-sm);
  }
  li:hover {
    background: var(--color-surface-2);
  }
  li.empty {
    color: var(--color-text-muted);
  }
  li.empty:hover {
    background: none;
  }
  .status {
    font-family: var(--font-mono);
    font-size: var(--font-size-small);
    color: var(--color-text-muted);
  }
  .name {
    flex: 1;
    text-align: start;
    background: none;
    border: none;
    padding: 0;
    font: inherit;
    color: var(--color-text);
  }
  .examples input {
    flex: 1;
    font: inherit;
  }
  .action {
    font-size: var(--font-size-small);
    color: var(--color-text-muted);
    background: none;
    border: none;
    padding: var(--space-1);
    opacity: 0;
    transition: opacity var(--duration-fast) var(--ease-out);
  }
  li:hover .action,
  li:focus-within .action {
    opacity: 1;
  }
</style>
