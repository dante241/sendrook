<script lang="ts">
  import { onMount } from 'svelte';
  import { t } from '../../i18n';
  import { ipc } from '../../ipc';
  import { env } from '../../stores/env';
  import { workspace } from '../../stores/workspace';
  import { ICONS } from '../../ui/icons';
  import MethodBadge from '../../ui/MethodBadge.svelte';
  import ToolbarButton from '../../ui/ToolbarButton.svelte';
  import ItemConfigDialog from '../config/ItemConfigDialog.svelte';
  import { envScope, removeEnvironment } from './env-view';

  // The sidebar of the environments view: Globals and the environments (colour dot, variable count or
  // the active mark), the collections that define variables (their settings open on click), and the
  // read-only sources (the workspace `.env`, the OS environment). Add and remove sit in the foot bar.

  const FolderGlyph = ICONS.folder;
  const snapshot = env.snapshot;
  // In the order of the workspace's files, as the user arranged them.
  const environments = $derived($snapshot?.environments ?? []);
  const active = $derived($snapshot?.active ?? null);
  const scope = $derived($envScope);
  const chosenEnv = $derived(scope.kind === 'env' ? environments.find((e) => e.id === scope.id) : undefined);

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

  onMount(() => void env.load());

  function focusInput(node: HTMLInputElement) {
    node.focus();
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

<nav class="scopes" aria-label={t('env-scopes-label')} data-testid="env-list">
  <div class="sec">{t('env-sec-environments')}</div>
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
      class="name-field"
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
<div class="foot">
  <ToolbarButton
    icon="plus"
    label={t('env-add')}
    testid="env-add"
    onclick={() => {
      draft = '';
      adding = true;
    }}
  />
  <ToolbarButton
    icon="minus"
    label={t('env-remove')}
    testid="env-remove"
    disabled={!chosenEnv}
    onclick={() => chosenEnv && void removeEnvironment({ id: chosenEnv.id, name: chosenEnv.name })}
  />
</div>

{#if configuring}
  <ItemConfigDialog id={configuring} onclose={() => (configuring = null)} />
{/if}

<style>
  .scopes {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-block-size: 0;
    overflow: auto;
    padding: 0 calc(var(--s1) * 2.5);
  }
  .name {
    min-inline-size: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .name-field {
    margin-inline: var(--s2);
  }
  .foot {
    display: flex;
    align-items: center;
    gap: var(--s1);
    block-size: calc(var(--s1) * 7.5);
    padding: 0 calc(var(--s1) * 2.5);
    border-block-start: var(--hairline) solid var(--sep);
  }
</style>
