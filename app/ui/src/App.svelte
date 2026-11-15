<script lang="ts">
  import { onMount } from 'svelte';
  import { get } from 'svelte/store';
  import ConfirmDialog from './lib/components/common/ConfirmDialog.svelte';
  import Toasts from './lib/components/common/Toasts.svelte';
  import RequestEditor from './lib/components/editor/RequestEditor.svelte';
  import { commitEdits } from './lib/components/editor/pending';
  import SplitPane from './lib/components/layout/SplitPane.svelte';
  import StatusBar from './lib/components/layout/StatusBar.svelte';
  import SettingsScreen from './lib/components/settings/SettingsScreen.svelte';
  import CheatSheet from './lib/components/shortcuts/CheatSheet.svelte';
  import Sidebar from './lib/components/sidebar/Sidebar.svelte';
  import TabBar from './lib/components/tabs/TabBar.svelte';
  import ResponseViewer from './lib/components/viewer/ResponseViewer.svelte';
  import WorkspaceMenu from './lib/components/workspace/WorkspaceMenu.svelte';
  import { lang, t } from './lib/i18n';
  import { errorInfo, ipc } from './lib/ipc';
  import { bindShortcuts, comboLabel, SHORTCUTS, type ShortcutId } from './lib/shortcuts';
  import { layout } from './lib/stores/layout';
  import { responses } from './lib/stores/responses';
  import { settings } from './lib/stores/settings';
  import { tabs } from './lib/stores/tabs';
  import { toasts } from './lib/stores/toasts';
  import { workspace } from './lib/stores/workspace';

  const MONO = 'ui-monospace, "SF Mono", "Cascadia Code", "JetBrains Mono", Menlo, Consolas, monospace';

  let cheatsheet = $state(false);
  let settingsOpen = $state(false);

  const active = $derived($tabs.active);
  const newRequestCombo = comboLabel(SHORTCUTS.find((s) => s.id === 'new-request')!.combos[0]);

  /**
   * app_info → settings_get → reopen the most recent workspace (which restores its tabs). A
   * settings.json that did not load is reported; the app runs on defaults meanwhile.
   */
  async function boot() {
    try {
      const info = await ipc.call('app_info');
      const s = await settings.load(info.system_locale);
      if (info.settings_error) toasts.error(info.settings_error);
      if (s.recent_workspaces[0]) await workspace.open(s.recent_workspaces[0]);
    } catch (e) {
      toasts.error(errorInfo(e));
    }
  }

  async function newRequest() {
    const parent = workspace.parentFor(get(tabs).active);
    if (!parent) return;
    const id = await workspace.createItem(parent, 'Request', t('sidebar-request-new-name'), null);
    if (id) tabs.openPinned(id);
  }

  /** Runs `run` on the active tab; with no tab the key is left alone. */
  function withActive(run: (id: string) => unknown) {
    return () => {
      const id = get(tabs).active;
      if (!id) return false;
      run(id);
    };
  }

  const tabShortcuts = Object.fromEntries(
    [1, 2, 3, 4, 5, 6, 7, 8, 9].map((n) => [
      `tab-${n}`,
      () => {
        const tab = get(tabs).items[n - 1];
        if (!tab) return false;
        tabs.activate(tab.id);
      },
    ]),
  ) as Partial<Record<ShortcutId, () => unknown>>;

  onMount(() => {
    toasts.clear();
    const unbind = bindShortcuts({
      send: withActive(async (id) => {
        await commitEdits();
        await responses.send(id, id);
      }),
      save: withActive(async (id) => {
        await commitEdits();
        await workspace.saveRequest(id);
      }),
      'new-request': newRequest,
      'close-tab': withActive((id) => tabs.requestClose(id)),
      'focus-url': () => {
        const input = document.querySelector<HTMLInputElement>('[data-testid="url-input"]');
        if (!input) return false;
        input.focus();
        input.select();
      },
      cancel: () => {
        const id = get(tabs).active;
        if (!id || !responses.isSending(id)) return false;
        void responses.cancel(id);
      },
      cheatsheet: () => (cheatsheet = true),
      'toggle-orientation': () => layout.toggleOrientation(),
      'toggle-sidebar': () => layout.toggleSidebar(),
      ...tabShortcuts,
    });
    void boot();
    return unbind;
  });

  // Theme, editor font and zoom live on <html> so every region and CodeMirror inherit them.
  $effect(() => {
    const s = $settings;
    if (!s) return;
    const root = document.documentElement;
    root.style.setProperty('--editor-font', s.editor_font ? `"${s.editor_font}", ${MONO}` : MONO);
    root.style.setProperty('--editor-font-size', `${s.editor_font_size}px`);
    root.style.setProperty('--ui-zoom', String(s.ui_zoom_pct / 100));
    if (s.theme !== 'System') {
      root.dataset.theme = s.theme === 'Dark' ? 'dark' : 'light';
      return;
    }
    const dark = window.matchMedia('(prefers-color-scheme: dark)');
    const apply = () => (root.dataset.theme = dark.matches ? 'dark' : 'light');
    apply();
    dark.addEventListener('change', apply);
    return () => dark.removeEventListener('change', apply);
  });

  $effect(() => {
    document.documentElement.lang = $lang;
  });
</script>

<div class="app">
  <div class="main">
    {#if $layout.sidebar_visible}
      <aside data-testid="sidebar" aria-label={t('app-sidebar-label')} style:inline-size="{$layout.sidebar_px}px">
        <WorkspaceMenu />
        <Sidebar />
      </aside>
    {/if}
    <section class="work">
      <TabBar />
      <SplitPane
        orientation={$layout.orientation}
        ratio={$layout.split_ratio ?? 0.5}
        oncommit={(ratio) => layout.setSizes({ split_ratio: ratio })}
      >
        {#snippet first()}
          {#if active}
            {#key active}<RequestEditor id={active} />{/key}
          {:else}
            <p class="empty">{t('app-tabs-empty', { combo: newRequestCombo })}</p>
          {/if}
        {/snippet}
        {#snippet second()}
          {#if active}<ResponseViewer tabId={active} />{/if}
        {/snippet}
      </SplitPane>
    </section>
  </div>
  <StatusBar onsettings={() => (settingsOpen = true)} />
</div>

<Toasts />
<ConfirmDialog />
{#if cheatsheet}<CheatSheet onclose={() => (cheatsheet = false)} />{/if}
{#if settingsOpen}<SettingsScreen onclose={() => (settingsOpen = false)} />{/if}

<style>
  :global(:root) {
    --font-ui: system-ui, -apple-system, 'Segoe UI', 'Noto Sans', 'Noto Sans CJK SC', sans-serif;
    --radius-sm: 0.25rem;
    --radius: 0.375rem;
    --radius-lg: 0.625rem;
    --ease-out: cubic-bezier(0.22, 1, 0.36, 1);
    --z-modal: 30;
    --z-toast: 40;
    color-scheme: light;
    --bg: oklch(0.995 0.002 250);
    --surface: oklch(0.975 0.004 250);
    --surface-2: oklch(0.95 0.006 250);
    --border: oklch(0.9 0.007 250);
    --text: oklch(0.24 0.012 250);
    --text-muted: oklch(0.47 0.014 250);
    --accent: oklch(0.53 0.15 256);
    --accent-text: oklch(0.99 0 0);
    --danger: oklch(0.54 0.19 27);
    --selection: oklch(0.53 0.15 256 / 0.18);
    --backdrop: oklch(0.2 0.01 250 / 0.35);
    --shadow-lg: 0 0.75rem 2rem oklch(0.2 0.01 250 / 0.14), 0 0.125rem 0.375rem oklch(0.2 0.01 250 / 0.08);
  }
  :global(:root[data-theme='dark']) {
    color-scheme: dark;
    --bg: oklch(0.2 0.008 250);
    --surface: oklch(0.225 0.009 250);
    --surface-2: oklch(0.27 0.01 250);
    --border: oklch(0.33 0.012 250);
    --text: oklch(0.93 0.006 250);
    --text-muted: oklch(0.72 0.012 250);
    --accent: oklch(0.72 0.13 256);
    --accent-text: oklch(0.18 0.01 250);
    --danger: oklch(0.7 0.16 27);
    --selection: oklch(0.72 0.13 256 / 0.25);
    --backdrop: oklch(0.1 0.01 250 / 0.55);
    --shadow-lg: 0 0.75rem 2rem oklch(0 0 0 / 0.45), 0 0.125rem 0.375rem oklch(0 0 0 / 0.3);
  }
  /* Zoom scales the rem-based UI; the editor keeps its own px size. */
  :global(html) {
    font-size: calc(var(--ui-zoom, 1) * 100%);
  }
  :global(body) {
    margin: 0;
    background: var(--bg);
    color: var(--text);
    font-family: var(--font-ui);
    font-size: 0.875rem;
    line-height: 1.45;
    -webkit-font-smoothing: antialiased;
  }
  :global(button),
  :global(input),
  :global(select),
  :global(textarea) {
    font: inherit;
    color: inherit;
  }
  :global(button) {
    padding: 0.3125rem 0.75rem;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg);
    cursor: pointer;
    transition: background-color 150ms var(--ease-out), border-color 150ms var(--ease-out);
  }
  :global(button:hover) {
    background: var(--surface-2);
  }
  :global(button:disabled) {
    opacity: 0.5;
    cursor: default;
  }
  :global(button.primary) {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--accent-text);
  }
  :global(button.primary:hover) {
    background: color-mix(in oklch, var(--accent), var(--text) 12%);
  }
  :global(button.link) {
    border-color: transparent;
    background: transparent;
    color: var(--accent);
    padding-inline: 0.5rem;
  }
  :global(button.icon) {
    display: inline-grid;
    place-items: center;
    inline-size: 1.75rem;
    block-size: 1.75rem;
    padding: 0;
    border-color: transparent;
    background: transparent;
    color: var(--text-muted);
  }
  :global(button.icon:hover) {
    background: var(--surface-2);
    color: var(--text);
  }
  :global(button.icon svg) {
    inline-size: 1rem;
    block-size: 1rem;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.5;
    stroke-linecap: round;
  }
  :global(input:not([type='checkbox'], [type='radio'])),
  :global(select),
  :global(textarea) {
    padding: 0.3125rem 0.5rem;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg);
  }
  :global(:focus-visible) {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
  @media (prefers-reduced-motion: reduce) {
    :global(*) {
      transition: none !important;
    }
  }

  .app {
    display: grid;
    grid-template-rows: minmax(0, 1fr) auto;
    block-size: 100vh;
  }
  .main {
    display: flex;
    min-block-size: 0;
  }
  aside {
    display: flex;
    flex-direction: column;
    flex-shrink: 0;
    min-inline-size: 12rem;
    max-inline-size: 50vw;
    background: var(--surface);
    border-inline-end: 1px solid var(--border);
  }
  .work {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-inline-size: 0;
  }
  .empty {
    margin: auto;
    padding: 2rem;
    max-inline-size: 40ch;
    text-align: center;
    color: var(--text-muted);
  }
</style>
