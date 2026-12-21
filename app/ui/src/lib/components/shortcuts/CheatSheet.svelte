<script lang="ts">
  import type { ShortcutBinding } from '../../bindings';
  import type { CommandId } from '../../commands';
  import { t } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import { normalize } from '../../palette-search';
  import { ariaKeyshortcuts, bindingLabel, bindingParts, effectiveBindings, isMac, type Overrides } from '../../shortcuts';
  import { notify } from '../../stores/notify';
  import Button from '../../ui/Button.svelte';
  import Empty from '../../ui/Empty.svelte';
  import Kbd from '../../ui/Kbd.svelte';
  import SearchField from '../../ui/SearchField.svelte';
  import { holdModal } from '../../ui/modal';

  // Every command that has a shortcut under the user's overrides, with its keys, in four groups over two
  // columns (Requests and Editing, Navigation and View); Go to tab 1 to 9 share one row while they keep
  // their default keys. The filter narrows the rows by name, accents and case aside. "Customize in
  // Settings…" opens the Settings window on its Shortcuts section.
  let { overrides = {}, onclose }: { overrides?: Overrides; onclose: () => void } = $props();

  type Group = 'requests' | 'editing' | 'navigation' | 'view';
  const TABS = ['tab-1', 'tab-2', 'tab-3', 'tab-4', 'tab-5', 'tab-6', 'tab-7', 'tab-8', 'tab-9'] as const;
  /** Each group's commands in display order; `tabs` stands for `TABS`. */
  const GROUPS = {
    requests: [
      'send',
      'cancel',
      'save',
      'new-request',
      'new-request-graphql',
      'new-request-websocket',
      'new-request-sse',
      'new-request-grpc',
      'new-request-mcp',
      'new-request-socketio',
      'new-request-mqtt',
      'new-request-soap',
      'duplicate',
      'copy-curl',
      'request-code',
      'save-example',
      'compare-previous',
      'run-collection',
      'load-test',
      'monitors',
      'api-design',
      'git-open',
      'template-save',
    ],
    editing: ['focus-url', 'undo', 'snippet-save-body', 'snippet-insert'],
    navigation: [
      'palette',
      'env-switch',
      'tabs',
      'close-tab',
      'open-window',
      'detach-tab',
      'open-beside',
      'collection-docs',
      'cookies-open',
      'import-open',
      'new-workspace',
      'open-folder',
      'open-workspaces',
      'extensions-open',
    ],
    view: [
      'toggle-sidebar',
      'toggle-orientation',
      'toggle-console',
      'toggle-inspector',
      'toggle-environments',
      'toggle-history',
      'toggle-assistant',
      'expand-all',
      'collapse-all',
      'theme-light',
      'theme-dark',
      'theme-system',
      'cheatsheet',
      'open-settings',
      'update-check',
      'edit-shortcuts',
    ],
  } as const satisfies Record<Group, readonly (CommandId | 'tabs')[]>;
  // Every command finds its group: a new one fails type checking until it is placed.
  type Placed = (typeof GROUPS)[Group][number] | (typeof TABS)[number];
  const _placed: [Exclude<CommandId, Placed>] extends [never] ? true : never = true;
  void _placed;
  const COLUMNS: readonly (readonly Group[])[] = [
    ['requests', 'editing'],
    ['navigation', 'view'],
  ];
  /** Commands the sheet names more briefly than the palette does. */
  const SHORT: ReadonlySet<CommandId> = new Set<CommandId>([
    'send',
    'cancel',
    'save',
    'duplicate',
    'copy-curl',
    'request-code',
    'focus-url',
    'undo',
    'palette',
    'toggle-sidebar',
    'toggle-orientation',
    'toggle-console',
    'cheatsheet',
    'open-settings',
    'update-check',
  ]);

  interface Row {
    /** Command ids the row stands for, space separated. */
    id: string;
    label: string;
    keys: { aria: string; text: string }[];
  }

  let filter = $state('');

  const effective = $derived(effectiveBindings(overrides));
  /** A binding's keys as the sheet shows them: spaced apart on macOS. */
  const keysText = (b: ShortcutBinding) => (isMac() ? bindingParts(b).join(' ') : bindingLabel(b));
  const label = (id: CommandId) => t(SHORT.has(id) ? `shortcuts-cmd-${id}` : `palette-cmd-${id}`);

  /** Tabs 1 to 9 each on Mod and its digit alone: one row says it all. */
  function tabsRow(): Row | null {
    const plain = TABS.every((id, i) => {
      const b = effective.get(id) ?? [];
      return b.length === 1 && b[0].mod_key && !b[0].ctrl && !b[0].alt && !b[0].shift && b[0].key === String(i + 1);
    });
    if (!plain) return null;
    const mods = bindingParts(effective.get('tab-1')![0]).slice(0, -1);
    const text = [...mods, '1…9'].join(isMac() ? ' ' : '+');
    const aria = TABS.map((id) => ariaKeyshortcuts(effective.get(id)![0])).join(' ');
    return { id: TABS.join(' '), label: t('shortcuts-cmd-tabs'), keys: [{ aria, text }] };
  }

  function rowsFor(id: CommandId): Row[] {
    const bindings = effective.get(id) ?? [];
    if (bindings.length === 0) return [];
    return [{ id, label: label(id), keys: bindings.map((b) => ({ aria: ariaKeyshortcuts(b), text: keysText(b) })) }];
  }

  function rowsOf(group: Group): Row[] {
    const ids: readonly (CommandId | 'tabs')[] = GROUPS[group];
    return ids.flatMap((id) => {
      if (id !== 'tabs') return rowsFor(id);
      const tabs = tabsRow();
      return tabs ? [tabs] : TABS.flatMap(rowsFor);
    });
  }

  const columns = $derived.by(() => {
    const needle = normalize(filter.trim());
    return COLUMNS.map((groups) =>
      groups
        .map((group) => ({ group, rows: rowsOf(group).filter((r) => !needle || normalize(r.label).includes(needle)) }))
        .filter((g) => g.rows.length > 0),
    ).filter((c) => c.length > 0);
  });
  /** The sheet's own keys in its head: the one with Mod when there is one. */
  const ownKeys = $derived.by(() => {
    const own = effective.get('cheatsheet') ?? [];
    return own.find((b) => b.mod_key) ?? own[0];
  });

  function modal(box: HTMLElement) {
    return holdModal(box.parentElement!, box, () => onclose());
  }

  async function customize() {
    onclose();
    try {
      await ipc.call('window_open_settings', { section: 'shortcuts' });
    } catch (e) {
      notify.error(errorInfo(e));
    }
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="dim-win layer" onclick={(e) => e.target === e.currentTarget && onclose()}>
  <div class="panel" role="dialog" aria-modal="true" aria-label={t('app-cheatsheet-title')} data-testid="cheatsheet" tabindex="-1" {@attach modal}>
    <header class="head">
      <h2>{t('app-cheatsheet-title')}</h2>
      <span class="filter"><SearchField bind:value={filter} icon={false} placeholderKey="shortcuts-filter" testid="cheatsheet-filter" /></span>
      {#if ownKeys}<span aria-keyshortcuts={ariaKeyshortcuts(ownKeys)}><Kbd>{keysText(ownKeys)}</Kbd></span>{/if}
    </header>
    <div class="body">
      {#if columns.length === 0}
        <Empty>{t('shortcuts-no-match')}</Empty>
      {:else}
        <div class="cols">
          {#each columns as column, c (c)}
            <div class="col">
              {#each column as g (g.group)}
                <section class="group" aria-labelledby="cheatsheet-{g.group}">
                  <h3 class="sec" id="cheatsheet-{g.group}">{t(`shortcuts-group-${g.group}`)}</h3>
                  <dl>
                    {#each g.rows as row (row.id)}
                      <div class="item" data-shortcut-id={row.id}>
                        <dt>{row.label}</dt>
                        <dd>
                          {#each row.keys as k, i (i)}<span aria-keyshortcuts={k.aria}><Kbd>{k.text}</Kbd></span>{/each}
                        </dd>
                      </div>
                    {/each}
                  </dl>
                </section>
              {/each}
            </div>
          {/each}
        </div>
      {/if}
    </div>
    <footer class="bar bot foot">
      <span>{t('shortcuts-sheet-note')}</span>
      <span class="sp"></span>
      <Button variant="link" size="sm" testid="cheatsheet-customize" onclick={customize}>{t('shortcuts-customize')}</Button>
    </footer>
  </div>
</div>

<style>
  .layer {
    position: fixed;
    z-index: var(--z-sheet);
  }
  .panel {
    position: absolute;
    top: calc(var(--s8) * 2.5);
    left: 50%;
    transform: translateX(-50%);
    display: flex;
    flex-direction: column;
    width: calc(var(--s8) * 23.75);
    max-width: calc(100% - var(--s8));
    max-height: calc(100% - var(--s8) * 3.5);
    overflow: hidden;
    border-radius: var(--r-card);
    background: var(--toast);
    backdrop-filter: saturate(180%) blur(var(--s5));
    -webkit-backdrop-filter: saturate(180%) blur(var(--s5));
    box-shadow: var(--sh-modal);
    color: var(--fg);
  }
  .head {
    flex: none;
    display: flex;
    align-items: center;
    gap: calc(var(--s1) * 2.5);
    padding: var(--s4) var(--s5);
    border-bottom: var(--hairline) solid var(--sep);
  }
  h2 {
    flex: 1;
    margin: 0;
    font-size: var(--fs-title);
    font-weight: var(--fw-semibold);
  }
  .filter {
    display: flex;
    width: calc(var(--s8) * 6.25);
  }
  .filter > :global(*) {
    flex: 1;
  }
  .body {
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
    padding: var(--s4) var(--s5) var(--s5);
  }
  .cols {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--s1) var(--s8);
  }
  .group + .group {
    margin-top: var(--s2);
  }
  h3 {
    margin: 0;
    padding-left: 0;
  }
  dl {
    margin: 0;
  }
  .item {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--s4);
    min-height: calc(var(--s1) * 7.5);
    padding: calc(var(--s1) * 1.25) 0;
  }
  dd {
    display: flex;
    gap: var(--s15);
    margin: 0;
  }
  .foot {
    flex: none;
    height: calc(var(--s1) * 9);
    padding: 0 var(--s5);
    font-size: var(--fs-note);
  }
</style>
