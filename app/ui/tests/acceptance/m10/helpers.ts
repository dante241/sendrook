// Helpers of the Git acceptance files. They provide the "Fixture GUI" Git data as mocked IPC: the `git`
// screen (branch `feature/orders-v2` ↑1 ↓2, a merge from `origin/main`, one conflicted request, four changes,
// three branches, three commits) and the main window status (`main` ↑1, two changed files). They also render
// the Git window at `?view=git`, boot the main window over the shared harness, send backend `git://changed`
// and focus events, load the git store when a test runs (so these files list before it exists), and look
// things up by `data-testid`, role and Fluent text only.

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { expect } from 'vitest';
import type { Component } from 'svelte';
import type { CommandId } from '../../../src/lib/commands';
import { setLang } from '../../../src/lib/i18n';
import { setMenuBackend, type MenuEntry } from '../../../src/lib/native-menu';
import { notify } from '../../../src/lib/stores/notify';
import { settings as settingsStore } from '../../../src/lib/stores/settings';
import { calls, emitEvent, mockCommands, setWindowLabel } from '../../../src/test/ipc-mock';
import { ID, appInfo, bootWorkspace, errorInfo, request, tr, userSettings, type Json, type World } from '../harness';
import { all, find, one, settle, text, textNodes } from '../m9a/helpers';

export { ID, all, errorInfo, find, one, settle, text, textNodes, tr, type Json };

type Handler = (args: Json) => unknown;

/** `git-open` before the catalog knows it (a cast keeps this file compiling until then). */
export const GIT_OPEN = 'git-open' as string as CommandId;

/** Arguments of every call of `cmd` since the last mock, oldest first. */
export function callsOf(cmd: string): Json[] {
  return calls(cmd as never) as Json[];
}

// ---------------------------------------------------------------- fixture GUI

export const GIT_LABEL = 'git-01HXACCEPTM100000000000GIT';
export const BRANCH = 'feature/orders-v2';
export const CONFLICT_PATH = 'orders/create-order.req.yaml';
/** The Changes paths of the `git` screen, in fixture order. */
export const CHANGE_PATHS = ['demo/post-json.req.yaml', 'users-api/create-user.req.yaml', 'environments/dev.env.yaml', 'legacy/old-login.req.yaml'];
export const DIFF_TEXT = '@@ -1,2 +1,2 @@\n a\n-b\n+c\n';
const HOUR = 3_600_000;

export function gitFile(path: string, state: string, staged: boolean, unstaged: boolean, patch: Json = {}): Json {
  return { path, from: null, state, staged, unstaged, item: null, ...patch };
}

export function merge(patch: Json = {}): Json {
  return { theirs: 'origin/main', remote: 'origin', commits: 2, ...patch };
}

export function gitRepo(patch: Json = {}): Json {
  return { branch: BRANCH, head: '9de62d2', upstream: 'origin/main', ahead: 1, behind: 2, merging: merge(), ...patch };
}

/** The four Changes files of the `git` screen. */
export function changeFiles(): Json[] {
  return [
    gitFile(CHANGE_PATHS[0], 'modified', true, false),
    gitFile(CHANGE_PATHS[1], 'new', true, false),
    gitFile(CHANGE_PATHS[2], 'modified', false, true),
    gitFile(CHANGE_PATHS[3], 'deleted', false, true),
  ];
}

/** `git_status` of the `git` screen: merging, one conflicted request and four changes. */
export function gitStatus(patch: Json = {}): Json {
  return {
    available: true,
    repo: gitRepo(),
    files: [gitFile(CONFLICT_PATH, 'conflicted', false, true), ...changeFiles()].sort((a, b) => (a.path < b.path ? -1 : 1)),
    items: [],
    ...patch,
  };
}

/** The `git` screen without the merge and the conflict (a plain commit is possible). */
export function cleanStatus(patch: Json = {}): Json {
  return gitStatus({ repo: gitRepo({ merging: null }), files: changeFiles(), ...patch });
}

/** `git_status` of the main window: `main` ↑1, two changed files, `List users` modified and `Stats` new. */
export function mainStatus(patch: Json = {}): Json {
  return {
    available: true,
    repo: { branch: 'main', head: '5c70b64', upstream: 'origin/main', ahead: 1, behind: 0, merging: null },
    files: [gitFile('collections/users/list.req.yaml', 'modified', false, true, { item: ID.list }), gitFile('collections/admin/stats.req.yaml', 'new', false, true, { item: ID.stats })],
    items: [
      { id: ID.list, mark: 'modified' },
      { id: ID.stats, mark: 'new' },
    ],
    ...patch,
  };
}

export const NO_REPO: Json = { available: true, repo: null, files: [], items: [] };

export function gitBranches(): Json[] {
  return [
    { name: BRANCH, current: true, upstream: 'origin/main', ahead: 1, behind: 2 },
    { name: 'main', current: false, upstream: 'origin/main', ahead: 0, behind: 0 },
    { name: 'release/1.4', current: false, upstream: null, ahead: 0, behind: 0 },
  ];
}

/** `git_log` of the fixture GUI, newest first, aged 2 h, 5 h and 1 d from now. */
export function gitLog(): Json[] {
  const now = Date.now();
  return [
    { id: '9de62d2'.padEnd(40, '0'), short: '9de62d2', summary: 'chore: rename staging host', author: 'an', mine: false, time_ms: now - 2 * HOUR },
    { id: 'f690551'.padEnd(40, '0'), short: 'f690551', summary: 'feat: orders v2 requests', author: 'Ada', mine: true, time_ms: now - 5 * HOUR },
    { id: '5c70b64'.padEnd(40, '0'), short: '5c70b64', summary: 'docs: Users API overview', author: 'minh', mine: false, time_ms: now - 24 * HOUR },
  ];
}

/** Field keys of the fixture conflict, in order. */
export const FIELDS = ['url', 'headers.Idempotency-Key', 'body.currency', 'settings.timeout'];

/** `git_conflict(CONFLICT_PATH)` of the fixture GUI. */
export function gitConflict(patch: Json = {}): Json {
  return {
    path: CONFLICT_PATH,
    item: ID.login,
    base: request(ID.login, 'Create order', 'POST', '{{baseUrl}}/orders'),
    ours: request(ID.login, 'Create order', 'POST', '{{baseUrl}}/v2/orders'),
    theirs: request(ID.login, 'Create order', 'POST', '{{baseUrl}}/orders'),
    fields: [
      { key: 'url', ours: '{{baseUrl}}/v2/orders', theirs: '{{baseUrl}}/orders' },
      { key: 'headers.Idempotency-Key', ours: '{{$uuid}}', theirs: null },
      { key: 'body.currency', ours: '"VND"', theirs: '"USD"' },
      { key: 'settings.timeout', ours: null, theirs: '5000' },
    ],
    ours_text: 'name: Create order\nurl: "{{baseUrl}}/v2/orders"\n',
    theirs_text: 'name: Create order\nurl: "{{baseUrl}}/orders"\n',
    ...patch,
  };
}

export function gitCommit(message: string): Json {
  return { id: 'abcdef1'.padEnd(40, '0'), short: 'abcdef1', summary: message.split('\n')[0], author: 'Ada', mine: true, time_ms: Date.now() };
}

/** The Git commands of the fixture GUI. */
export function gitHandlers(): Record<string, Handler> {
  return {
    git_status: () => gitStatus(),
    git_branches: () => gitBranches(),
    git_log: () => gitLog(),
    git_diff: ({ path, staged }) => ({ path, staged, binary: false, text: DIFF_TEXT }),
    git_conflict: () => gitConflict(),
    git_stage: () => null,
    git_unstage: () => null,
    git_commit: ({ message }) => gitCommit(message),
    git_switch: () => null,
    git_sync: () => null,
    git_cancel: () => true,
    git_resolve: () => null,
    git_merge_abort: () => null,
    git_init: () => null,
    window_open_git: () => GIT_LABEL,
  };
}

// ---------------------------------------------------------------- store

/** The part of `lib/stores/git.ts` these files drive directly. */
export interface GitStore {
  loadGit(): Promise<void>;
  followGit(): Promise<() => void>;
  resetGit(): void;
}

const STORE = '../../../src/lib/stores/git';
const WINDOW = '../../../src/GitWindow.svelte';
const PROMPT = '../../../src/lib/ui/PromptDialog.svelte';
const BRIDGE = '../../../src/lib/menu-bridge';

/** The git store module, resolved when a test runs. */
export async function gitStore(): Promise<GitStore> {
  return (await import(/* @vite-ignore */ STORE)) as GitStore;
}

/** `startGitMenuBridge` of `lib/menu-bridge.ts`, resolved when a test runs. */
export async function gitMenuBridge(): Promise<() => Promise<() => void>> {
  const mod = (await import(/* @vite-ignore */ BRIDGE)) as Record<string, unknown>;
  const start = mod.startGitMenuBridge;
  if (typeof start !== 'function') throw new Error('lib/menu-bridge.ts has no startGitMenuBridge');
  return start as () => Promise<() => void>;
}

/** The `PromptDialog` kit component, resolved when a test runs. */
export async function promptDialog(): Promise<Component<Json>> {
  return ((await import(/* @vite-ignore */ PROMPT)) as { default: Component<Json> }).default;
}

// ---------------------------------------------------------------- Git window

export interface GitOptions {
  lang?: 'en' | 'vi';
  /** Replacing / extra command handlers. */
  handlers?: Record<string, Handler>;
}

/** Every native menu the window asked for since it opened, oldest first. */
export const shown: MenuEntry[][] = [];
let stopBridge: (() => void) | null = null;

/**
 * Renders the Git window at `?view=git` over the fixture GUI and waits for its first `git_status`.
 * Commands the fixture does not list answer `null` so the test is about Git, not about the shell.
 */
export async function openGit(opts: GitOptions = {}): Promise<void> {
  const lang = opts.lang ?? 'en';
  setLang(lang);
  settingsStore.reset();
  notify.clear();
  shown.length = 0;
  setMenuBackend(async (items) => {
    shown.push(items);
  });
  (await gitStore()).resetGit();
  const table: Record<string, Handler> = {
    app_info: () => appInfo({ platform: 'macos' }),
    settings_get: () => ({ settings: userSettings({ onboarding_seen: true, language: lang }), revision: 0 }),
    ...gitHandlers(),
    ...opts.handlers,
  };
  const handlers = new Proxy(table, {
    get: (t, k) => (typeof k === 'string' && !(k in t) ? () => null : t[k as string]),
  });
  setWindowLabel(GIT_LABEL);
  mockCommands(handlers as never);
  window.history.replaceState(null, '', '/?view=git');
  const GitWindow = ((await import(/* @vite-ignore */ WINDOW)) as { default: Component }).default;
  render(GitWindow);
  await waitFor(() => expect(callsOf('git_status').length).toBeGreaterThan(0));
}

/** Starts the Git window's menu bridge (stopped by `closeGit`). */
export async function startBridge(): Promise<void> {
  stopBridge = await (await gitMenuBridge())();
}

/** Unmounts the Git window (an `afterEach`). */
export async function closeGit(): Promise<void> {
  stopBridge?.();
  stopBridge = null;
  setMenuBackend(null);
  cleanup();
  window.history.replaceState(null, '', '/');
  await settle(30);
}

/** A menu item clicked while the Git window is focused. */
export function menu(command: string): Promise<void> {
  return emitEvent('menu://command', { command }, GIT_LABEL);
}

// ---------------------------------------------------------------- main window

/** Boots the main window with the default workspace and the main Git status (`handlers` win). */
export async function bootMain(handlers: Record<string, Handler> = {}, patch: Partial<World> = {}) {
  (await gitStore()).resetGit();
  return bootWorkspace({
    ...patch,
    handlers: { git_status: () => mainStatus(), git_init: () => null, window_open_git: () => GIT_LABEL, ...patch.handlers, ...handlers },
  });
}

// ---------------------------------------------------------------- events

/** `git://changed` from the engine to window `label`. */
export function gitChanged(status: Json, label: string): Promise<void> {
  return emitEvent('git://changed', status, label);
}

/** The window gains focus (Tauri focus event and the DOM one). */
export async function focusWindow(): Promise<void> {
  await emitEvent('tauri://focus', null);
  window.dispatchEvent(new Event('focus'));
  await settle(10);
}

// ---------------------------------------------------------------- DOM

/** The `git-change-row` of `path`. */
export function changeRow(path: string): HTMLElement {
  const r = all('git-change-row').find((x) => x.dataset.path === path);
  if (!r) throw new Error(`no git-change-row ${path} in ${JSON.stringify(all('git-change-row').map((x) => x.dataset.path))}`);
  return r;
}

/** The checkbox `git-stage` of a change row (the testid on the input or around it). */
export function stageBox(row: HTMLElement): HTMLInputElement {
  const el = one('git-stage', row);
  const box = el instanceof HTMLInputElement ? el : el?.querySelector<HTMLInputElement>('input[type="checkbox"]');
  if (!box) throw new Error(`no git-stage in ${row.dataset.path}`);
  return box;
}

/** The `<textarea>` behind `git-commit-message`. */
export async function messageBox(): Promise<HTMLTextAreaElement> {
  const el = await find('git-commit-message');
  const ta = el instanceof HTMLTextAreaElement ? el : el.querySelector('textarea');
  if (!ta) throw new Error('git-commit-message is not a textarea');
  return ta;
}

export async function typeMessage(value: string): Promise<HTMLTextAreaElement> {
  const ta = await messageBox();
  await fireEvent.input(ta, { target: { value } });
  return ta;
}

/** The native `<select>` of `el` (itself or the one inside it). */
export function selectOf(el: HTMLElement): HTMLSelectElement {
  const s = el instanceof HTMLSelectElement ? el : el.querySelector('select');
  if (!s) throw new Error(`${el.dataset.testid} has no <select>`);
  return s;
}

export function optionTexts(el: HTMLElement): string[] {
  return Array.from(selectOf(el).options).map((o) => text(o));
}

/** Picks the option labelled `label` of a pop-up button. */
export async function chooseText(el: HTMLElement, label: string): Promise<void> {
  const select = selectOf(el);
  const opt = Array.from(select.options).find((o) => text(o) === label);
  if (!opt) throw new Error(`no option ${label} in ${JSON.stringify(optionTexts(el))}`);
  select.value = opt.value;
  await fireEvent.change(select, { target: { value: opt.value } });
}

/** Runs the native menu item labelled `label` of the latest menu. */
export async function runMenuItem(label: string): Promise<void> {
  const item = await waitFor(() => {
    const items = shown.at(-1) ?? [];
    const i = items.find((x) => 'label' in x && x.label === label);
    if (!i || !('action' in i)) throw new Error(`no menu item ${label} in ${JSON.stringify(items.map((x) => ('label' in x ? x.label : '-')))}`);
    return i;
  });
  await item.action();
}

/** Picks Push / Pull / Fetch (`key`) in `git-sync`, whether it is a pop-up, a set of buttons or a menu button. */
export async function pickSync(key: string): Promise<void> {
  const el = await find('git-sync');
  const label = tr('en', key);
  const select = el instanceof HTMLSelectElement ? el : el.querySelector('select');
  if (select) return chooseText(select, label);
  const buttons = [...(el instanceof HTMLButtonElement ? [el] : []), ...Array.from(el.querySelectorAll('button'))];
  const button = buttons.find((b) => text(b) === label);
  if (button) {
    await fireEvent.click(button);
    return;
  }
  const before = shown.length;
  await fireEvent.click(el);
  await waitFor(() => expect(shown.length).toBeGreaterThan(before));
  await runMenuItem(label);
}

/** Whether a control (or every control inside it) is disabled. */
export function isDisabled(el: HTMLElement | null): boolean {
  if (!el) throw new Error('no control');
  if ((el as HTMLButtonElement).disabled === true || el.getAttribute('aria-disabled') === 'true') return true;
  const inner = Array.from(el.querySelectorAll<HTMLElement>('button, select, input, textarea'));
  return inner.length > 0 && inner.every((c) => (c as HTMLButtonElement).disabled === true || c.getAttribute('aria-disabled') === 'true');
}

/** Accessible name of a form control: `aria-label`, `aria-labelledby` or its `<label>`. */
export function nameOf(el: HTMLElement): string {
  const aria = el.getAttribute('aria-label');
  if (aria) return aria;
  const by = el.getAttribute('aria-labelledby');
  if (by)
    return by
      .split(/\s+/)
      .map((id) => text(document.getElementById(id)))
      .join(' ');
  const labels = (el as HTMLInputElement).labels;
  return labels && labels.length ? text(labels[0]) : '';
}

/** The `tree-row-git` mark of a sidebar row, or null. */
export function markOf(row: HTMLElement): HTMLElement | null {
  return row.querySelector<HTMLElement>('[data-testid="tree-row-git"]');
}

/** The en/vi text of error `code` (`errors.ftl`, `.` → `-`). */
export function codeText(lang: string, code: string, args: Record<string, string | number> = {}): string {
  return tr(lang, code.replace('.', '-'), args);
}
