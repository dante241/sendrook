<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { get } from 'svelte/store';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import ConfirmDialog from './lib/components/common/ConfirmDialog.svelte';
  import Empty from './lib/ui/Empty.svelte';
  import ConsolePanel from './lib/components/console/ConsolePanel.svelte';
  import CookiesDialog from './lib/components/cookies/CookiesDialog.svelte';
  import ImportDialog from './lib/components/import/ImportDialog.svelte';
  import CodeSnippetDialog from './lib/components/export/CodeSnippetDialog.svelte';
  import CollectionDocs from './lib/components/docs/CollectionDocs.svelte';
  import EnvSwitchDialog from './lib/components/env/EnvSwitchDialog.svelte';
  import ManageEnvironments from './lib/components/env/ManageEnvironments.svelte';
  import RequestEditor from './lib/components/editor/RequestEditor.svelte';
  import { commitEdits } from './lib/components/editor/pending';
  import SaveExampleDialog from './lib/components/examples/SaveExampleDialog.svelte';
  import SplitPane from './lib/components/layout/SplitPane.svelte';
  import StatusBar from './lib/components/layout/StatusBar.svelte';
  import WindowToolbar from './lib/components/layout/WindowToolbar.svelte';
  import ErrorCard from './lib/ui/ErrorCard.svelte';
  import ToolbarButton from './lib/ui/ToolbarButton.svelte';
  import CommandPalette from './lib/components/palette/CommandPalette.svelte';
  import PromptVariablesDialog from './lib/components/prompt/PromptVariablesDialog.svelte';
  import SettingsScreen from './lib/components/settings/SettingsScreen.svelte';
  import CheatSheet from './lib/components/shortcuts/CheatSheet.svelte';
  import ShortcutEditor from './lib/components/shortcuts/ShortcutEditor.svelte';
  import Sidebar from './lib/components/sidebar/Sidebar.svelte';
  import TabBar from './lib/components/tabs/TabBar.svelte';
  import ResponseViewer from './lib/components/viewer/ResponseViewer.svelte';
  import NewWorkspaceSheet from './lib/components/workspace/NewWorkspaceSheet.svelte';
  import SwitchConfirm from './lib/components/workspace/SwitchConfirm.svelte';
  import Welcome from './lib/components/workspace/Welcome.svelte';
  import WorkspaceSwitcher from './lib/components/workspace/WorkspaceSwitcher.svelte';
  import { openFolder } from './lib/components/workspace/switching';
  import type { Appearance, Pane, ParentRef, Platform, Theme, TreeNode_Serialize } from './lib/bindings';
  import { defineCommands, executeCommand, type Availability, type CommandId } from './lib/commands';
  import { lang, t } from './lib/i18n';
  import { errorInfo, ipc } from './lib/ipc';
  import { startMenuBridge } from './lib/menu-bridge';
  import { flattenRequests } from './lib/palette-search';
  import { bindingLabel, bindShortcuts, effectiveBindings, type Overrides } from './lib/shortcuts';
  import { console as consolePanel } from './lib/stores/console';
  import { env } from './lib/stores/env';
  import { clampRatio, layout, MAX_RATIO, MIN_RATIO } from './lib/stores/layout';
  import { responses } from './lib/stores/responses';
  import { settings, type UserSettings } from './lib/stores/settings';
  import { tabs } from './lib/stores/tabs';
  import { notify } from './lib/stores/notify';
  import { docsTarget, view } from './lib/stores/view';
  import { findNode, workspace } from './lib/stores/workspace';
  import { APPEARANCE_CHANGED, applyAppearance, applyPlatform, revealWindow } from './lib/styles/appearance';
  import { adoptTransfer, bootstrapWindow, detachTab, openInNewWindow } from './lib/windows';

  /** Label of the first window; only it reopens the most recent workspace. */
  const MAIN_WINDOW = 'main';

  /** Set from `app_info`; on macOS the traffic lights overlay the window (sidebar head, else toolbar). */
  let platform = $state<Platform | undefined>();

  let cheatsheet = $state(false);
  let settingsOpen = $state(false);
  let paletteOpen = $state(false);
  let shortcutsOpen = $state(false);
  let envSwitchOpen = $state(false);
  let cookiesOpen = $state(false);
  let newWorkspaceOpen = $state(false);
  /** Set once the window's startup open settled: from then on no workspace means Welcome. */
  let booted = $state(false);
  /** Where the open Import dialog puts what it imports: the workspace (palette) or a sidebar row. */
  let importInto = $state<ParentRef | null>(null);
  /** Request shown in the code snippet dialog. */
  let snippetOf = $state<string | null>(null);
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
      notify.error(errorInfo(e));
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

  /** The focused tab shows a completed response (its own or an example) that can be saved as an example. */
  function savable(): Availability {
    const f = focused();
    if (!f) return NO_TAB;
    return get(responses)[examples[f.tab] ?? f.tab]?.state === 'completed'
      ? ON
      : { enabled: false, reasonKey: 'app-cmd-no-response' };
  }

  /** Shows the docs of collection `id` in the content area. */
  function showDocs(id: string | null) {
    if (!id) return;
    docsTarget.set(id);
    view.set('docs');
  }

  /** Folder or collection directly holding `id`. */
  function parentOf(nodes: TreeNode_Serialize[], id: string): TreeNode_Serialize | null {
    for (const n of nodes) {
      if (n.children.some((c) => c.id === id)) return n;
      const hit = parentOf(n.children, id);
      if (hit) return hit;
    }
    return null;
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
      run: () => showDocs(collectionOf(focused()!.requestId)),
    },
    duplicate: {
      available: withTab,
      run: async () => {
        const { requestId } = focused()!;
        const name = findNode(get(workspace).tree, requestId)?.name ?? '';
        const id = await workspace.duplicate(requestId, t('sidebar-duplicate-name', { name }));
        if (id) tabs.openPinned(id);
      },
    },
    'copy-curl': {
      available: withTab,
      run: async () => {
        const snippet = await ipc.call('request_export_snippet', { id: focused()!.requestId, lang: 'curl' });
        await navigator.clipboard.writeText(snippet.text);
        notify.status('app-curl-copied');
      },
    },
    'save-example': {
      available: savable,
      run: () => {
        const f = focused()!;
        saveExampleOf(f.tab, f.requestId);
      },
    },
    'toggle-environments': {
      available: () => (get(workspace).tree ? ON : NO_WORKSPACE),
      run: () => view.update((v) => (v === 'environments' ? 'requests' : 'environments')),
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
    'new-workspace': { run: () => void (newWorkspaceOpen = true) },
    'open-folder': { run: openFolder },
    'open-workspaces': {
      run: async () => {
        try {
          await ipc.call('window_open_workspaces', { path: get(workspace).tree?.root ?? null });
        } catch (e) {
          notify.error(errorInfo(e));
        }
      },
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
      .catch((e) => notify.error(errorInfo(e)))
      .finally(() => (booted = true));
    try {
      const info = await ipc.call('app_info');
      try {
        await settings.load(info.system_locale);
      } catch (e) {
        notify.error(errorInfo(e));
      }
      if (info.settings_error) notify.error(info.settings_error);
      platform = info.platform;
      applyPlatform(root, info.platform);
      applyLook(info.appearance ?? null);
    } catch (e) {
      notify.error(errorInfo(e));
    }
    await tick();
    if (destroyed) return; // unmounted while booting: this App no longer owns the window
    void revealWindow();
    await opening;
  }

  let destroyed = false;

  onMount(() => {
    notify.clear();
    const unbind = bindShortcuts(overrides);
    let unlisten: (() => void) | undefined;
    void ipc
      .listen<Appearance>(APPEARANCE_CHANGED, applyLook)
      .then((stop) => (destroyed ? stop() : (unlisten = stop)));
    let stopMenu: (() => void) | undefined;
    void startMenuBridge().then((stop) => (destroyed ? stop() : (stopMenu = stop)));
    // An inactive window greys its chrome (selection, title) as macOS does.
    const root = document.documentElement;
    let stopFocus: (() => void) | undefined;
    void getCurrentWindow()
      .onFocusChanged(({ payload }) => root.toggleAttribute('data-window-inactive', !payload))
      .then((stop) => (destroyed ? stop() : (stopFocus = stop)));
    view.set('requests');
    docsTarget.set(null);
    void boot();
    return () => {
      destroyed = true;
      unlisten?.();
      stopMenu?.();
      stopFocus?.();
      root.removeAttribute('data-window-inactive');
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
      root.style.setProperty('--editor-font', s.editor_font ? `"${s.editor_font}", var(--mono)` : 'var(--mono)');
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

  /** The tab the toolbar names: the focused pane's. */
  const shownTab = $derived.by(() => {
    const s = $tabs;
    const id = split && s.focusedPane === 'secondary' ? s.secondary : s.active;
    return s.items.find((tab) => tab.id === id) ?? null;
  });
  const toolbarTitle = $derived(
    $view === 'environments'
      ? t('app-toolbar-environments')
      : $view === 'docs'
        ? (findNode($workspace.tree, $docsTarget ?? '')?.name ?? '')
        : shownTab
          ? nameOf(shownTab.requestId)
          : '',
  );
  const toolbarSubtitle = $derived.by(() => {
    if ($view !== 'requests' || !shownTab) return '';
    const parent = parentOf($workspace.tree?.nodes ?? [], shownTab.requestId)?.name ?? '';
    return shownTab.dirty ? t('app-toolbar-subtitle', { parent, state: t('app-toolbar-edited') }) : parent;
  });

  // Opening or switching a request brings the requests back into the content area.
  let lastActive: string | null = null;
  $effect(() => {
    const active = $tabs.active;
    if (active !== lastActive && active !== null) view.set('requests');
    lastActive = active;
  });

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
          <RequestEditor id={requestId} onopenexample={(example) => openExample(tab, example)} />
        {/key}
      {/snippet}
      {#snippet second()}
        <ResponseViewer tabId={examples[tab] ?? tab} {requestId} onsaveexample={() => saveExampleOf(tab, requestId)} />
      {/snippet}
    </SplitPane>
  </section>
{/snippet}

<div class="win" data-testid="window">
  {#if !$workspace.tree}
    {#if booted}<Welcome />{/if}
  {:else}
    {#if $layout.sidebar_visible}
      <aside class="side" data-testid="sidebar" aria-label={t('app-sidebar-label')} style:flex-basis="{$layout.sidebar_px}px">
        <!-- The traffic lights sit at the start of this strip; it drags the window like the toolbar. -->
        <div class="side-top" data-tauri-drag-region>
          <span class="sp" data-tauri-drag-region></span>
          <ToolbarButton
            icon="panel-left"
            label={t('app-sidebar-hide')}
            testid="sidebar-toggle"
            onclick={() => void executeCommand('toggle-sidebar')}
          />
        </div>
        <WorkspaceSwitcher />
        <Sidebar
          onopenbeside={openRequestBeside}
          onopenwindow={(id) => openInNewWindow({ type: 'request', request_id: id })}
          oncollectiondocs={showDocs}
          onimport={(parent) => (importInto = parent)}
          oncopysnippet={(id) => (snippetOf = id)}
        />
      </aside>
    {/if}
    <main class="content">
      <WindowToolbar
        title={toolbarTitle}
        subtitle={toolbarSubtitle}
        sidebarHidden={!$layout.sidebar_visible}
        lights={platform === 'macos' && !$layout.sidebar_visible}
        snippet={$view === 'requests' && shownTab !== null}
        ontogglesidebar={() => void executeCommand('toggle-sidebar')}
        onpalette={() => void executeCommand('palette')}
        onsnippet={() => void executeCommand('request-code')}
      />
      {#if $view === 'environments'}
        <ManageEnvironments onclose={() => view.set('requests')} />
      {:else if $view === 'docs' && $docsTarget}
        {@const collection = $docsTarget}
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <div
          class="view"
          onkeydown={(e) => {
            if (e.key === 'Escape' && !e.defaultPrevented) view.set('requests');
          }}
        >
          <CollectionDocs
            collectionId={collection}
            {unsaved}
            onopenrequest={(id) => (view.set('requests'), showRequest(id))}
            onopenexample={(id) => {
              // The example belongs to the request whose docs entry lists it: open the tab of that request
              // and show the example there (read before the view closes and drops the entries).
              const entry = document
                .querySelector(`[data-testid="docs-example"][data-id="${CSS.escape(id)}"]`)
                ?.closest<HTMLElement>('[data-testid="docs-entry"]');
              const requestId = entry?.dataset.id;
              view.set('requests');
              if (!requestId) return;
              showRequest(requestId);
              const tab = get(tabs).items.find((t) => t.requestId === requestId);
              if (tab) void openExample(tab.id, id);
            }}
          />
        </div>
      {:else}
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
            <!-- No tab: the pane keeps the request/response split (its layout commands still apply) around the hint. -->
            <section class="request-pane" data-testid="request-pane" data-pane="primary">
              <SplitPane
                orientation={$layout.orientation}
                ratio={$layout.split_ratio ?? 0.5}
                oncommit={(ratio) => layout.setSizes({ split_ratio: ratio })}
              >
                {#snippet first()}
                  {#if newRequestBinding}
                    <Empty data-testid="app-tabs-empty">{t('app-tabs-empty', { combo: bindingLabel(newRequestBinding) })}</Empty>
                  {:else}
                    <Empty data-testid="app-tabs-empty">{t('app-tabs-empty-plain')}</Empty>
                  {/if}
                {/snippet}
                {#snippet second()}{/snippet}
              </SplitPane>
            </section>
          {/each}
        </div>
      {/if}
      {#if $consolePanel.open}<ConsolePanel onclose={() => consolePanel.close()} />{/if}
      <StatusBar />
    </main>
  {/if}
</div>

<ErrorCard />
<ConfirmDialog />
<SwitchConfirm />
{#if newWorkspaceOpen}<NewWorkspaceSheet onclose={() => (newWorkspaceOpen = false)} />{/if}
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
    padding: var(--s1) var(--s3);
    border: var(--hairline) solid var(--sep);
    border-radius: var(--r-sm);
    background: var(--bg);
    transition:
      background-color var(--fast) var(--ease),
      border-color var(--fast) var(--ease);
  }
  :global(button:hover) {
    background: var(--bg-3);
  }
  :global(button:disabled) {
    opacity: 0.5;
  }
  :global(button.primary) {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--fg-on-accent);
  }
  :global(button.primary:hover) {
    background: color-mix(in oklch, var(--accent), var(--fg) 12%);
  }
  :global(button.icon) {
    display: inline-grid;
    place-items: center;
    inline-size: var(--h-lg);
    block-size: var(--h-lg);
    padding: 0;
    border-color: transparent;
    background: transparent;
    color: var(--fg-2);
  }
  :global(button.icon:hover) {
    background: var(--bg-3);
    color: var(--fg);
  }
  :global(button.icon svg) {
    inline-size: var(--s4);
    block-size: var(--s4);
    fill: none;
    stroke: currentColor;
    stroke-width: 1.5;
    stroke-linecap: round;
  }
  :global(input:not([type='checkbox'], [type='radio'])),
  :global(select),
  :global(textarea) {
    padding: var(--s1) var(--s2);
    border: var(--hairline) solid var(--sep);
    border-radius: var(--r-sm);
    background: var(--bg);
  }

  /*
   * The window: a floating sidebar beside the content area. On macOS the window is transparent so the
   * native material shows through the sidebar; the gap around it is painted like the content.
   */
  .win {
    display: flex;
    block-size: 100vh;
    background: var(--bg-app);
  }
  .side {
    flex-grow: 0;
    flex-shrink: 0;
    min-inline-size: calc(var(--s8) * 6);
    max-inline-size: 50vw;
    box-shadow:
      var(--sh-glass),
      0 0 0 var(--r-inset) var(--bg);
  }
  :global(:root[data-window-inactive]) .side {
    box-shadow:
      0 0 0 var(--hairline) var(--glass-edge),
      0 0 0 var(--r-inset) var(--bg);
  }
  .content {
    min-block-size: 0;
  }
  .view {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-block-size: 0;
    overflow: auto;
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
    flex: 0 0 var(--hairline);
    background: var(--sep);
    cursor: col-resize;
    touch-action: none;
  }
  /* A wider invisible grab area around the 1px line. */
  .request-split::before {
    content: '';
    position: absolute;
    inset: 0 calc(var(--s1) * -1);
  }
  .request-split:hover,
  .request-split.dragging,
  .request-split:focus-visible {
    background: var(--accent);
  }
  .request-split:focus-visible {
    outline-color: var(--focus);
  }
</style>
