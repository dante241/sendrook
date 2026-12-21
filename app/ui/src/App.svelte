<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import { get } from 'svelte/store';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import AssistantPanel from './lib/components/assistant/AssistantPanel.svelte';
  import McpActivitySheet from './lib/components/assistant/McpActivitySheet.svelte';
  import McpAskAlert from './lib/components/assistant/McpAskAlert.svelte';
  import ConfirmDialog from './lib/components/common/ConfirmDialog.svelte';
  import Empty from './lib/ui/Empty.svelte';
  import ConsolePanel from './lib/components/console/ConsolePanel.svelte';
  import CookiesDialog from './lib/components/cookies/CookiesDialog.svelte';
  import ImportDialog from './lib/components/import/ImportDialog.svelte';
  import DropOverlay from './lib/components/import/DropOverlay.svelte';
  import CodeSnippetDialog from './lib/components/export/CodeSnippetDialog.svelte';
  import CollectionDocs from './lib/components/docs/CollectionDocs.svelte';
  import DocsActions from './lib/components/docs/DocsActions.svelte';
  import DocsNav from './lib/components/docs/DocsNav.svelte';
  import GitBar from './lib/components/git/GitBar.svelte';
  import EnvActions from './lib/components/env/EnvActions.svelte';
  import { envHeading, envScope } from './lib/components/env/env-view';
  import ManageEnvironments from './lib/components/env/ManageEnvironments.svelte';
  import RequestEditor from './lib/components/editor/RequestEditor.svelte';
  import { commitEdits } from './lib/components/editor/pending';
  import HistoryActions from './lib/components/history/HistoryActions.svelte';
  import HistoryView, { historySubtitle } from './lib/components/history/HistoryView.svelte';
  import SaveToCollectionSheet from './lib/components/history/SaveToCollectionSheet.svelte';
  import SaveExampleDialog from './lib/components/examples/SaveExampleDialog.svelte';
  import SplitPane from './lib/components/layout/SplitPane.svelte';
  import StatusBar from './lib/components/layout/StatusBar.svelte';
  import WindowToolbar from './lib/components/layout/WindowToolbar.svelte';
  import ErrorCard from './lib/ui/ErrorCard.svelte';
  import Alert from './lib/ui/Alert.svelte';
  import PromptDialog from './lib/ui/PromptDialog.svelte';
  import ToolbarButton from './lib/ui/ToolbarButton.svelte';
  import Onboarding from './lib/components/onboarding/Onboarding.svelte';
  import CommandPalette from './lib/components/palette/CommandPalette.svelte';
  import PromptVariablesDialog from './lib/components/prompt/PromptVariablesDialog.svelte';
  import ItemConfigDialog from './lib/components/config/ItemConfigDialog.svelte';
  import TrustAlert from './lib/components/trust/TrustAlert.svelte';
  import UpdateSheet from './lib/components/update/UpdateSheet.svelte';
  import CheatSheet from './lib/components/shortcuts/CheatSheet.svelte';
  import Sidebar from './lib/components/sidebar/Sidebar.svelte';
  import TabBar from './lib/components/tabs/TabBar.svelte';
  import ResponseViewer from './lib/components/viewer/ResponseViewer.svelte';
  import NewWorkspaceSheet from './lib/components/workspace/NewWorkspaceSheet.svelte';
  import SwitchConfirm from './lib/components/workspace/SwitchConfirm.svelte';
  import Welcome from './lib/components/workspace/Welcome.svelte';
  import { openFolder } from './lib/components/workspace/switching';
  import type { Appearance, ErrorInfo, Pane, ParentRef, Platform, RequestDraft_Serialize, RequestKind, Theme, ThemeCatalog } from './lib/bindings';
  import { defineCommands, executeCommand, registerCommands, type Availability, type CommandId } from './lib/commands';
  import { lang, t, tCode } from './lib/i18n';
  import { errorInfo, ipc, listenWindow } from './lib/ipc';
  import { startMenuBridge } from './lib/menu-bridge';
  import { startMonitorAlerts } from './lib/monitor-alerts';
  import { flattenRequests } from './lib/palette-search';
  import { bindingLabel, bindShortcuts, effectiveBindings, isMac, type Overrides } from './lib/shortcuts';
  import { assistantOpen, resetAssistant, toggleAssistant } from './lib/stores/assistant';
  import { mcpActivityOpen, mcpAsk, startMcpServerStore } from './lib/stores/mcp-server';
  import { checkNow, startUpdateListener } from './lib/stores/update';
  import { console as consolePanel } from './lib/stores/console';
  import { draftKinds } from './lib/stores/draft-kinds';
  import { env } from './lib/stores/env';
  import { followGit, loadGit, resetGit } from './lib/stores/git';
  import {
    askTemplateName,
    followTemplates,
    loadTemplates,
    openExtensions,
    requestTemplates,
    resetTemplates,
    saveTemplate,
    snippetPick,
    snippets,
    templateAsk,
    type TemplateAsk,
  } from './lib/stores/templates';
  import { clampRatio, layout, MAX_RATIO, MIN_RATIO } from './lib/stores/layout';
  import { inspector } from './lib/stores/inspector';
  import { responses } from './lib/stores/responses';
  import { settings } from './lib/stores/settings';
  import { tabs } from './lib/stores/tabs';
  import { notify } from './lib/stores/notify';
  import { followPlugins, loadPlugins } from './lib/stores/plugins';
  import { historyMode, historyNow, historySelected } from './lib/stores/history-view';
  import { docsTarget, treeSelection, view } from './lib/stores/view';
  import { findNode, newRequestName, requestKindOf, workspace } from './lib/stores/workspace';
  import { connect as connectSession, disconnect as disconnectSession, isSubscription, sessions } from './lib/stores/session';
  import { loadGraphqlEditor, loadGrpcEditor, loadMcpEditor, loadRealtimeEditor, loadSoapEditor, sendComposer } from './lib/components/protocols';
  import { connect as connectMcp, disconnect as disconnectMcp, mcpSessions } from './lib/stores/mcp';
  import { dropTrustQuestion, sendWithTrust, trustQuestion } from './lib/trust';
  import { listenDrop, type DropEvent } from './lib/import/drop';
  import { APPEARANCE_CHANGED, applyPlatform, revealWindow } from './lib/styles/appearance';
  import { THEMES_CHANGED, windowLook } from './lib/styles/window-look';
  import { adoptTransfer, bootstrapWindow, detachTab, openInNewWindow } from './lib/windows';

  /** Label of the first window; only it reopens the most recent workspace. */
  const MAIN_WINDOW = 'main';

  /** Set from `app_info`; on macOS the traffic lights overlay the window (sidebar head, else toolbar). */
  let platform = $state<Platform | undefined>();

  let cheatsheet = $state(false);
  // A window starts with the Assistant closed and nothing asked.
  resetAssistant();
  /** The first-run panel was answered in this window (it stays closed even if saving the flag fails). */
  let onboarded = $state(false);
  let paletteOpen = $state(false);
  /** Text of the palette field while open; `palette.open('@')` starts on the environments. */
  let paletteQuery = $state('');

  const palette = {
    open(query = '') {
      paletteQuery = query;
      paletteOpen = true;
    },
  };
  let cookiesOpen = $state(false);
  let newWorkspaceOpen = $state(false);
  /** Set once the window's startup open settled: from then on no workspace means Welcome. */
  let booted = $state(false);
  /** Where the open Import dialog puts what it imports: the workspace (palette) or a sidebar row. */
  let importInto = $state<ParentRef | null>(null);
  /** Paths dropped on the window the Import dialog opened with (previewed straight away). */
  let importPaths = $state<string[] | undefined>();
  let importSheet = $state<{ addPaths(paths: string[]): Promise<void> } | undefined>();
  /** Files being dragged over the window from the OS, while a drop would be taken. */
  let dropPaths = $state<string[] | null>(null);
  /** The New Workspace sheet was opened by Import… and imports into what it creates. */
  let importAfterCreate = false;

  /** A modal other than the Import sheet is open (it would hide the overlay and own the window). */
  const otherModalOpen = () =>
    [...document.querySelectorAll('[aria-modal="true"]')].some((el) => !el.closest('[data-testid="import-dialog"]'));

  /**
   * Files dragged from the OS: taken only with a workspace open and no other sheet or modal up. A drop
   * opens the Import sheet on those paths, or adds them to the batch of the open one. Events without
   * paths (the WebView may send them for drags inside the page) are ignored.
   */
  function onDrop(e: DropEvent) {
    if (e.type === 'over') return;
    if (e.type === 'leave') {
      dropPaths = null;
      return;
    }
    const taken = e.paths.length > 0 && get(workspace).tree !== null && !otherModalOpen();
    if (e.type === 'enter') {
      dropPaths = taken ? e.paths : null;
      return;
    }
    dropPaths = null;
    if (!taken) return;
    if (importInto && importSheet) void importSheet.addPaths(e.paths);
    else {
      importPaths = e.paths;
      importInto = 'Workspace';
    }
  }
  /** Request shown in the code snippet dialog. */
  let snippetOf = $state<string | null>(null);
  /** The response being saved as an example. */
  let saving = $state<{ requestId: string; snapshotId: string; status: number; reason: string } | null>(null);
  /** Per tab id: the view id of the saved example it shows instead of its own response. */
  let examples = $state<Record<string, string>>({});
  /** The unsaved request (reopened from history) whose Save asks where it goes; `done` hears whether it was saved. */
  let savingDraft = $state<{ requestId: string; name: string; parent: string | null; done: (saved: boolean) => void } | null>(null);

  /** Asks where unsaved request `requestId` goes and saves it there; resolves whether it was saved. */
  function saveDraftAs(requestId: string, draft: { name: string; parent: string | null }): Promise<boolean> {
    savingDraft?.done(false);
    return new Promise((done) => (savingDraft = { requestId, ...draft, done }));
  }

  /** Saves unsaved request `requestId` under `parent` as `name`; its tab becomes an ordinary one. */
  async function saveDraft(requestId: string, parent: string, name: string): Promise<boolean> {
    try {
      const saved = await ipc.call('request_save_as', { id: requestId, parent, name: name || null });
      tabs.markSaved(requestId);
      notify.status('history-saved', { name }, { warnings: saved.warnings });
      return true;
    } catch (e) {
      notify.error(errorInfo(e));
      return false;
    }
  }

  const look = windowLook(document.documentElement);

  /** Opens the settings window on `section` (the first one when `null`); an open one is focused instead. */
  async function openSettings(section: string | null) {
    try {
      await ipc.call('window_open_settings', { section });
    } catch (e) {
      notify.error(errorInfo(e));
    }
  }

  /** First binding of New request, as the empty tab area names it; none when the user removed it. */
  const newRequestBinding = $derived(effectiveBindings($settings?.shortcuts ?? {}).get('new-request')?.[0]);
  const overrides = (): Overrides => get(settings)?.shortcuts ?? {};
  /** The status message on display (the environments view shows the status bar only while there is one). */
  const statusMessage = notify.current;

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

  /** Per pane, the request on show and the draft it opened with (read after draft-kind stamp `at`). A
   *  switch keeps the previous request on show until the next one's draft has loaded, so the pane changes
   *  in one frame: no empty editor (blank URL bar, no section tabs) is painted in between. */
  let onShow = $state<
    Partial<Record<Pane, { tab: string; requestId: string; draft: RequestDraft_Serialize | null; at: number }>>
  >({});
  /** Per pane, the draft load of the request about to be shown, and which one it is. */
  const showing: Partial<Record<Pane, { key: string; done: Promise<void> }>> = {};
  $effect(() => {
    for (const { pane, tab } of panes) {
      const requestId = requestOf(tab);
      const key = `${tab}\n${requestId}`;
      const now = untrack(() => onShow[pane]);
      if (!requestId) continue;
      // Back to the request on show before the other one loaded: that load no longer replaces it.
      if (now && `${now.tab}\n${now.requestId}` === key) {
        delete showing[pane];
        continue;
      }
      if (showing[pane]?.key === key) continue;
      const at = draftKinds.stamp();
      const done = ipc
        .call('request_get', { id: requestId })
        // No draft (the request is gone): the editor loads it itself and reports why.
        .catch(() => null)
        .then((draft) => {
          if (showing[pane]?.key !== key) return;
          delete showing[pane];
          onShow[pane] = { tab, requestId, draft, at };
        });
      showing[pane] = { key, done };
    }
  });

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

  /** What the Assistant asks about: the focused request and the response on show in its pane. */
  function assistantSubject(): { requestId: string; snapshotId: string | null } | null {
    const f = focused();
    if (!f) return null;
    const shown = get(responses)[examples[f.tab] ?? f.tab];
    return { requestId: f.requestId, snapshotId: shown?.state === 'completed' ? (shown.view.snapshot_id ?? null) : null };
  }

  function onPaneFocus(pane: Pane) {
    if (get(tabs).focusedPane !== pane) tabs.focusPane(pane);
  }

  /** The element of `pane` once the request switched to there is on show (its draft loaded). */
  async function shownPane(pane: Pane): Promise<HTMLElement | undefined> {
    await tick();
    await showing[pane]?.done;
    await tick();
    return paneEls[pane];
  }

  /** Moves focus into `pane`: its URL bar, else the pane itself. */
  async function focusPane(pane: Pane) {
    tabs.focusPane(pane);
    const el = await shownPane(pane);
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

  /** Leaves the docs for the tab of request `requestId` and shows its saved example `id` there. */
  function openDocsExample(id: string, requestId: string) {
    view.set('requests');
    showRequest(requestId);
    const tab = get(tabs).items.find((t) => t.requestId === requestId);
    if (tab) void openExample(tab.id, id);
  }

  // ---------------------------------------------------------------- commands

  /** Collection holding `id` (or `id` itself when it is a collection). */
  function collectionOf(id: string): string | null {
    const tree = get(workspace).tree;
    return tree?.nodes.find((c) => findNode({ ...tree, nodes: [c] }, id) !== null)?.id ?? null;
  }

  /** Settles once this window's workspace (if any) is open; a Mod+N pressed while it opens waits for it. */
  let opening: Promise<unknown> = Promise.resolve();

  async function newRequest(kind: RequestKind = 'http') {
    await opening;
    const parent = workspace.parentFor(focused()?.requestId ?? null);
    if (!parent) return;
    const id = await workspace.createItem(parent, 'Request', newRequestName(kind), null, kind === 'http' ? undefined : kind);
    if (id) tabs.openPinned(id);
  }

  /** Builds a request from template `path` where New Request would put one, and opens it pinned. */
  async function newFromTemplate(path: string) {
    await opening;
    const parent = workspace.parentFor(focused()?.requestId ?? null);
    if (!parent) return;
    const id = await workspace.instantiate(path, parent);
    if (id) tabs.openPinned(id);
  }

  /** Fluent keys of the name prompt and the replace alert of a template save, by what is saved. */
  const SAVE_KEYS = {
    request: {
      title: 'sidebar-save-template-title',
      label: 'sidebar-save-template-name',
      ok: 'sidebar-save-template-save',
      cancel: 'sidebar-save-template-cancel',
      exists: 'sidebar-save-template-exists',
      replace: 'sidebar-save-template-replace',
    },
    snippet: {
      title: 'editor-snippet-save-title',
      label: 'editor-snippet-name',
      ok: 'editor-snippet-save',
      cancel: 'editor-snippet-cancel',
      exists: 'editor-snippet-exists',
      replace: 'editor-snippet-replace',
    },
  } as const;

  /** A save refused because the name is taken, waiting for Replace or Cancel. */
  let clash = $state<{ ask: TemplateAsk; name: string; error: ErrorInfo } | null>(null);

  async function saveAs(ask: TemplateAsk, name: string, replace: boolean) {
    askTemplateName(null);
    clash = null;
    const error = await saveTemplate(ask, name, replace);
    if (!error) return;
    if (!replace && error.code === 'request_template.exists') clash = { ask, name, error };
    else notify.error(error);
  }

  /** Body snippets, offered while a body editor chooses one in the palette. */
  const bodySnippets = $derived($snippets.filter((s) => s.has_body));

  // Settings changes show at once and `settings.update` queues and reports its own saves, so these
  // handlers don't wait for the save: a quick second Mod+B / theme pick must not be dropped as running.
  function setTheme(theme: Theme) {
    void settings.update((s) => ({ ...s, theme }));
  }

  const ON: Availability = { enabled: true };
  const NO_TAB: Availability = { enabled: false, reasonKey: 'app-cmd-no-tab' };
  const withTab = () => (focused() ? ON : NO_TAB);
  const NO_WORKSPACE: Availability = { enabled: false, reasonKey: 'app-cmd-no-workspace' };
  /** The body snippet commands act on a focused body editor, which adds its own handlers. */
  const NO_BODY: Availability = { enabled: false, reasonKey: 'editor-snippet-no-body' };
  /** Moving a tab to another window waits for its send to finish. */
  const movable = (): Availability => {
    const f = focused();
    if (!f) return NO_TAB;
    return responses.isSending(f.tab) ? { enabled: false, reasonKey: 'app-cmd-sending' } : ON;
  };
  /** The focused tab shows a completed response: the viewer compares it with the previous one or a stored send. */
  const comparable = (): Availability => {
    const f = focused();
    if (!f) return NO_TAB;
    const shown = get(responses)[examples[f.tab] ?? f.tab];
    return shown?.state === 'completed' ? ON : { enabled: false, reasonKey: 'app-cmd-no-previous' };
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

  /** Kind of request `requestId`, as the tree knows it. */
  const kindOf = (requestId: string) => requestKindOf($workspace.tree, requestId);
  const sessionLive = (tab: string) => {
    const state = $sessions[tab]?.state;
    return state === 'live' || state === 'connecting';
  };
  const mcpLive = (tab: string) => {
    const state = $mcpSessions[tab]?.state;
    return state === 'ready' || state === 'connecting';
  };

  /**
   * Send (Mod+Enter) by kind: HTTP and GraphQL send the request, a GraphQL subscription subscribes like
   * WebSocket, Socket.IO, SSE and gRPC, which connect
   * when no session is open (an open WebSocket, Socket.IO or streaming gRPC call sends from its composer, an
   * open SSE stream only receives); MCP connects like its Connect button, through the trust prompt, and does nothing once
   * connected.
   */
  async function sendByKind(tab: string, requestId: string) {
    const kind = kindOf(requestId);
    if (kind === 'http' || kind === 'soap' || (kind === 'graphql' && !(await isSubscription(requestId)))) return sendTab(tab, requestId);
    if (kind === 'mcp') {
      if (mcpLive(tab)) return;
      await commitEdits();
      try {
        await sendWithTrust(() => connectMcp(tab, requestId), undefined, { denyCancels: true });
      } catch (e) {
        notify.error(errorInfo(e));
      }
      return;
    }
    if (sessionLive(tab)) {
      if ((kind === 'websocket' || kind === 'socketio' || kind === 'mqtt' || kind === 'grpc') && $sessions[tab]?.state === 'live') await sendComposer(tab);
      return;
    }
    await commitEdits();
    try {
      await connectSession(tab, requestId);
    } catch (e) {
      notify.error(errorInfo(e));
    }
  }

  /** Sends `requestId` in `tab` with its pending edits; an example shown there gives way to the response. */
  async function sendTab(tab: string, requestId: string) {
    await commitEdits();
    dropExample(tab);
    try {
      await sendWithTrust(
        () => responses.send(tab, requestId, findNode($workspace.tree, requestId)?.name ?? ''),
        () => (reviewing = collectionOf(requestId)),
      );
    } catch (e) {
      notify.error(errorInfo(e));
    }
  }

  /** The collection whose settings Review Scripts… opens on its Scripts section. */
  let reviewing = $state<string | null>(null);

  defineCommands({
    send: {
      available: withTab,
      run: async () => {
        const f = focused();
        if (f) await sendByKind(f.tab, f.requestId);
      },
    },
    save: {
      available: withTab,
      run: async () => {
        const f = focused();
        if (!f) return;
        await commitEdits();
        // A request reopened from history has no place yet: ask for one.
        const draft = tabs.draftOf(f.tab);
        if (draft) void saveDraftAs(f.requestId, draft);
        else await workspace.saveRequest(f.requestId);
      },
    },
    'new-request': { run: () => newRequest() },
    'new-request-graphql': { run: () => newRequest('graphql') },
    'new-request-websocket': { run: () => newRequest('websocket') },
    'new-request-sse': { run: () => newRequest('sse') },
    'new-request-grpc': { run: () => newRequest('grpc') },
    'new-request-mcp': { run: () => newRequest('mcp') },
    'new-request-socketio': { run: () => newRequest('socketio') },
    'new-request-mqtt': { run: () => newRequest('mqtt') },
    'new-request-soap': { run: () => newRequest('soap') },
    'close-tab': { available: withTab, run: () => tabs.requestClose(focused()!.tab) },
    'focus-url': {
      available: withTab,
      run: async () => {
        const f = focused();
        const input = (f && (await shownPane(f.pane)))?.querySelector<HTMLInputElement>('[data-testid="url-input"]');
        input?.focus();
        input?.select();
      },
    },
    // Cancel (Mod+.) stops a send in flight, else closes the tab's open WebSocket / SSE / gRPC / MCP session.
    cancel: {
      available: () => {
        const f = focused();
        return f && (responses.isSending(f.tab) || sessionLive(f.tab) || mcpLive(f.tab)) ? ON : { enabled: false };
      },
      run: () => {
        const tab = focused()!.tab;
        if (responses.isSending(tab)) return responses.cancel(tab);
        return mcpLive(tab) ? disconnectMcp(tab) : disconnectSession(tab);
      },
    },
    cheatsheet: { run: () => void (cheatsheet = true) },
    'toggle-orientation': { run: () => void layout.toggleOrientation() },
    'toggle-sidebar': { run: () => void layout.toggleSidebar() },
    'toggle-inspector': { run: () => inspector.toggle() },
    ...tabCommands,
    palette: { run: () => palette.open() },
    'theme-light': { run: () => setTheme('Light') },
    'theme-dark': { run: () => setTheme('Dark') },
    'theme-system': { run: () => setTheme('System') },
    'open-settings': { run: () => openSettings(null) },
    'edit-shortcuts': { run: () => openSettings('shortcuts') },
    'toggle-console': { run: () => (consolePanel.isOpen ? consolePanel.close() : consolePanel.open()) },
    'toggle-assistant': {
      available: () => (get(workspace).tree ? ON : NO_WORKSPACE),
      run: () => toggleAssistant(),
    },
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
        const snippet = await ipc.call('request_export_snippet', { id: focused()!.requestId, lang: 'curl', resolve: true });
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
    'toggle-history': {
      available: () => (get(workspace).tree ? ON : NO_WORKSPACE),
      run: () => view.update((v) => (v === 'history' ? 'requests' : 'history')),
    },
    // Turns the focused viewer's comparison on; the viewer picks the baseline (the previous response,
    // else the newest stored send). The compare action sits in the Body section.
    'compare-previous': {
      available: comparable,
      run: async () => {
        const f = focused();
        const pane = f && paneEls[f.pane];
        if (!pane) return;
        const button = () => pane.querySelector<HTMLElement>('[data-testid="resp-compare"]');
        if (!button()) {
          pane.querySelector<HTMLElement>('[data-testid="resp-tab-body"]')?.click();
          await tick();
        }
        const compare = button();
        if (compare && compare.getAttribute('aria-pressed') !== 'true') compare.click();
      },
    },
    'env-switch': {
      available: () => (get(workspace).tree ? ON : NO_WORKSPACE),
      run: () => palette.open('@'),
    },
    'cookies-open': {
      available: () => (get(workspace).tree ? ON : NO_WORKSPACE),
      run: () => void (cookiesOpen = true),
    },
    // Without a workspace there is nothing to import into: New Workspace first, then the import into it.
    'import-open': {
      run: () => {
        if (get(workspace).tree) importInto = 'Workspace';
        else {
          importAfterCreate = true;
          newWorkspaceOpen = true;
        }
      },
    },
    'request-code': {
      available: withTab,
      run: () => void (snippetOf = focused()!.requestId),
    },
    'new-workspace': {
      run: () => {
        importAfterCreate = false;
        newWorkspaceOpen = true;
      },
    },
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
    'git-open': {
      available: () => (get(workspace).tree ? ON : NO_WORKSPACE),
      run: () => ipc.call('window_open_git'),
    },
    'extensions-open': { run: () => openExtensions(null) },
    'template-save': {
      available: withTab,
      run: () => {
        const { requestId } = focused()!;
        askTemplateName({ kind: 'request', requestId, name: findNode(get(workspace).tree, requestId)?.name ?? '' });
      },
    },
    'snippet-save-body': { available: () => NO_BODY, run: () => {} },
    'snippet-insert': { available: () => NO_BODY, run: () => {} },
  } satisfies Partial<Record<CommandId, unknown>>);

  // ---------------------------------------------------------------- boot

  /**
   * The window's bootstrap opens its workspace at once: the one the window was opened onto, else the
   * one the backend picks for starting (main window, Welcome turned off: the newest recent one that
   * still exists). Alongside: app_info → settings_get (theme) → platform class → system accent → show
   * the hidden window after one frame. A settings.json that did not load is reported; the app runs on
   * defaults (theme following the system) meanwhile.
   */
  async function boot() {
    const root = document.documentElement;
    opening = bootstrapWindow()
      .then(async (bootstrap) => {
        const path = bootstrap.workspace ?? bootstrap.startup_workspace;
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
      look.appearance(info.appearance ?? null);
      look.theme(info.color_theme);
    } catch (e) {
      notify.error(errorInfo(e));
    }
    await tick();
    if (destroyed) return; // unmounted while booting: this App no longer owns the window
    void revealWindow();
    void showDataDirNotice();
    await opening;
  }

  /** What happened to the data folder at start-up (moved, or problems with it), reported once. */
  async function showDataDirNotice() {
    try {
      const notice = await ipc.call('app_data_dir_notice');
      if (!notice) return;
      if (notice.moved) {
        notify.status('app-data-dir-moved', { path: notice.moved.to }, { warnings: [...notice.moved.warnings, ...notice.warnings] });
      } else if (notice.warnings.length > 0) {
        notify.status('app-data-dir-warning', { count: notice.warnings.length }, { warnings: notice.warnings });
      }
    } catch (e) {
      notify.error(errorInfo(e));
    }
  }

  let destroyed = false;
  const isMain = getCurrentWindow().label === 'main';

  onMount(() => {
    notify.clear();
    const unbind = bindShortcuts(overrides);
    const stopDraftSaver = tabs.setDraftSaver((tab) => saveDraftAs(tab.requestId, tab.draft!));
    let unlisten: (() => void) | undefined;
    void ipc
      .listen<Appearance>(APPEARANCE_CHANGED, look.appearance)
      .then((stop) => (destroyed ? stop() : (unlisten = stop)));
    let stopThemes: (() => void) | undefined;
    void ipc
      .listen<ThemeCatalog>(THEMES_CHANGED, (c) => look.theme(c.active))
      .then((stop) => (destroyed ? stop() : (stopThemes = stop)));
    let stopMenu: (() => void) | undefined;
    void startMenuBridge().then((stop) => (destroyed ? stop() : (stopMenu = stop)));
    let stopAlerts: (() => void) | undefined;
    void startMonitorAlerts().then((stop) => (destroyed ? stop() : (stopAlerts = stop)));
    // The MCP server card, its activity and its questions follow the server from boot on.
    startMcpServerStore();
    // Updates belong to the main window only (D14): the menu sends Check for Updates… there.
    const stopUpdates = isMain ? startUpdateListener() : undefined;
    const unregisterUpdates = isMain ? registerCommands({ 'update-check': { run: checkNow } }) : undefined;
    // The Runner's Open Request: show the request as choosing it in the sidebar does.
    let stopReveal: (() => void) | undefined;
    void listenWindow<{ request_id: string }>('request://open', ({ request_id }) => {
      view.set('requests');
      showRequest(request_id);
    }).then((stop) => (destroyed ? stop() : (stopReveal = stop)));
    let stopGit: (() => void) | undefined;
    void followGit().then((stop) => (destroyed ? stop() : (stopGit = stop)));
    let stopTemplates: (() => void) | undefined;
    void followTemplates().then((stop) => (destroyed ? stop() : (stopTemplates = stop)));
    // The auth editor lists the auth types of the enabled plugins.
    let stopPlugins: (() => void) | undefined;
    void followPlugins().then((stop) => (destroyed ? stop() : (stopPlugins = stop)));
    void loadPlugins();
    // An inactive window greys its chrome (selection, title) as macOS does. Coming back to the front
    // reads the Git status again: a commit or checkout made outside the app shows at once.
    const root = document.documentElement;
    let stopFocus: (() => void) | undefined;
    void getCurrentWindow()
      .onFocusChanged(({ payload }) => {
        root.toggleAttribute('data-window-inactive', !payload);
        if (payload && get(workspace).tree) void loadGit();
      })
      .then((stop) => (destroyed ? stop() : (stopFocus = stop)));
    view.set('requests');
    docsTarget.set(null);
    historyMode.set('response');
    let stopDrop: (() => void) | undefined;
    void listenDrop(onDrop).then((stop) => (destroyed ? stop() : (stopDrop = stop)));
    void boot();
    return () => {
      destroyed = true;
      // A trust question still open when the window goes sends nothing.
      dropTrustQuestion();
      unlisten?.();
      stopThemes?.();
      stopMenu?.();
      stopAlerts?.();
      stopReveal?.();
      stopGit?.();
      stopTemplates?.();
      stopPlugins?.();
      stopFocus?.();
      stopDrop?.();
      stopUpdates?.();
      unregisterUpdates?.();
      root.removeAttribute('data-window-inactive');
      unbind();
      stopDraftSaver();
      // The window's console view and workspace go with it: its tab saving must not outlive this App
      // (a later mount would otherwise see these tabs saved over its own local state), nor its filter.
      consolePanel.close();
      consolePanel.setFilter({ query: '', outcome: null, level: null });
      workspace.reset();
    };
  });

  $effect(() => look.settings($settings));

  $effect(() => {
    document.documentElement.lang = $lang;
  });

  /** Root of the open workspace; its environments and Git status are read again whenever it changes. */
  const workspaceRoot = $derived($workspace.tree?.root ?? null);
  $effect(() => {
    if (workspaceRoot) void env.load();
  });
  $effect(() => {
    if (!workspaceRoot) return;
    // Nothing of the previous workspace's status may show over the new one, even a read still on its way.
    resetGit();
    void loadGit();
  });
  $effect(() => {
    // The templates of the previous workspace never show over the new one's.
    resetTemplates();
    if (workspaceRoot) void loadTemplates();
  });

  const envSnapshot = env.snapshot;
  const paletteRequests = $derived($workspace.tree ? $workspace.tree.nodes.flatMap((n) => flattenRequests(n)) : []);
  const unsaved = $derived(new Set($tabs.items.filter((tab) => tab.dirty).map((tab) => tab.requestId)));

  /** The tab the focused pane shows. */
  const shownTab = $derived.by(() => {
    const s = $tabs;
    const id = split && s.focusedPane === 'secondary' ? s.secondary : s.active;
    return s.items.find((tab) => tab.id === id) ?? null;
  });
  const envTitle = $derived(envHeading($envScope, $envSnapshot));
  /** Several sidebar rows picked: the toolbar names the selection and what can be done with it. */
  const picked = $derived($view === 'requests' && $treeSelection.length > 1 ? $treeSelection : null);
  // Over a request the toolbar has no title: the active tab already names it and marks it edited.
  const toolbarTitle = $derived(
    picked
      ? t(picked.every((id) => findNode($workspace.tree, id)?.kind === 'Request') ? 'app-toolbar-selected' : 'app-toolbar-selected-items', {
          count: picked.length,
        })
      : $view === 'environments'
        ? envTitle.title
        : $view === 'docs'
          ? (findNode($workspace.tree, $docsTarget ?? '')?.name ?? '')
          : $view === 'history'
            ? ($historySelected?.request_name ?? '')
            : '',
  );
  const toolbarSubtitle = $derived.by(() => {
    if (picked) {
      const dup = effectiveBindings($settings?.shortcuts ?? {}).get('duplicate')?.[0];
      return t('app-toolbar-selected-hint', { trash: isMac() ? '⌫' : t('app-toolbar-key-delete'), duplicate: dup ? bindingLabel(dup) : '' });
    }
    if ($view === 'environments') return envTitle.subtitle;
    if ($view === 'docs') return t('docs-subtitle');
    if ($view === 'history' && $historySelected) return historySubtitle($historySelected, $historyNow);
    return '';
  });

  // Opening or switching a request brings the requests back into the content area.
  let lastActive: string | null = null;
  $effect(() => {
    const active = $tabs.active;
    if (active !== lastActive && active !== null) view.set('requests');
    lastActive = active;
  });

  // Shown once, over a request: only when the settings say so (an absent flag counts as seen).
  const onboarding = $derived(
    !onboarded && $settings?.onboarding_seen === false && $view === 'requests' && $workspace.tree !== null && shownTab !== null,
  );

</script>

{#snippet requestPane(pane: Pane, wanted: string)}
  <!-- The pane is named after the request it switches to (`wanted`); its content is the request on show,
       which stays until that one's draft has loaded. -->
  {@const shown = onShow[pane]}
  {@const tab = shown?.tab ?? ''}
  {@const requestId = shown?.requestId ?? ''}
  {@const wantedId = requestOf(wanted)}
  <section
    class="request-pane"
    class:sized={split && pane === 'primary'}
    data-testid="request-pane"
    data-pane={pane}
    data-request-id={wantedId}
    data-focused={(split && focusedPane === pane) || undefined}
    aria-label={t('app-request-pane', { name: nameOf(wantedId) })}
    tabindex="-1"
    style:inline-size={split && pane === 'primary' ? `${share * 100}%` : undefined}
    bind:this={paneEls[pane]}
    onfocusin={() => onPaneFocus(pane)}
  >
    {#if shown}
      {#key requestId}
        {#snippet response()}
          <ResponseViewer tabId={examples[tab] ?? tab} {requestId} onsaveexample={() => saveExampleOf(tab, requestId)} />
        {/snippet}
        <!-- The inspector toggle hides the response pane of every request pane in the window. -->
        {@const kind = kindOf(requestId)}
        <!-- MQTT falls to the realtime editor. -->
        <!-- An editor swapped in by a kind change starts from the draft that change left, not the one the
             pane opened with (read as each editor mounts). -->
        {#if kind === 'http'}
          <RequestEditor
            id={requestId}
            initial={draftKinds.newer(requestId, shown.at) ?? shown.draft}
            onopenexample={(example) => openExample(tab, example)}
            response={$inspector ? response : undefined}
          />
        {:else}
          {#await kind === 'graphql' ? loadGraphqlEditor() : kind === 'grpc' ? loadGrpcEditor() : kind === 'mcp' ? loadMcpEditor() : kind === 'soap' ? loadSoapEditor() : loadRealtimeEditor() then Editor}
            <Editor
              id={requestId}
              tabId={tab}
              initial={draftKinds.newer(requestId, shown.at) ?? shown.draft}
              response={$inspector ? response : undefined}
            />
          {/await}
        {/if}
      {/key}
    {/if}
  </section>
{/snippet}

<CommandPalette
  open={paletteOpen || $snippetPick !== null}
  bind:query={paletteQuery}
  requests={paletteRequests}
  environments={$envSnapshot}
  overrides={$settings?.shortcuts ?? {}}
  templates={$requestTemplates}
  snippets={$snippetPick ? bodySnippets : null}
  onopenrequest={showRequest}
  ontemplate={(path) => void newFromTemplate(path)}
  onsnippet={(path) => get(snippetPick)?.(path)}
  onclose={() => {
    paletteOpen = false;
    get(snippetPick)?.(null);
  }}
/>

<div class="win" data-testid="window">
  {#if !$workspace.tree}
    {#if booted}<Welcome />{/if}
  {:else}
    {#if $layout.sidebar_visible}
      <aside class="side" data-testid="sidebar" aria-label={t('app-sidebar-label')} style:flex-basis="{$layout.sidebar_px}px">
        <!-- The traffic lights sit at the start of this strip (macOS), the sidebar toggle at its end (the
             workspace switcher lives in the status bar); it drags the window like the toolbar. -->
        <div class={['side-top', platform === 'macos' && 'lights']} data-testid="side-top" data-tauri-drag-region>
          <span class="sp" data-tauri-drag-region></span>
          <ToolbarButton
            icon="panel-left"
            label={t('app-sidebar-hide')}
            testid="sidebar-toggle"
            onclick={() => void executeCommand('toggle-sidebar')}
          />
        </div>
        {#if $view === 'docs' && $docsTarget}
          <DocsNav onopenexample={openDocsExample} />
        {:else}
          <Sidebar
            onopenbeside={openRequestBeside}
            onopenwindow={(id) => openInNewWindow({ type: 'request', request_id: id })}
            oncollectiondocs={showDocs}
            onimport={(parent) => (importInto = parent)}
            oncopysnippet={(id) => (snippetOf = id)}
          />
        {/if}
        <GitBar />
      </aside>
    {/if}
    <main class="content" class:over={$view === 'requests'} class:dropping={dropPaths !== null} class:assisting={$assistantOpen}>
      <WindowToolbar
        title={toolbarTitle}
        subtitle={toolbarSubtitle}
        sidebarHidden={!$layout.sidebar_visible}
        lights={platform === 'macos' && !$layout.sidebar_visible}
        ontogglesidebar={() => void executeCommand('toggle-sidebar')}
      >
        {#snippet tabs()}
          {#if $view === 'requests'}<TabBar onopenbeside={openBeside} />{/if}
        {/snippet}
        {#if $view === 'environments'}<EnvActions />{:else if $view === 'docs'}<DocsActions />{:else if $view === 'history'}<HistoryActions />{/if}
      </WindowToolbar>
      {#if $view === 'environments'}
        <ManageEnvironments onclose={() => view.set('requests')} />
      {:else if $view === 'history'}
        <HistoryView />
      {:else if $view === 'docs' && $docsTarget}
        {@const collection = $docsTarget}
        <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
        <div
          class="view"
          data-testid="docs-view"
          role="region"
          aria-label={toolbarTitle}
          onkeydown={(e) => {
            if (e.key === 'Escape' && !e.defaultPrevented) view.set('requests');
          }}
        >
          <CollectionDocs
            collectionId={collection}
            {unsaved}
            onopenrequest={(id) => (view.set('requests'), showRequest(id))}
            onopenexample={openDocsExample}
          />
        </div>
      {:else}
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
      <!-- Closed, the Assistant is not in the page at all. -->
      {#if $assistantOpen}<AssistantPanel subject={assistantSubject} />{/if}
      <!-- Every view keeps the status bar: it holds the workspace switcher. -->
      <StatusBar />
      {#if dropPaths}<DropOverlay paths={dropPaths} />{/if}
    </main>
  {/if}
</div>

<ErrorCard />
<ConfirmDialog />
{#if $templateAsk}
  {@const ask = $templateAsk}
  {@const keys = SAVE_KEYS[ask.kind]}
  <PromptDialog
    open
    titleKey={keys.title}
    labelKey={keys.label}
    okKey={keys.ok}
    cancelKey={keys.cancel}
    value={ask.kind === 'request' ? ask.name : ''}
    onsubmit={(name) => void saveAs(ask, name, false)}
    oncancel={() => askTemplateName(null)}
  />
{/if}
{#if clash}
  {@const { ask, name, error } = clash}
  {@const keys = SAVE_KEYS[ask.kind]}
  <Alert
    titleKey={keys.exists}
    message={tCode(error.code, error.detail ?? {})}
    onclose={() => (clash = null)}
    actions={[
      { labelKey: keys.cancel, variant: 'normal', cancel: true, run: () => (clash = null) },
      { labelKey: keys.replace, variant: 'default', run: () => void saveAs(ask, name, true) },
    ]}
  />
{/if}
<SwitchConfirm />
{#if newWorkspaceOpen}
  <NewWorkspaceSheet
    onclose={() => (newWorkspaceOpen = false)}
    oncreated={() => {
      if (importAfterCreate) importInto = 'Workspace';
      importAfterCreate = false;
    }}
  />
{/if}
<PromptVariablesDialog />
{#if $trustQuestion}
  <TrustAlert trust={$trustQuestion.trust} name={$trustQuestion.name} onanswer={$trustQuestion.answer} />
{/if}
{#if $mcpAsk}
  {#key $mcpAsk.id}<McpAskAlert ask={$mcpAsk} />{/key}
{/if}
{#if $mcpActivityOpen}<McpActivitySheet onclose={() => mcpActivityOpen.set(false)} />{/if}
{#if isMain}<UpdateSheet />{/if}
{#if reviewing}<ItemConfigDialog id={reviewing} section="scripts" onclose={() => (reviewing = null)} />{/if}
{#if cheatsheet}<CheatSheet overrides={$settings?.shortcuts ?? {}} onclose={() => (cheatsheet = false)} />{/if}
{#if cookiesOpen}<CookiesDialog onclose={() => (cookiesOpen = false)} />{/if}
{#if importInto}
  <ImportDialog
    bind:this={importSheet}
    parent={importInto}
    paths={importPaths}
    onclose={() => ((importInto = null), (importPaths = undefined))}
  />
{/if}
{#if onboarding}<Onboarding overrides={$settings?.shortcuts ?? {}} onclose={() => (onboarded = true)} />{/if}
{#if snippetOf}<CodeSnippetDialog id={snippetOf} onclose={() => (snippetOf = null)} />{/if}
{#if savingDraft}
  {@const draft = savingDraft}
  <SaveToCollectionSheet
    name={draft.name}
    parent={draft.parent}
    onsave={async (parent, name) => {
      const saved = await saveDraft(draft.requestId, parent, name);
      if (saved) draft.done(true);
      return saved;
    }}
    onclose={() => {
      draft.done(false);
      savingDraft = null;
    }}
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
  /* Field and icon glyph styles of the window; buttons look like their kit class (components.css), an
     icon button is the kit `.btn.icon` (24 px with its bezel). base.css holds the page-wide rules (body,
     selection, focus ring, motion). */
  :global(button.icon svg) {
    inline-size: var(--s4);
    block-size: var(--s4);
    fill: none;
    stroke: currentColor;
    stroke-width: 1.5;
    stroke-linecap: round;
  }
  /* The look of a bare field; zero specificity, so a kit class (`.search`, `.fld`, `.input`) styles its own. */
  :global(:where(input:not([type='checkbox'], [type='radio']), select, textarea)) {
    padding: var(--s1) var(--s2);
    border: var(--hairline) solid var(--sep);
    border-radius: var(--r-sm);
    background: var(--bg);
  }

  /*
   * The window: a floating sidebar beside the content area. On macOS the window is transparent so the
   * native material shows through the sidebar; the gap around it is painted like the content.
   */
  /* The window frame fills the viewport and never scrolls: fixed to it and clipped, so focus or
     scrollIntoView inside can only move the scrollers within (the toolbar and traffic-light row stay put). */
  .win {
    position: fixed;
    inset: 0;
    overflow: clip;
    display: flex;
    background: var(--bg-app);
  }
  .side {
    flex-grow: 0;
    flex-shrink: 0;
    min-inline-size: calc(var(--s8) * 6);
    max-inline-size: 50vw;
  }
  .content {
    min-block-size: 0;
  }
  /* Over the request panes the content paints above the sidebar's glass shadow, so the panes meet the
     sidebar on a clean edge (Main mockup); the Environments and Docs views keep the shadow on theirs.
     While files are dragged over the window it also places the drop overlay. */
  .content.over,
  .content.dropping,
  .content.assisting {
    position: relative;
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
    /* Clip, not hidden: focus inside never scrolls the pane, only the scrollers in it. */
    overflow: clip;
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
