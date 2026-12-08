<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { get } from 'svelte/store';
  import ConfirmDialog from './lib/components/common/ConfirmDialog.svelte';
  import EmptyState from './lib/components/common/EmptyState.svelte';
  import Toasts from './lib/components/common/Toasts.svelte';
  import ConsolePanel from './lib/components/console/ConsolePanel.svelte';
  import CookiesDialog from './lib/components/cookies/CookiesDialog.svelte';
  import ImportDialog from './lib/components/import/ImportDialog.svelte';
  import CodeSnippetDialog from './lib/components/export/CodeSnippetDialog.svelte';
  import CollectionDocs from './lib/components/docs/CollectionDocs.svelte';
  import Modal from './lib/components/common/Modal.svelte';
  import EnvSwitchDialog from './lib/components/env/EnvSwitchDialog.svelte';
  import EnvSelector from './lib/components/env/EnvSelector.svelte';
  import ManageEnvironments from './lib/components/env/ManageEnvironments.svelte';
  import RequestEditor from './lib/components/editor/RequestEditor.svelte';
  import { commitEdits } from './lib/components/editor/pending';
  import SaveExampleDialog from './lib/components/examples/SaveExampleDialog.svelte';
  import SplitPane from './lib/components/layout/SplitPane.svelte';
  import StatusBar from './lib/components/layout/StatusBar.svelte';
  import CommandPalette from './lib/components/palette/CommandPalette.svelte';
  import PromptVariablesDialog from './lib/components/prompt/PromptVariablesDialog.svelte';
  import SettingsScreen from './lib/components/settings/SettingsScreen.svelte';
  import CheatSheet from './lib/components/shortcuts/CheatSheet.svelte';
  import ShortcutEditor from './lib/components/shortcuts/ShortcutEditor.svelte';
  import Sidebar from './lib/components/sidebar/Sidebar.svelte';
  import TabBar from './lib/components/tabs/TabBar.svelte';
  import ResponseViewer from './lib/components/viewer/ResponseViewer.svelte';
  import WorkspaceMenu from './lib/components/workspace/WorkspaceMenu.svelte';
  import type { Appearance, Pane, ParentRef, Platform, Theme } from './lib/bindings';
  import { defineCommands, type Availability, type CommandId } from './lib/commands';
  import { lang, t } from './lib/i18n';
  import { errorInfo, ipc } from './lib/ipc';
  import { flattenRequests } from './lib/palette-search';
  import { bindingLabel, bindShortcuts, effectiveBindings, type Overrides } from './lib/shortcuts';
  import { console as consolePanel } from './lib/stores/console';
  import { env } from './lib/stores/env';
  import { clampRatio, layout, MAX_RATIO, MIN_RATIO } from './lib/stores/layout';
  import { responses } from './lib/stores/responses';
  import { settings, type UserSettings } from './lib/stores/settings';
  import { tabs } from './lib/stores/tabs';
  import { toasts } from './lib/stores/toasts';
  import { findNode, workspace } from './lib/stores/workspace';
  import { APPEARANCE_CHANGED, applyAppearance, applyPlatform, revealWindow } from './lib/styles/appearance';
  import { adoptTransfer, bootstrapWindow, detachTab, openInNewWindow } from './lib/windows';

  /** Label of the first window; only it reopens the most recent workspace. */
  const MAIN_WINDOW = 'main';

  /** Set from `app_info`; macOS gets the overlay titlebar the traffic lights sit in. */
  let platform = $state<Platform | undefined>();

  let cheatsheet = $state(false);
  let settingsOpen = $state(false);
  let paletteOpen = $state(false);
  let shortcutsOpen = $state(false);
  let envSwitchOpen = $state(false);
  let envManageOpen = $state(false);
  let cookiesOpen = $state(false);
  /** Where the open Import dialog puts what it imports: the workspace (palette) or a sidebar row. */
  let importInto = $state<ParentRef | null>(null);
  /** Request shown in the code snippet dialog. */
  let snippetOf = $state<string | null>(null);
  /** Collection whose docs are shown. */
  let docsOf = $state<string | null>(null);
  /** The response being saved as an example. */
  let saving = $state<{ requestId: string; snapshotId: string; status: number; reason: string } | null>(null);
  /** Per tab id: the view id of the saved example it shows instead of its own response. */
  let examples = $state<Record<string, string>>({});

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

  /** First binding of New request, as the empty tab area names it; none when the user removed it. */
  const newRequestBinding = $derived(effectiveBindings($settings?.shortcuts ?? {}).get('new-request')?.[0]);
  const overrides = (): Overrides => get(settings)?.shortcuts ?? {};

  // ---------------------------------------------------------------- panes

  const requestSplit = layout.requestSplitRatio;
  /** Two requests side by side: the secondary tab exists and differs from the active one. */
  const split = $derived($tabs.active !== null && $tabs.secondary !== null && $tabs.secondary !== $tabs.active);
  const panes = $derived<{ pane: Pane; tab: string }[]>(
    $tabs.active === null
      ? []
      : split
        ? [
            { pane: 'primary', tab: $tabs.active },
            { pane: 'secondary', tab: $tabs.secondary! },
          ]
        : [{ pane: 'primary', tab: $tabs.active }],
  );
  const focusedPane = $derived<Pane>(split ? $tabs.focusedPane : 'primary');
  const paneEls: Partial<Record<Pane, HTMLElement>> = $state({});
  let panesEl = $state<HTMLElement>();

  /** Live share of the primary pane while the splitter is dragged or moved with keys. */
  let moving = $state<number | null>(null);
  let dragging = false;
  const share = $derived(moving ?? $requestSplit);

  function requestOf(tab: string): string {
    return $tabs.items.find((t) => t.id === tab)?.requestId ?? '';
  }

  function nameOf(requestId: string): string {
    return findNode($workspace.tree, requestId)?.name ?? '';
  }

  /** The tab and request of the focused pane (the active tab unless the secondary pane has focus). */
  function focused(): { tab: string; requestId: string; pane: Pane } | null {
    const s = get(tabs);
    const pane: Pane = s.focusedPane === 'secondary' && s.secondary && s.secondary !== s.active ? 'secondary' : 'primary';
    const tab = s.items.find((t) => t.id === (pane === 'secondary' ? s.secondary : s.active));
    return tab ? { tab: tab.id, requestId: tab.requestId, pane } : null;
  }

  function onPaneFocus(pane: Pane) {
    if (get(tabs).focusedPane !== pane) tabs.focusPane(pane);
  }

  /** Moves focus into `pane`: its URL bar, else the pane itself. */
  async function focusPane(pane: Pane) {
    tabs.focusPane(pane);
    await tick();
    const el = paneEls[pane];
    (el?.querySelector<HTMLElement>('[data-testid="url-input"]') ?? el)?.focus();
  }

  /** Shows tab `tab` beside the active one; a tab already shown in a pane just gets the focus. */
  function openBeside(tab: string) {
    const s = get(tabs);
    if (tab === s.active) return void focusPane('primary');
    if (tab === s.secondary) return void focusPane('secondary');
    tabs.setSecondary(tab);
    void focusPane('secondary');
  }

  /** Opens request `requestId` beside the active one, keeping the active tab in the primary pane. */
  function openRequestBeside(requestId: string) {
    const s = get(tabs);
    const existing = s.items.find((t) => t.requestId === requestId);
    if (existing) return openBeside(existing.id);
    const tab = tabs.openPinned(requestId);
    if (s.active) tabs.activate(s.active);
    openBeside(tab);
  }

  /** Shows request `requestId`: focuses its pane when it is shown in one, else makes its tab active. */
  function showRequest(requestId: string) {
    const s = get(tabs);
    const shown = s.items.find((t) => t.requestId === requestId);
    if (shown && shown.id === s.secondary && split) return void focusPane('secondary');
    tabs.openPinned(requestId);
  }

  function activateTab(tab: string) {
    const s = get(tabs);
    if (tab === s.secondary && split) return void focusPane('secondary');
    tabs.activate(tab);
  }

  // A pane closed while it held the focus (its tab closed, its request deleted): focus the one left.
  let wasSplit = false;
  $effect(() => {
    const now = split;
    if (wasSplit && !now) {
      void tick().then(() => {
        const at = document.activeElement;
        if (!at || at === document.body) void focusPane('primary');
      });
    }
    wasSplit = now;
  });

  function splitRatioAt(e: PointerEvent): number | null {
    const box = panesEl?.getBoundingClientRect();
    if (!box?.width) return null;
    return clampRatio((e.clientX - box.left) / box.width);
  }

  function splitDown(e: PointerEvent) {
    if (e.button !== 0) return;
    e.preventDefault();
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    dragging = true;
    moving = share;
  }

  function splitMove(e: PointerEvent) {
    if (dragging) moving = splitRatioAt(e) ?? moving;
  }

  function commitSplit() {
    const next = moving;
    dragging = false;
    if (next === null) return;
    void layout.setRequestSplit(next);
    moving = null;
  }

  function splitUp(e: PointerEvent) {
    if (!dragging) return;
    moving = splitRatioAt(e) ?? moving;
    commitSplit();
  }

  /** Keys move the splitter; the ratio is saved once when the key is released. */
  function splitKey(e: KeyboardEvent) {
    const step = e.shiftKey ? 0.1 : 0.02;
    const next: Record<string, number> = {
      ArrowLeft: share - step,
      ArrowRight: share + step,
      Home: MIN_RATIO,
      End: MAX_RATIO,
    };
    if (!(e.key in next)) return;
    e.preventDefault();
    moving = clampRatio(next[e.key]);
  }

  // ---------------------------------------------------------------- examples

  /** Shows saved example `exampleId` in tab `tab`'s response area. */
  async function openExample(tab: string, exampleId: string) {
    try {
      const view = await responses.openExample(exampleId);
      const previous = examples[tab];
      examples = { ...examples, [tab]: view };
      if (previous) void responses.close(previous);
    } catch (e) {
      toasts.error(errorInfo(e));
    }
  }

  /** Back to tab `tab`'s own response, freeing the example view it showed. */
  function dropExample(tab: string) {
    const view = examples[tab];
    if (!view) return;
    const { [tab]: _gone, ...rest } = examples;
    examples = rest;
    void responses.close(view);
  }

  // Example views of closed tabs are freed.
  $effect(() => {
    const open = new Set($tabs.items.map((t) => t.id));
    for (const tab of Object.keys(examples)) if (!open.has(tab)) dropExample(tab);
  });

  function saveExampleOf(tab: string, requestId: string) {
    const shown = get(responses)[examples[tab] ?? tab];
    if (shown?.state !== 'completed') return;
    const { snapshot_id, status, reason } = shown.view;
    saving = { requestId, snapshotId: snapshot_id, status, reason };
  }

  // ---------------------------------------------------------------- commands

  /** Collection holding `id` (or `id` itself when it is a collection). */
  function collectionOf(id: string): string | null {
    const tree = get(workspace).tree;
    return tree?.nodes.find((c) => findNode({ ...tree, nodes: [c] }, id) !== null)?.id ?? null;
  }

  /** Settles once this window's workspace (if any) is open; a Mod+N pressed while it opens waits for it. */
  let opening: Promise<unknown> = Promise.resolve();

  async function newRequest() {
    await opening;
    const parent = workspace.parentFor(focused()?.requestId ?? null);
    if (!parent) return;
    const id = await workspace.createItem(parent, 'Request', t('sidebar-request-new-name'), null);
    if (id) tabs.openPinned(id);
  }

  // Settings changes show at once and `settings.update` queues and reports its own saves, so these
  // handlers don't wait for the save: a quick second Mod+B / theme pick must not be dropped as running.
  function setTheme(theme: Theme) {
    void settings.update((s) => ({ ...s, theme }));
  }

  const ON: Availability = { enabled: true };
  const NO_TAB: Availability = { enabled: false, reasonKey: 'app-cmd-no-tab' };
  const withTab = () => (focused() ? ON : NO_TAB);
  const NO_WORKSPACE: Availability = { enabled: false, reasonKey: 'app-cmd-no-workspace' };
  /** Moving a tab to another window waits for its send to finish. */
  const movable = (): Availability => {
    const f = focused();
    if (!f) return NO_TAB;
    return responses.isSending(f.tab) ? { enabled: false, reasonKey: 'app-cmd-sending' } : ON;
  };
  const comparable = (): Availability => {
    const f = focused();
    if (!f) return NO_TAB;
    const shown = get(responses)[examples[f.tab] ?? f.tab];
    return shown?.state === 'completed' && shown.view.previous_snapshot_id
      ? ON
      : { enabled: false, reasonKey: 'app-cmd-no-previous' };
  };

  /** Tab `n` of the bar; 9 is the last one. */
  const nth = (n: number) => {
    const items = get(tabs).items;
    return n === 9 ? items.at(-1) : items[n - 1];
  };
  const tabCommands = Object.fromEntries(
    [1, 2, 3, 4, 5, 6, 7, 8, 9].map((n) => [
      `tab-${n}`,
      { run: () => activateTab(nth(n)!.id), available: () => (nth(n) ? ON : NO_TAB) },
    ]),
  );

  /** Another open tab to show beside the active one: its left neighbour, else its right one. */
  function neighbour(): string | null {
    const s = get(tabs);
    const at = s.items.findIndex((t) => t.id === s.active);
    return (s.items[at - 1] ?? s.items[at + 1])?.id ?? null;
  }

  /** Sends `requestId` in `tab` with its pending edits; an example shown there gives way to the response. */
  async function sendTab(tab: string, requestId: string) {
    await commitEdits();
    dropExample(tab);
    await responses.send(tab, requestId);
  }

  defineCommands({
    send: {
      available: withTab,
      run: async () => {
        const f = focused();
        if (f) await sendTab(f.tab, f.requestId);
      },
    },
    save: {
      available: withTab,
      run: async () => {
        const f = focused();
        if (!f) return;
        await commitEdits();
        await workspace.saveRequest(f.requestId);
      },
    },
    'new-request': { run: newRequest },
    'close-tab': { available: withTab, run: () => tabs.requestClose(focused()!.tab) },
    'focus-url': {
      available: withTab,
      run: () => {
        const f = focused();
        const input = (f && paneEls[f.pane])?.querySelector<HTMLInputElement>('[data-testid="url-input"]');
        input?.focus();
        input?.select();
      },
    },
    cancel: {
      available: () => {
        const f = focused();
        return f && responses.isSending(f.tab) ? ON : { enabled: false };
      },
      run: () => responses.cancel(focused()!.tab),
    },
    cheatsheet: { run: () => void (cheatsheet = true) },
    'toggle-orientation': { run: () => void layout.toggleOrientation() },
    'toggle-sidebar': { run: () => void layout.toggleSidebar() },
    ...tabCommands,
    palette: { run: () => void (paletteOpen = true) },
    'theme-light': { run: () => setTheme('Light') },
    'theme-dark': { run: () => setTheme('Dark') },
    'theme-system': { run: () => setTheme('System') },
    'open-settings': { run: () => void (settingsOpen = true) },
    'edit-shortcuts': { run: () => void (shortcutsOpen = true) },
    'toggle-console': { run: () => (consolePanel.isOpen ? consolePanel.close() : consolePanel.open()) },
    'open-window': {
      available: movable,
      run: () => openInNewWindow({ type: 'request', request_id: focused()!.requestId }),
    },
    'detach-tab': { available: movable, run: () => detachTab(focused()!.tab) },
    'open-beside': {
      available: () => (neighbour() ? ON : { enabled: false, reasonKey: 'app-cmd-no-split' }),
      run: () => openBeside(neighbour()!),
    },
    'collection-docs': {
      available: () => (focused() ? ON : NO_TAB),
      run: () => void (docsOf = collectionOf(focused()!.requestId)),
    },
    'compare-previous': {
      available: comparable,
      run: () => {
        const f = focused();
        const select = (f && paneEls[f.pane])?.querySelector<HTMLSelectElement>('[data-testid="resp-compare"]');
        if (!select) return;
        select.value = 'previous';
        select.dispatchEvent(new Event('change', { bubbles: true }));
      },
    },
    'env-switch': {
      available: () => (get(workspace).tree ? ON : NO_WORKSPACE),
      run: () => void (envSwitchOpen = true),
    },
    'cookies-open': {
      available: () => (get(workspace).tree ? ON : NO_WORKSPACE),
      run: () => void (cookiesOpen = true),
    },
    'import-open': {
      available: () => (get(workspace).tree ? ON : NO_WORKSPACE),
      run: () => void (importInto = 'Workspace'),
    },
    'request-code': {
      available: withTab,
      run: () => void (snippetOf = focused()!.requestId),
    },
  } satisfies Partial<Record<CommandId, unknown>>);

  // ---------------------------------------------------------------- boot

  /**
   * The window's bootstrap opens its workspace at once: the one the window was opened onto, else (main
   * window only) the most recent one. Alongside: app_info → settings_get (theme) → platform class →
   * system accent → show the hidden window after one frame. A settings.json that did not load is
   * reported; the app runs on defaults (theme following the system) meanwhile.
   */
  async function boot() {
    const root = document.documentElement;
    opening = bootstrapWindow()
      .then(async (bootstrap) => {
        const recent = bootstrap.settings.settings.recent_workspaces[0];
        const path = bootstrap.workspace ?? (bootstrap.label === MAIN_WINDOW ? recent : undefined);
        if (path) await workspace.open(path);
        await adoptTransfer(bootstrap);
      })
      .catch((e) => toasts.error(errorInfo(e)));
    try {
      const info = await ipc.call('app_info');
      try {
        await settings.load(info.system_locale);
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
    if (destroyed) return; // unmounted while booting: this App no longer owns the window
    void revealWindow();
    await opening;
  }

  let destroyed = false;

  onMount(() => {
    toasts.clear();
    const unbind = bindShortcuts(overrides);
    let unlisten: (() => void) | undefined;
    void ipc
      .listen<Appearance>(APPEARANCE_CHANGED, applyLook)
      .then((stop) => (destroyed ? stop() : (unlisten = stop)));
    void boot();
    return () => {
      destroyed = true;
      unlisten?.();
      unbind();
      // The window's console view and workspace go with it: its tab saving must not outlive this App
      // (a later mount would otherwise see these tabs saved over its own local state), nor its filter.
      consolePanel.close();
      consolePanel.setFilter({ query: '', outcome: null, level: null });
      workspace.reset();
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

  /** Root of the open workspace; its environments are read again whenever it changes. */
  const workspaceRoot = $derived($workspace.tree?.root ?? null);
  $effect(() => {
    if (workspaceRoot) void env.load();
  });

  const paletteRequests = $derived($workspace.tree ? $workspace.tree.nodes.flatMap((n) => flattenRequests(n)) : []);
  const paletteTabs = $derived($tabs.items.map((tab) => ({ id: tab.id, label: nameOf(tab.requestId) })));
  const unsaved = $derived(new Set($tabs.items.filter((tab) => tab.dirty).map((tab) => tab.requestId)));

  /** A palette choice: an open tab (by tab id) or a request (by request id). */
  function openFromPalette(id: string) {
    if (get(tabs).items.some((tab) => tab.id === id)) activateTab(id);
    else showRequest(id);
  }
</script>

{#snippet requestPane(pane: Pane, tab: string)}
  {@const requestId = requestOf(tab)}
  <section
    class="request-pane"
    class:sized={split && pane === 'primary'}
    data-testid="request-pane"
    data-pane={pane}
    data-request-id={requestId}
    data-focused={(split && focusedPane === pane) || undefined}
    aria-label={t('app-request-pane', { name: nameOf(requestId) })}
    tabindex="-1"
    style:inline-size={split && pane === 'primary' ? `${share * 100}%` : undefined}
    bind:this={paneEls[pane]}
    onfocusin={() => onPaneFocus(pane)}
  >
    <SplitPane
      orientation={$layout.orientation}
      ratio={$layout.split_ratio ?? 0.5}
      oncommit={(ratio) => layout.setSizes({ split_ratio: ratio })}
    >
      {#snippet first()}
        {#key requestId}
          <RequestEditor
            id={requestId}
            sending={$responses[tab]?.state === 'sending'}
            onsend={() => sendTab(tab, requestId)}
            oncancel={() => responses.cancel(tab)}
            onopenexample={(example) => openExample(tab, example)}
          />
        {/key}
      {/snippet}
      {#snippet second()}
        <ResponseViewer tabId={examples[tab] ?? tab} {requestId} onsaveexample={() => saveExampleOf(tab, requestId)} />
      {/snippet}
    </SplitPane>
  </section>
{/snippet}

<div class="app" data-testid="app-chrome">
  {#if platform === 'macos'}
    <!-- Window title area: drags the window, double-click zooms; holds no controls. -->
    <div class="titlebar" data-testid="titlebar" data-tauri-drag-region></div>
  {/if}
  <div class="main">
    {#if $layout.sidebar_visible}
      <aside data-testid="sidebar" aria-label={t('app-sidebar-label')} style:inline-size="{$layout.sidebar_px}px">
        <WorkspaceMenu />
        <Sidebar
          onopenbeside={openRequestBeside}
          onopenwindow={(id) => openInNewWindow({ type: 'request', request_id: id })}
          oncollectiondocs={(id) => (docsOf = id)}
          onimport={(parent) => (importInto = parent)}
          oncopysnippet={(id) => (snippetOf = id)}
        />
      </aside>
    {/if}
    <section class="work">
      {#if $workspace.tree}
        <div class="workspace-toolbar" data-testid="workspace-toolbar">
          <EnvSelector onmanage={() => (envManageOpen = true)} />
        </div>
      {/if}
      <TabBar onopenbeside={openBeside} />
      <div class="panes" bind:this={panesEl}>
        {#each panes as { pane, tab }, i (pane)}
          {#if i > 0}
            <!-- The WAI-ARIA window splitter between the two request panes; saved once on release. -->
            <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
            <div
              class="request-split"
              class:dragging={moving !== null}
              data-testid="request-split"
              role="separator"
              tabindex="0"
              aria-orientation="vertical"
              aria-valuemin={MIN_RATIO * 100}
              aria-valuemax={MAX_RATIO * 100}
              aria-valuenow={Math.round(share * 100)}
              aria-label={t('app-request-split-label')}
              onpointerdown={splitDown}
              onpointermove={splitMove}
              onpointerup={splitUp}
              onpointercancel={() => ((dragging = false), (moving = null))}
              onkeydown={splitKey}
              onkeyup={commitSplit}
            ></div>
          {/if}
          {@render requestPane(pane, tab)}
        {:else}
          <!-- No tab: the request/response split stays (its layout commands still apply) around the hint. -->
          <SplitPane
            orientation={$layout.orientation}
            ratio={$layout.split_ratio ?? 0.5}
            oncommit={(ratio) => layout.setSizes({ split_ratio: ratio })}
          >
            {#snippet first()}
              {#if newRequestBinding}
                <EmptyState data-testid="app-tabs-empty" message={t('app-tabs-empty', { combo: bindingLabel(newRequestBinding) })} />
              {/if}
            {/snippet}
            {#snippet second()}{/snippet}
          </SplitPane>
        {/each}
      </div>
      {#if $consolePanel.open}<ConsolePanel onclose={() => consolePanel.close()} />{/if}
    </section>
  </div>
  <div class="bottom">
    <StatusBar onsettings={() => (settingsOpen = true)} />
    <button
      type="button"
      class="console-toggle"
      data-testid="console-toggle"
      aria-controls="console-panel"
      aria-expanded={$consolePanel.open}
      onclick={() => (consolePanel.isOpen ? consolePanel.close() : void consolePanel.open())}
    >
      {t('app-console-toggle')}
    </button>
  </div>
</div>

<Toasts />
<ConfirmDialog />
<PromptVariablesDialog />
<CommandPalette
  open={paletteOpen}
  requests={paletteRequests}
  tabs={paletteTabs}
  onopenrequest={openFromPalette}
  onclose={() => (paletteOpen = false)}
/>
{#if cheatsheet}<CheatSheet overrides={$settings?.shortcuts ?? {}} onclose={() => (cheatsheet = false)} />{/if}
{#if settingsOpen}<SettingsScreen onclose={() => (settingsOpen = false)} />{/if}
{#if envSwitchOpen}<EnvSwitchDialog onclose={() => (envSwitchOpen = false)} />{/if}
{#if envManageOpen}<ManageEnvironments onclose={() => (envManageOpen = false)} />{/if}
{#if cookiesOpen}<CookiesDialog onclose={() => (cookiesOpen = false)} />{/if}
{#if importInto}<ImportDialog parent={importInto} onclose={() => (importInto = null)} />{/if}
{#if snippetOf}<CodeSnippetDialog id={snippetOf} onclose={() => (snippetOf = null)} />{/if}
{#if shortcutsOpen}
  <ShortcutEditor
    overrides={$settings?.shortcuts ?? {}}
    onchange={(next) => settings.update((s) => ({ ...s, shortcuts: next as NonNullable<UserSettings['shortcuts']> }))}
    onclose={() => (shortcutsOpen = false)}
  />
{/if}
{#if docsOf}
  {@const collection = docsOf}
  <Modal title={t('docs-collection-title')} onclose={() => (docsOf = null)}>
    <CollectionDocs
      collectionId={collection}
      {unsaved}
      onopenrequest={(id) => ((docsOf = null), showRequest(id))}
      onopenexample={(id) => {
        // The example belongs to the request whose docs entry lists it: open the tab of that request
        // and show the example there (read before the modal closes and drops the entries).
        const entry = document
          .querySelector(`[data-testid="docs-example"][data-id="${CSS.escape(id)}"]`)
          ?.closest<HTMLElement>('[data-testid="docs-entry"]');
        const requestId = entry?.dataset.id;
        docsOf = null;
        if (!requestId) return;
        showRequest(requestId);
        const tab = get(tabs).items.find((t) => t.requestId === requestId);
        if (tab) void openExample(tab.id, id);
      }}
    />
  </Modal>
{/if}
{#if saving}
  <SaveExampleDialog
    requestId={saving.requestId}
    snapshotId={saving.snapshotId}
    status={saving.status}
    reason={saving.reason}
    onclose={() => (saving = null)}
  />
{/if}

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
  .workspace-toolbar {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    min-inline-size: 0;
    padding-block: var(--space-1);
    padding-inline: var(--space-3);
    border-block-end: var(--border-width) solid var(--color-border);
  }
  .work {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-inline-size: 0;
    background: var(--color-surface);
  }
  .panes {
    display: flex;
    flex: 1;
    min-block-size: 0;
    min-inline-size: 0;
  }
  .request-pane {
    display: flex;
    flex-direction: column;
    flex: 1 1 0;
    min-block-size: 0;
    min-inline-size: 0;
    overflow: hidden;
  }
  /* With two panes the primary one takes the saved share (its inline size); the secondary one takes the rest. */
  .request-pane.sized {
    flex: 0 0 auto;
  }
  .request-split {
    position: relative;
    flex: 0 0 var(--border-width);
    background: var(--color-border);
    cursor: col-resize;
    touch-action: none;
  }
  /* A wider invisible grab area around the 1px line. */
  .request-split::before {
    content: '';
    position: absolute;
    inset: 0 calc(var(--space-2) * -1);
  }
  .request-split:hover,
  .request-split.dragging,
  .request-split:focus-visible {
    background: var(--color-accent);
  }
  .request-split:focus-visible {
    outline-color: var(--color-focus-ring);
  }
  .bottom {
    display: flex;
    align-items: stretch;
    background: var(--color-surface);
  }
  .bottom > :global(.status) {
    flex: 1;
    min-inline-size: 0;
  }
  .console-toggle {
    border-width: 0;
    border-block-start: var(--border-width) solid var(--color-border);
    border-inline-start: var(--border-width) solid var(--color-border);
    border-radius: 0;
    background: transparent;
    color: var(--color-text-muted);
    font-size: var(--font-size-small);
  }
  .console-toggle[aria-expanded='true'] {
    color: var(--color-text);
    background: var(--color-surface-2);
  }
</style>
