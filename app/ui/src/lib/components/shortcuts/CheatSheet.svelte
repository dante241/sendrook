<script lang="ts">
  import { COMMAND_IDS, type CommandId } from '../../commands';
  import { t } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import { normalize } from '../../palette-search';
  import { ariaKeyshortcuts, bindingLabel, effectiveBindings, type Overrides } from '../../shortcuts';
  import { notify } from '../../stores/notify';
  import Button from '../../ui/Button.svelte';
  import Empty from '../../ui/Empty.svelte';
  import Kbd from '../../ui/Kbd.svelte';
  import SearchField from '../../ui/SearchField.svelte';
  import { holdModal } from '../../ui/modal';

  // Every command that has a shortcut under the user's overrides, with its keys, grouped in two
  // columns; the filter narrows the rows by name, accents and case aside. "Customize in Settings…"
  // opens the Settings window on its Shortcuts section.
  let { overrides = {}, onclose }: { overrides?: Overrides; onclose: () => void } = $props();

  type Group = 'requests' | 'navigation' | 'view';
  const GROUPS: readonly Group[] = ['requests', 'navigation', 'view'];
  const GROUP_OF: Record<CommandId, Group> = {
    send: 'requests',
    cancel: 'requests',
    save: 'requests',
    'new-request': 'requests',
    duplicate: 'requests',
    'copy-curl': 'requests',
    'request-code': 'requests',
    'save-example': 'requests',
    'compare-previous': 'requests',
    undo: 'requests',
    'focus-url': 'navigation',
    palette: 'navigation',
    'env-switch': 'navigation',
    'close-tab': 'navigation',
    'tab-1': 'navigation',
    'tab-2': 'navigation',
    'tab-3': 'navigation',
    'tab-4': 'navigation',
    'tab-5': 'navigation',
    'tab-6': 'navigation',
    'tab-7': 'navigation',
    'tab-8': 'navigation',
    'tab-9': 'navigation',
    'open-window': 'navigation',
    'detach-tab': 'navigation',
    'open-beside': 'navigation',
    'collection-docs': 'navigation',
    'cookies-open': 'navigation',
    'import-open': 'navigation',
    'new-workspace': 'navigation',
    'open-folder': 'navigation',
    'open-workspaces': 'navigation',
    'toggle-sidebar': 'view',
    'toggle-inspector': 'view',
    'toggle-orientation': 'view',
    'toggle-console': 'view',
    'toggle-environments': 'view',
    'expand-all': 'view',
    'collapse-all': 'view',
    'theme-light': 'view',
    'theme-dark': 'view',
    'theme-system': 'view',
    cheatsheet: 'view',
    'open-settings': 'view',
    'edit-shortcuts': 'view',
  };

  let filter = $state('');

  const effective = $derived(effectiveBindings(overrides));
  const rows = $derived(
    COMMAND_IDS.flatMap((id) => {
      const bindings = effective.get(id) ?? [];
      return bindings.length > 0 ? [{ id, label: t(`palette-cmd-${id}`), bindings }] : [];
    }),
  );
  const groups = $derived.by(() => {
    const needle = normalize(filter.trim());
    const shown = needle ? rows.filter((r) => normalize(r.label).includes(needle)) : rows;
    return GROUPS.map((group) => ({ group, rows: shown.filter((r) => GROUP_OF[r.id] === group) })).filter((g) => g.rows.length > 0);
  });
  const ownKeys = $derived(effective.get('cheatsheet')?.[0]);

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
      <span class="filter"><SearchField bind:value={filter} placeholderKey="shortcuts-filter" testid="cheatsheet-filter" /></span>
      {#if ownKeys}<span aria-keyshortcuts={ariaKeyshortcuts(ownKeys)}><Kbd>{bindingLabel(ownKeys)}</Kbd></span>{/if}
    </header>
    <div class="body">
      {#if groups.length === 0}
        <Empty>{t('shortcuts-no-match')}</Empty>
      {:else}
        <div class="cols">
          {#each groups as g (g.group)}
            <section class="group" aria-labelledby="cheatsheet-{g.group}">
              <h3 class="sec" id="cheatsheet-{g.group}">{t(`shortcuts-group-${g.group}`)}</h3>
              <dl>
                {#each g.rows as row (row.id)}
                  <div class="item" data-shortcut-id={row.id}>
                    <dt>{row.label}</dt>
                    <dd>
                      {#each row.bindings as b, i (i)}<span aria-keyshortcuts={ariaKeyshortcuts(b)}><Kbd>{bindingLabel(b)}</Kbd></span>{/each}
                    </dd>
                  </div>
                {/each}
              </dl>
            </section>
          {/each}
        </div>
      {/if}
    </div>
    <footer class="bar bot foot">
      <span>{t('shortcuts-sheet-note')}</span>
      <span class="sp"></span>
      <Button variant="link" testid="cheatsheet-customize" onclick={customize}>{t('shortcuts-customize')}</Button>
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
    columns: 2;
    column-gap: var(--s8);
  }
  .group {
    break-inside: avoid;
    margin-bottom: var(--s2);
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
    height: var(--h-xl);
    padding: 0 var(--s5);
  }
</style>
