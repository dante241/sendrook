<script lang="ts">
  import type { ExampleSummary_Serialize } from '../../bindings';
  import { t, tCode } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import { notify } from '../../stores/notify';
  import Empty from '../../ui/Empty.svelte';
  import Icon from '../../ui/Icon.svelte';
  import StatusPill from '../../ui/StatusPill.svelte';
  import { statusTone } from './status-tone';

  // Saved examples of one request: click a row to open it, rename inline (Enter saves, Esc cancels),
  // delete without asking (the status message offers Undo).
  let { requestId, onopen }: { requestId: string; onopen: (id: string) => void } = $props();

  let examples = $state<ExampleSummary_Serialize[]>([]);
  let renaming = $state<string | null>(null);
  let draft = $state('');

  async function load(id: string) {
    try {
      const list = await ipc.call('example_list', { requestId: id });
      if (id === requestId) examples = list;
    } catch (e) {
      notify.error(errorInfo(e));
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
      notify.error(errorInfo(e));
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

  /** Deletes `ex` without asking; Undo restores it (and lists it again while its request is shown).
   *  When the engine could not use the Trash, the message says so. */
  async function remove(ex: ExampleSummary_Serialize) {
    try {
      const receipt = await ipc.call('example_delete', { id: ex.id });
      examples = examples.filter((e) => e.id !== ex.id);
      const undo = async () => {
        const restored = await ipc.call('example_restore', { undo: receipt.undo });
        if (restored.request_id === requestId) await load(requestId);
      };
      const opts = { undo, warnings: receipt.warnings };
      const deleted = { name: ex.name };
      const [first] = receipt.warnings;
      if (first) {
        const warning = tCode(first.code, first.args);
        notify.status('docs-example-deleted-warned', { deleted: t('notify-example-deleted', deleted), warning }, opts);
      } else notify.status('notify-example-deleted', deleted, opts);
    } catch (e) {
      notify.error(errorInfo(e));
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
      <StatusPill tone={statusTone(ex.status)}>{ex.status}</StatusPill>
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
        <Icon name="pencil" size={14} />
      </button>
      <button
        type="button"
        class="action"
        data-testid="example-delete"
        aria-label={t('docs-example-delete')}
        title={t('docs-example-delete')}
        onclick={(e) => (e.stopPropagation(), remove(ex))}
      >
        <Icon name="trash-2" size={14} />
      </button>
    </li>
  {/each}
</ul>
{#if examples.length === 0}
  <Empty>{t('docs-examples-empty')}</Empty>
{/if}

<style>
  .examples {
    display: flex;
    flex-direction: column;
    gap: var(--s05);
    margin: 0;
    padding: var(--s1);
    list-style: none;
  }
  li {
    display: flex;
    align-items: center;
    gap: var(--s2);
    min-block-size: var(--row-tree);
    padding-inline: var(--s2) var(--s1);
    border-radius: var(--r-row);
    transition: background var(--fast) var(--ease);
  }
  li:hover {
    background: var(--fill-1);
  }
  .name {
    flex: 1;
    min-inline-size: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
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
    display: inline-flex;
    align-items: center;
    justify-content: center;
    inline-size: var(--h-md);
    block-size: var(--h-md);
    color: var(--fg-2);
    background: none;
    border: none;
    border-radius: var(--r-sm);
    padding: 0;
    opacity: 0;
    transition:
      opacity var(--fast) var(--ease),
      background var(--fast) var(--ease);
  }
  .action:hover {
    color: var(--fg);
    background: var(--fill-2);
  }
  li:hover .action,
  li:focus-within .action {
    opacity: 1;
  }
</style>
