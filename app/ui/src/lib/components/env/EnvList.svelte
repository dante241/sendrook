<script lang="ts">
  import { onMount } from 'svelte';
  import { t } from '../../i18n';
  import { ipc } from '../../ipc';
  import { disposeContextMenus, openContextMenu } from '../../native-menu';
  import { env } from '../../stores/env';
  import { workspace } from '../../stores/workspace';
  import { ICONS } from '../../ui/icons';
  import Button from '../../ui/Button.svelte';
  import MethodBadge from '../../ui/MethodBadge.svelte';
  import ToolbarButton from '../../ui/ToolbarButton.svelte';
  import ItemConfigDialog from '../config/ItemConfigDialog.svelte';
  import { envScope, removeEnvironment } from './env-view';

  // The sidebar of the environments view: Globals and the environments (colour dot, variable count or
  // the active mark), the collections that define variables (their settings open on click), and the
  // read-only sources (the workspace `.env`, the OS environment). Add sits on the Environments header;
  // an environment's context menu (or Delete / ⌘⌫ on its row) uses, duplicates or deletes it.

  const FolderGlyph = ICONS.folder;
  const snapshot = env.snapshot;
  // In the order of the workspace's files, as the user arranged them.
  const environments = $derived($snapshot?.environments ?? []);
  const active = $derived($snapshot?.active ?? null);
  const scope = $derived($envScope);

  /** Collections with variables of their own, with how many. */
  let collections = $state<{ id: string; name: string; count: number }[]>([]);
  let configuring = $state<string | null>(null);
  let adding = $state(false);
  let draft = $state('');

  const roots = $derived(($workspace.tree?.nodes ?? []).filter((n) => n.kind === 'Collection'));
  $effect(() => {
    const list = roots;
    void (async () => {
      const found = await Promise.all(
        list.map(async (n) => {
          try {
            const config = await ipc.call('item_config_get', { id: n.id });
            return { id: n.id, name: n.name, count: config.variables.length };
          } catch {
            return { id: n.id, name: n.name, count: 0 };
          }
        }),
      );
      collections = found.filter((c) => c.count > 0);
    })();
  });

  onMount(() => {
    void env.load();
    return disposeContextMenus;
  });

  function focusInput(node: HTMLInputElement) {
    node.focus();
  }

  function startAdd() {
    draft = '';
    adding = true;
  }

  async function duplicate(id: string) {
    const copy = await env.duplicate(id);
    if (copy) envScope.set({ kind: 'env', id: copy.id });
  }

  function rowMenu(e: MouseEvent, target: { id: string; name: string }) {
    void openContextMenu(e, [
      { id: 'env-use', label: t('env-use'), enabled: target.id !== active, action: () => env.select(target.id) },
      { id: 'env-duplicate', label: t('env-duplicate'), action: () => duplicate(target.id) },
      { separator: true },
      { id: 'env-remove', label: t('env-remove'), action: () => removeEnvironment(target) },
    ]);
  }

  function rowKey(e: KeyboardEvent, target: { id: string; name: string }) {
    if (e.key === 'Delete' || (e.key === 'Backspace' && (e.metaKey || e.ctrlKey))) {
      e.preventDefault();
      void removeEnvironment(target);
    }
  }

  async function commitAdd() {
    if (!adding) return;
    adding = false;
    const name = draft.trim();
    if (!name) return;
    const known = new Set(environments.map((e) => e.id));
    await env.create(name);
    const made = ($snapshot?.environments ?? []).find((e) => !known.has(e.id));
    if (made) envScope.set({ kind: 'env', id: made.id });
  }
</script>

<nav class="scopes edge-scroll" aria-label={t('env-scopes-label')} data-testid="env-list">
  <div class="sec">
    <span class="sec-title">{t('env-sec-environments')}</span>
    <ToolbarButton icon="plus" label={t('env-add')} testid="env-add" onclick={startAdd} />
  </div>
  <button
    type="button"
    class={['row', scope.kind === 'globals' && 'on']}
    aria-current={scope.kind === 'globals'}
    data-testid="env-globals"
    onclick={() => envScope.set({ kind: 'globals' })}
  >
    <span class="dotc env-gray" aria-hidden="true"></span>
    <span class="name">{t('env-globals')}</span>
    <span class="dim">{$snapshot?.globals.length ?? 0}</span>
  </button>
  {#each environments as e (e.id)}
    {@const on = scope.kind === 'env' && scope.id === e.id}
    <button
      type="button"
      class={['row', on && 'on']}
      aria-current={on}
      data-testid="env-list-item"
      data-env-color={e.color ?? undefined}
      title={e.name}
      onclick={() => envScope.set({ kind: 'env', id: e.id })}
      oncontextmenu={(ev) => rowMenu(ev, e)}
      onkeydown={(ev) => rowKey(ev, e)}
    >
      <span class={['dotc', `env-${e.color ?? 'gray'}`]} aria-hidden="true"></span>
      <span class="name">{e.name}</span>
      {#if e.id === active}
        <span class="dim" role="img" data-testid="env-active" aria-label={t('env-active')} title={t('env-active')}>{t('env-active-badge')}</span>
      {:else}
        <span class="dim">{e.variables?.length ?? 0}</span>
      {/if}
    </button>
  {/each}
  {#if adding}
    <input
      class="input name-field"
      aria-label={t('env-name-label')}
      bind:value={draft}
      use:focusInput
      onkeydown={(e) => {
        if (e.key === 'Enter') {
          e.preventDefault();
          void commitAdd();
        } else if (e.key === 'Escape') adding = false;
      }}
      onblur={() => void commitAdd()}
      autocomplete="off"
      spellcheck="false"
    />
  {:else if environments.length === 0 && $snapshot}
    <div class="hint" data-testid="env-empty-hint">
      <span>{t('env-empty-hint')}</span>
      <Button variant="link" size="sm" testid="env-empty-add" onclick={startAdd}>{t('env-new')}</Button>
    </div>
  {/if}

  {#if collections.length > 0}
    <div class="sec">{t('env-sec-collections')}</div>
    {#each collections as c (c.id)}
      <button type="button" class="row" data-testid="env-collection" title={c.name} onclick={() => (configuring = c.id)}>
        <FolderGlyph class="fold" size={15} strokeWidth={1.75} aria-hidden="true" />
        <span class="name">{c.name}</span>
        <span class="dim">{c.count}</span>
      </button>
    {/each}
  {/if}

  <div class="sec">{t('env-sec-sources')}</div>
  {#each [['dotenv', '.env', 'env-source-dotenv', 'env-source-dotenv-note'], ['os', '$OS', 'env-source-os', 'env-source-readonly']] as const as [source, badge, label, note] (source)}
    {@const on = scope.kind === 'source' && scope.source === source}
    <button
      type="button"
      class={['row', on && 'on']}
      aria-current={on}
      data-testid="env-source"
      data-source={source}
      onclick={() => envScope.set({ kind: 'source', source })}
    >
      <MethodBadge method={badge} fit />
      <span class="name">{t(label)}</span>
      <span class="dim">{t(note)}</span>
    </button>
  {/each}
</nav>

{#if configuring}
  <ItemConfigDialog id={configuring} onclose={() => (configuring = null)} />
{/if}

<style>
  .scopes {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-block-size: 0;
    overflow-y: scroll;
    padding: 0 0 0 calc(var(--s1) * 2.5);
  }
  .name {
    min-inline-size: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .name-field {
    flex: none;
    margin: var(--s05) var(--s2);
    background: var(--field-bg);
    color: var(--fg);
  }
  /* The add button sits at the end of the Environments header, a bit smaller than a toolbar button. */
  .sec-title {
    flex: 1;
    min-inline-size: 0;
  }
  .sec :global(.tb) {
    inline-size: var(--h-md);
    block-size: var(--h-md);
    margin-block: calc(var(--s1) * -1);
    margin-inline-end: calc(var(--s2) * -1);
  }
  .hint {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: var(--s1);
    padding: var(--s1) var(--s2) var(--s2);
    color: var(--fg-2);
    font-size: var(--fs-small);
  }
</style>
