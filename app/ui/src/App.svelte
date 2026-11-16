<script lang="ts">
  import { onMount, tick } from 'svelte';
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
  import type { Appearance, Platform } from './lib/bindings';
  import { lang, t } from './lib/i18n';
  import { errorInfo, ipc } from './lib/ipc';
  import { bindShortcuts, comboLabel, SHORTCUTS, type ShortcutId } from './lib/shortcuts';
  import { layout } from './lib/stores/layout';
  import { responses } from './lib/stores/responses';
  import { settings } from './lib/stores/settings';
  import { tabs } from './lib/stores/tabs';
  import { toasts } from './lib/stores/toasts';
  import { workspace } from './lib/stores/workspace';
  import { APPEARANCE_CHANGED, applyAppearance, applyPlatform, revealWindow } from './lib/styles/appearance';

  /** Set from `app_info`; macOS gets the overlay titlebar the traffic lights sit in. */
  let platform = $state<Platform | undefined>();

  let cheatsheet = $state(false);
  let settingsOpen = $state(false);

  /**
   * Last system appearance (macOS accent and focus ring), applied again on every theme change: the
   * focus ring falls back to the theme accent when the system one lacks contrast on that theme's surface.
   */
  let look: Appearance | null = null;

  function applyLook(next: Appearance | null) {
    look = next;
    applyAppearance(document.documentElement, look);
  }

  function applyTheme(theme: 'dark' | 'light') {
    document.documentElement.dataset.theme = theme;
    applyAppearance(document.documentElement, look);
  }

  const active = $derived($tabs.active);
  const newRequestCombo = comboLabel(SHORTCUTS.find((s) => s.id === 'new-request')!.combos[0]);

  /**
   * app_info → settings_get (theme) → platform class → system accent → show the hidden window after
   * one frame → reopen the most recent workspace (which restores its tabs). A settings.json that did
   * not load is reported; the app runs on defaults (theme following the system) meanwhile.
   */
  async function boot() {
    const root = document.documentElement;
    let recent: string | undefined;
    try {
      const info = await ipc.call('app_info');
      try {
        recent = (await settings.load(info.system_locale)).recent_workspaces[0];
      } catch (e) {
        toasts.error(errorInfo(e));
      }
      if (info.settings_error) toasts.error(info.settings_error);
      platform = info.platform;
      applyPlatform(root, info.platform);
      applyLook(info.appearance ?? null);
    } catch (e) {
      toasts.error(errorInfo(e));
    }
    await tick();
    void revealWindow();
    if (!recent) return;
    try {
      await workspace.open(recent);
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
    let unlisten: (() => void) | undefined;
    let destroyed = false;
    void ipc
      .listen<Appearance>(APPEARANCE_CHANGED, applyLook)
      .then((stop) => (destroyed ? stop() : (unlisten = stop)));
    void boot();
    return () => {
      destroyed = true;
      unlisten?.();
      unbind();
    };
  });

  // Theme, editor font and zoom live on <html> so every region and CodeMirror inherit them. Until the
  // settings load, or when they fail to, the theme is the default: following the system.
  $effect(() => {
    const s = $settings;
    const root = document.documentElement;
    if (s) {
      root.style.setProperty('--editor-font', s.editor_font ? `"${s.editor_font}", var(--font-mono)` : 'var(--font-mono)');
      root.style.setProperty('--editor-font-size', `${s.editor_font_size}px`);
      root.style.setProperty('--ui-zoom', String(s.ui_zoom_pct / 100));
    }
    const theme = s?.theme ?? 'System';
    if (theme !== 'System') {
      applyTheme(theme === 'Dark' ? 'dark' : 'light');
      return;
    }
    const dark = window.matchMedia('(prefers-color-scheme: dark)');
    const apply = () => applyTheme(dark.matches ? 'dark' : 'light');
    apply();
    dark.addEventListener('change', apply);
    return () => dark.removeEventListener('change', apply);
  });

  $effect(() => {
    document.documentElement.lang = $lang;
  });
</script>

<div class="app" data-testid="app-chrome">
  {#if platform === 'macos'}
    <!-- Window title area: drags the window, double-click zooms; holds no controls. -->
    <div class="titlebar" data-testid="titlebar" data-tauri-drag-region></div>
  {/if}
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
  /* Shared control styles; base.css holds the page-wide rules (body, selection, focus ring, motion). */
  :global(button),
  :global(input),
  :global(select),
  :global(textarea) {
    font: inherit;
    color: inherit;
  }
  :global(button) {
    padding: var(--space-2) var(--space-5);
    border: var(--border-width) solid var(--color-border);
    border-radius: var(--radius-md);
    background: var(--color-bg);
    transition:
      background-color var(--duration-fast) var(--ease-out),
      border-color var(--duration-fast) var(--ease-out);
  }
  :global(button:hover) {
    background: var(--color-surface-2);
  }
  :global(button:disabled) {
    opacity: 0.5;
  }
  :global(button.primary) {
    background: var(--color-accent);
    border-color: var(--color-accent);
    color: var(--color-accent-text);
  }
  :global(button.primary:hover) {
    background: color-mix(in oklch, var(--color-accent), var(--color-text) 12%);
  }
  :global(button.link) {
    border-color: transparent;
    background: transparent;
    color: var(--color-link);
    padding-inline: var(--space-4);
  }
  :global(button.icon) {
    display: inline-grid;
    place-items: center;
    inline-size: var(--size-control);
    block-size: var(--size-control);
    padding: 0;
    border-color: transparent;
    background: transparent;
    color: var(--color-text-muted);
  }
  :global(button.icon:hover) {
    background: var(--color-surface-2);
    color: var(--color-text);
  }
  :global(button.icon svg) {
    inline-size: var(--space-6);
    block-size: var(--space-6);
    fill: none;
    stroke: currentColor;
    stroke-width: 1.5;
    stroke-linecap: round;
  }
  :global(input:not([type='checkbox'], [type='radio'])),
  :global(select),
  :global(textarea) {
    padding: var(--space-2) var(--space-4);
    border: var(--border-width) solid var(--color-border);
    border-radius: var(--radius-md);
    background: var(--color-bg);
  }

  /* On macOS the window is transparent: app background and sidebar let the native material through. */
  .app {
    display: flex;
    flex-direction: column;
    block-size: 100vh;
    background: var(--color-app-bg);
  }
  /* Overlay title area: the traffic lights sit in the inset, centred on its height. */
  .titlebar {
    block-size: var(--titlebar-height);
    flex-shrink: 0;
    padding-inline-start: var(--traffic-light-inset);
  }
  .main {
    display: flex;
    flex: 1;
    min-block-size: 0;
  }
  aside {
    display: flex;
    flex-direction: column;
    flex-shrink: 0;
    min-inline-size: calc(var(--space-8) * 6);
    max-inline-size: 50vw;
    background: var(--color-sidebar);
    border-inline-end: var(--border-width) solid var(--color-border);
  }
  .work {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-inline-size: 0;
    background: var(--color-surface);
  }
  .empty {
    margin: auto;
    padding: var(--space-8);
    max-inline-size: calc(var(--space-8) * 12);
    text-align: center;
    color: var(--color-text-muted);
  }
</style>
