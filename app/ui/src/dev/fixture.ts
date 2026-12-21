// Dev-only fixture mode (`/?fixture=<screen>&theme=light|dark&lang=en|vi`): applies the theme and
// locale, routes IPC to shared sample data and hands the page to the screen's module
// (`screens/<screen>.ts`), which mounts what it shows. `<html data-fixture-ready>` marks the screen
// on display, `data-fixture-error` why it cannot be. Loaded only from the `import.meta.env.DEV`
// branch of `main.ts`, so none of it reaches a production build.

import { mockWindows } from '@tauri-apps/api/mocks';
import { mount, unmount, type Component } from 'svelte';
import { setLang } from '../lib/i18n';
import { setDropBackend } from '../lib/import/drop';
import { setMenuBackend } from '../lib/native-menu';
import { resetGit } from '../lib/stores/git';
import { resetMcpServerStore } from '../lib/stores/mcp-server';
import { phase as updatePhase, update } from '../lib/stores/update';
import { workspace } from '../lib/stores/workspace';
import { mockCommands } from '../test/ipc-mock';
import {
  fixtureData,
  fixtureIpc,
  MAIN_GIT_SCREENS,
  mainGitStatus,
  type FixtureData,
  type FixtureHandlers,
  type FixtureLang,
  type FixtureTheme,
} from './fixture-data';

/** Screens offered, one module each under `screens/`. */
export const FIXTURE_SCREENS = [
  'main',
  'main-dark',
  'multi-window',
  'auth-types',
  'editor-details',
  'sidebar-ops',
  'sidebar-filter',
  'workspace-switch',
  'welcome',
  'new-workspace',
  'workspace-settings',
  'onboarding',
  'error-toast',
  'empty-state',
  'shortcut-sheet',
  'palette',
  'environments',
  'settings',
  'cookies',
  'file-conflict',
  'import',
  'code-snippet',
  'docs',
  'prompt-vars',
  'console',
  'ds-controls',
  'ds-components',
  'ds-foundations',
  'history',
  'settings-data',
  'save-to-collection',
  'drag-drop',
  'scripts-tests',
  'workspace-trust',
  'scripts-tests-fail',
  'settings-privacy',
  'runner',
  'loadtest',
  'monitor-sheet',
  'loadtest-save',
  'monitor-runs',
  'run-record',
  'graphql',
  'realtime',
  'grpc',
  'mcp',
  'realtime-sio',
  'graphql-subscribe',
  'realtime-mqtt',
  'soap',
  'apidesign',
  'apidesign-docs',
  'apidesign-sync',
  'apidesign-name',
  'apidesign-delete',
  'apidesign-mock',
  'git',
  'git-diff',
  'git-branch',
  'extensions',
  'extensions-preview',
  'extensions-template',
  'extensions-no-plugins',
  'auth-plugin-missing',
  'assistant',
  'assistant-checks',
  'assistant-off',
  'assistant-agent',
  'assistant-agent-review',
  'settings-assistant',
  'mcp-activity',
  'mcp-ask',
  'update',
] as const;

export type FixtureScreen = (typeof FIXTURE_SCREENS)[number];

export interface FixtureContext {
  /** This screen's copy of the shared sample data. */
  data: FixtureData;
  /** Serves IPC from the sample data with `handlers` on top; call it before `mount`. */
  mockIpc(handlers: FixtureHandlers): void;
  /** Mounts `component` with `props` into the page. */
  mount<Props extends Record<string, any>>(component: Component<Props>, props: Props): void;
  theme: FixtureTheme;
  lang: FixtureLang;
}

/** What `screens/<screen>.ts` exports by default. */
export interface FixtureScreenModule {
  /** Test id of the element whose presence means the screen is on display. */
  root: string;
  setup(ctx: FixtureContext): Promise<void>;
}

const SCREEN_MODULES = import.meta.glob<{ default: FixtureScreenModule }>('./screens/*.ts');

/** Marks a page booted in fixture mode (window title); never present in a production bundle. */
const MARKER = 'SENDROOK_FIXTURE';

/** How long a screen may take to show its root. */
const ROOT_TIMEOUT_MS = 10_000;

/** Bumped by every install, so work left over from an earlier install stops acting. */
let generation = 0;
/** Components mounted by the current install. */
let mounted: Record<string, any>[] = [];

function fail(reason: 'unknown-screen' | 'screen-not-built' | 'root-missing', message: string): never {
  document.documentElement.setAttribute('data-fixture-error', reason);
  throw new Error(message);
}

async function rootShown(root: string, current: number): Promise<boolean> {
  const end = Date.now() + ROOT_TIMEOUT_MS;
  while (Date.now() < end) {
    if (current !== generation) return false;
    if (document.querySelector(`[data-testid="${root}"]`)) return true;
    await new Promise((r) => setTimeout(r, 20));
  }
  return false;
}

/** How long a screen's opening animations may run before it counts as ready anyway. */
const ANIMATION_TIMEOUT_MS = 2_000;

/** Waits for the animations and transitions running now (a sheet sliding in) to end; endless ones are left out. */
async function animationsDone(): Promise<void> {
  const running = (document.getAnimations?.() ?? []).filter((a) => Number.isFinite(Number(a.effect?.getComputedTiming().endTime)));
  if (running.length === 0) return;
  const ended = Promise.all(running.map((a) => a.finished.catch(() => undefined)));
  await Promise.race([ended, new Promise((r) => setTimeout(r, ANIMATION_TIMEOUT_MS))]);
}

/**
 * Shows fixture `screen` in `theme`, with the locale from the page's `lang` parameter (`vi`, else
 * `en`). An unknown screen or one without a module fails, marked on `<html>`. Once the screen is
 * mounted the returned promise never settles: the screen owns the page, so the entry mounts nothing else.
 */
export async function installFixture(screen: string, theme: FixtureTheme): Promise<void> {
  const current = ++generation;
  for (const c of mounted) void unmount(c);
  mounted = [];
  const html = document.documentElement;
  html.removeAttribute('data-fixture-ready');
  html.removeAttribute('data-fixture-error');
  document.title = `${MARKER} ${screen} (${theme})`;

  if (!(FIXTURE_SCREENS as readonly string[]).includes(screen)) {
    fail('unknown-screen', `Unknown fixture screen "${screen}". Valid screens: ${FIXTURE_SCREENS.join(', ')}`);
  }

  const lang: FixtureLang = new URLSearchParams(window.location.search).get('lang') === 'vi' ? 'vi' : 'en';
  setLang(lang);
  html.lang = lang;
  html.dataset.theme = theme;
  // The macOS look of the mockups (retina hairlines, translucent sidebar); a browser has no native material
  // behind the transparent macOS window, so the window is painted with the content colour, as in the mockups.
  html.style.setProperty('--bg-app', 'var(--bg)');

  const data = fixtureData(theme, lang);
  if (MAIN_GIT_SCREENS.includes(screen)) data.git = mainGitStatus();
  const mockIpc = (handlers: FixtureHandlers) => mockCommands({ ...fixtureIpc(data), ...handlers } as never);
  // Every screen starts from a fresh page's state, whatever an earlier install left open.
  workspace.reset();
  resetGit();
  resetMcpServerStore();
  update.set(null);
  updatePhase.set('idle');
  mockIpc({});
  mockWindows('main');
  setMenuBackend(async () => {});
  // No OS drags unless a screen plays one (`screens/import.ts`, `screens/drag-drop.ts`).
  setDropBackend(async () => () => {});

  const load = SCREEN_MODULES[`./screens/${screen}.ts`];
  if (!load) fail('screen-not-built', `Fixture screen "${screen}" has no module src/dev/screens/${screen}.ts yet`);
  const module = (await load()).default;
  if (current !== generation) return new Promise(() => {});

  const target = document.getElementById('app') ?? document.body;
  await module.setup({
    data,
    mockIpc,
    mount: (component, props) => {
      if (current === generation) mounted.push(mount(component, { target, props }));
    },
    theme,
    lang,
  });

  if (!(await rootShown(module.root, current))) {
    if (current === generation) fail('root-missing', `Fixture screen "${screen}" never showed [data-testid="${module.root}"]`);
    return new Promise(() => {});
  }
  // Opening animations end, then two frames let layout and fonts settle before a screenshot is taken.
  await animationsDone();
  await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
  if (current === generation) html.setAttribute('data-fixture-ready', '');
  return new Promise(() => {});
}
