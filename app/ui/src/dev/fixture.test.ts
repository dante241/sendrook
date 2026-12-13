// Fixture harness: the screen table, every screen module ready on its root in light and dark, the
// locale from `lang` applied before ready, unknown and not-yet-built screens reported on `<html>`,
// and no fixture code in a production build.

import { cleanup, waitFor } from '@testing-library/svelte';
import { afterAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { currentLang, setLang, tCode } from '../lib/i18n';
import { ipc } from '../lib/ipc';
import { calls } from '../test/ipc-mock';

interface FixtureModule {
  FIXTURE_SCREENS: readonly string[] | Record<string, unknown>;
  installFixture(screen: string, theme: 'light' | 'dark'): Promise<void>;
}

// Loaded through a glob so an absent module fails each test on its contract, not the whole file.
const loaded = Object.values(import.meta.glob<FixtureModule>('./fixture.ts', { eager: true }))[0];

function fixture(): FixtureModule {
  expect(loaded?.FIXTURE_SCREENS, 'dev/fixture exports FIXTURE_SCREENS').toBeDefined();
  expect(loaded?.installFixture, 'dev/fixture exports installFixture').toBeTypeOf('function');
  return loaded!;
}

function screenIds(): string[] {
  const s = fixture().FIXTURE_SCREENS;
  return Array.isArray(s) ? [...s] : Object.keys(s);
}

interface ScreenModule {
  default: { root: string; setup(ctx: unknown): Promise<void> };
}

/** Screen modules present on disk, by screen id. */
const MODULES = import.meta.glob<ScreenModule>('./screens/*.ts');
const BUILT = Object.keys(MODULES).map((p) => p.replace(/^\.\/screens\/(.*)\.ts$/, '$1'));
const moduleOf = (screen: string) => MODULES[`./screens/${screen}.ts`]!();

/** The **Màn fixture** table: screen id and the root test id it is ready on. */
const TABLE: [string, string][] = [
  ['main', 'window'],
  ['main-dark', 'window'],
  ['multi-window', 'window'],
  ['auth-types', 'auth-editor'],
  ['editor-details', 'kv-table'],
  ['sidebar-ops', 'sidebar-tree'],
  ['sidebar-filter', 'sidebar-tree'],
  ['workspace-switch', 'ws-menu'],
  ['welcome', 'welcome'],
  ['new-workspace', 'new-workspace-sheet'],
  ['workspace-settings', 'workspaces-window'],
  ['onboarding', 'onboarding'],
  ['error-toast', 'error-card'],
  ['empty-state', 'resp-empty'],
  ['shortcut-sheet', 'cheatsheet-filter'],
  ['palette', 'palette-input'],
  ['environments', 'environments-view'],
  ['settings', 'settings-window'],
  ['cookies', 'cookie-row'],
  ['file-conflict', 'conflict-alert'],
  ['import', 'import-step-review'],
  ['code-snippet', 'snippet-copy'],
  ['docs', 'docs-view'],
  ['prompt-vars', 'prompt-dialog'],
  ['console', 'console-panel'],
  ['ds-controls', 'ds-page'],
  ['ds-components', 'ds-page'],
  ['ds-foundations', 'ds-page'],
  ['history', 'history-view'],
  ['settings-data', 'settings-window'],
  ['save-to-collection', 'save-to-collection'],
  ['drag-drop', 'drop-overlay'],
  ['scripts-tests', 'scripts-panel'],
  ['workspace-trust', 'trust-alert'],
  ['scripts-tests-fail', 'scripts-panel'],
  ['settings-privacy', 'settings-window'],
  ['runner', 'runner-window'],
  ['loadtest', 'loadtest-chart'],
  ['monitor-sheet', 'monitor-sheet'],
  ['loadtest-save', 'loadtest-save-sheet'],
  ['monitor-runs', 'monitor-runs'],
  ['run-record', 'run-record-view'],
];
const TABLE_ROOT = new Map(TABLE);
/** Screens of the table whose module exists. */
const BUILT_SCREENS = TABLE.map(([s]) => s).filter((s) => BUILT.includes(s));

type Fs = {
  mkdtempSync(prefix: string): string;
  readdirSync(path: string, opts: { recursive: true }): string[];
  readFileSync(path: string, encoding: 'utf8'): string;
  statSync(path: string): { isFile(): boolean };
  rmSync(path: string, opts: { recursive: true; force: true }): void;
};
const node = (globalThis as unknown as { process: { getBuiltinModule(id: string): unknown; cwd(): string } }).process;
const fs = node.getBuiltinModule('node:fs') as Fs;
const os = node.getBuiltinModule('node:os') as { tmpdir(): string };
const uiRoot = node.cwd().replace(/\/$/, '');

const MARKER = 'SENDROOK_FIXTURE';

const html = () => document.documentElement;
const before = window.location.href;

function resetPage() {
  cleanup();
  for (const attr of [...html().getAttributeNames()]) {
    if (attr.startsWith('data-') || attr === 'lang' || attr === 'class' || attr === 'style') html().removeAttribute(attr);
  }
  document.body.innerHTML = '<div id="app"></div>';
}

/** Starts the fixture for `search` (`?fixture=…&theme=…&lang=…`) without waiting for it to settle. */
function start(search: string) {
  window.history.replaceState(null, '', `/${search}`);
  const params = new URLSearchParams(search);
  const theme = params.get('theme') === 'dark' ? 'dark' : 'light';
  void fixture()
    .installFixture(params.get('fixture') ?? '', theme)
    .catch(() => undefined);
}

/** What `<html>` and the UI locale held at the moment the screen became ready or failed to build. */
interface Outcome {
  ready: boolean;
  error: string | null;
  uiLang: string;
}

async function outcomeOf(search: string): Promise<Outcome> {
  let seen: Outcome | null = null;
  const snap = () => {
    if (seen) return;
    const ready = html().hasAttribute('data-fixture-ready');
    const error = html().getAttribute('data-fixture-error');
    if (ready || error !== null) seen = { ready, error, uiLang: currentLang() };
  };
  const watch = new MutationObserver(snap);
  watch.observe(html(), { attributes: true });
  try {
    start(search);
    await waitFor(() => expect(seen, 'the screen became ready or reported an error').not.toBeNull(), { timeout: 8000 });
  } finally {
    watch.disconnect();
  }
  return seen!;
}

afterAll(() => {
  window.history.replaceState(null, '', before);
  resetPage();
});

describe('screen table', () => {
  beforeEach(() => resetPage());

  it('FIXTURE_SCREENS is exactly the screen table', () => {
    expect(screenIds().sort()).toEqual(TABLE.map(([s]) => s).sort());
  });

  it('every screen module names the root its table row gives', async () => {
    for (const screen of BUILT_SCREENS) {
      expect((await moduleOf(screen)).default.root, screen).toBe(TABLE_ROOT.get(screen));
    }
  });

  it.for(['light', 'dark'] as const)('every screen module is ready with its root (%s)', { timeout: 600_000 }, async (theme, ctx) => {
    if (BUILT_SCREENS.length === 0) return ctx.skip();
    for (const screen of BUILT_SCREENS) {
      resetPage();
      const out = await outcomeOf(`?fixture=${screen}&theme=${theme}&lang=en`);
      expect(out.error, screen).toBeNull();
      expect(out.ready, screen).toBe(true);
      expect(document.querySelector(`[data-testid="${TABLE_ROOT.get(screen)}"]`), screen).not.toBeNull();
    }
  });

  it('history opens in its artboard state: search "token", Today / Yesterday rows, Compare', async () => {
    resetPage();
    expect((await outcomeOf('?fixture=history&theme=light&lang=en')).ready, 'history').toBe(true);
    const search = document.querySelector<HTMLInputElement>('[data-testid="history-search"] input, input[data-testid="history-search"]');
    expect(search?.value, 'history search').toBe('token');
    expect(calls('history_list').some((a: any) => a.query?.text === 'token'), 'history_list asked with text "token"').toBe(true);
    // historyNow is fixed: the artboard's grouping and times, whatever day the fixture runs on.
    const text = (sel: string) => [...document.querySelectorAll(sel)].map((e) => e.textContent?.replace(/\s+/g, ' ').trim());
    expect(text('[data-testid="history-section"]')).toEqual(['Today', 'Yesterday']);
    const rows = [...document.querySelectorAll('[data-testid="history-row"]')];
    const want: [string, string, string, string][] = [
      ['Login', '23:04', '"access_token": "***"', '200'],
      ['Refresh token', '22:51', '/auth/refresh_token', '401'],
      ['Me', '21:30', 'Authorization: Bearer ***', '200'],
      ['Login', '17:12', '"access_token": "***"', '200'],
      ['Revoke token', '16:40', '/auth/tokens/current', '204'],
    ];
    expect(rows).toHaveLength(want.length);
    want.forEach(([name, time, preview, status], i) => {
      expect(rows[i]!.textContent, `row ${i}`).toContain(name);
      expect(rows[i]!.textContent, `row ${i}`).toContain(time);
      expect(rows[i]!.querySelector('[data-testid="history-row-preview"]')?.textContent, `row ${i}`).toBe(preview);
      expect(rows[i]!.querySelector('[data-testid="history-row-status"]')?.textContent, `row ${i}`).toBe(status);
    });
    expect(document.querySelector('[data-testid="history-compare"]'), 'compare mode').not.toBeNull();
  }, 60_000);

  it('the Me send keeps the artboard text over a token template (D38)', async () => {
    resetPage();
    expect((await outcomeOf('?fixture=history&theme=light&lang=en')).ready, 'history').toBe(true);
    // The row whose text holds the word "Me" (not inside another word such as "Revoke").
    const me = [...document.querySelectorAll<HTMLElement>('[data-testid="history-row"]')].find((r) =>
      [...r.querySelectorAll('*')].some((e) => e.children.length === 0 && e.textContent?.trim() === 'Me'),
    );
    expect(me?.querySelector('[data-testid="history-row-preview"]')?.textContent).toBe('Authorization: Bearer ***');
    const page: any = await ipc.call('history_list', { query: { text: 'token', request_id: null, before: null, limit: 50 } } as never);
    const summary = page.entries.find((e: { request_name: string }) => e.request_name === 'Me');
    const entry: any = await ipc.call('history_get', { id: summary.id } as never);
    const auth = entry.request.headers?.find((h: { key: string }) => h.key === 'Authorization');
    expect(auth?.value).toBe('Bearer {{token}}');
  }, 60_000);

  it('settings-data opens the settings window on its Data section', async () => {
    resetPage();
    expect((await outcomeOf('?fixture=settings-data&theme=light&lang=en')).ready, 'settings-data').toBe(true);
    expect(document.querySelector<HTMLInputElement>('[data-testid="settings-history-days"]')?.value, 'Data pane').toBe('30');
    expect(document.querySelector('[data-testid="settings-data-dir"]'), 'Data pane').not.toBeNull();
    expect(document.querySelector('[data-testid="settings-timeout"]'), 'General pane not shown').toBeNull();
  }, 60_000);

  it.for(['en', 'vi'] as const)('save-to-collection opens the sheet with a place and a name filled in (%s)', { timeout: 60_000 }, async (lang) => {
    resetPage();
    expect(BUILT, 'screens/save-to-collection.ts').toContain('save-to-collection');
    const out = await outcomeOf(`?fixture=save-to-collection&theme=light&lang=${lang}`);
    expect(out.error).toBeNull();
    expect(out.ready).toBe(true);
    const sheet = document.querySelector('[data-testid="save-to-collection"]');
    expect(sheet, 'sheet shown').not.toBeNull();
    expect(sheet!.querySelector('[data-testid="stc-parent"]'), 'place pop-up').not.toBeNull();
    const name = sheet!.querySelector<HTMLInputElement>('[data-testid="stc-name"] input, input[data-testid="stc-name"]');
    expect(name?.value, 'name').not.toBe('');
  });

  it('the responsive gate renders save-to-collection in English and Vietnamese', async () => {
    // The gate is a Node script outside the UI sources Vite serves: Node itself lists its screens.
    const { execFileSync } = node.getBuiltinModule('node:child_process') as {
      execFileSync(cmd: string, args: string[], opts: { encoding: 'utf8' }): string;
    };
    const gate = `${uiRoot}/../../tools/fidelity/responsive.js`;
    const script = `import(${JSON.stringify(gate)}).then((m) => console.log(JSON.stringify(m.SCREENS)))`;
    const SCREENS = JSON.parse(execFileSync('node', ['--input-type=module', '-e', script], { encoding: 'utf8' })) as {
      screen: string;
      lang: string;
    }[];
    const langs = SCREENS.filter((s) => s.screen === 'save-to-collection').map((s) => s.lang);
    expect(langs.sort()).toEqual(['en', 'vi']);
  });
});

describe('locale', () => {
  beforeEach(() => resetPage());

  it('lang=vi is the UI locale when a screen is ready', async (ctx) => {
    if (BUILT_SCREENS.length === 0) return ctx.skip();
    for (const screen of BUILT_SCREENS) {
      resetPage();
      const out = await outcomeOf(`?fixture=${screen}&theme=light&lang=vi`);
      expect(out.ready, screen).toBe(true);
      expect(out.uiLang, screen).toBe('vi');
    }
  }, 600_000);

  it('an unknown lang leaves a screen in en', async (ctx) => {
    if (BUILT_SCREENS.length === 0) return ctx.skip();
    for (const screen of BUILT_SCREENS) {
      // vi first, so en below cannot be left over from an earlier default.
      resetPage();
      await outcomeOf(`?fixture=${screen}&theme=light&lang=vi`);
      resetPage();
      const out = await outcomeOf(`?fixture=${screen}&theme=light&lang=xx`);
      expect(out.ready, screen).toBe(true);
      expect(out.uiLang, screen).toBe('en');
    }
  }, 600_000);
});

describe('sample data', () => {
  it('every engine code it shows has a translation in en and vi', async () => {
    const { fixtureData } = await import('./fixture-data');
    for (const lang of ['en', 'vi'] as const) {
      setLang(lang);
      const data = fixtureData('light', lang);
      const shown = [
        ...data.importPreview.preview.warnings.map((w) => [w.code, w.args] as const),
        [data.error.code, data.error.detail] as const,
      ];
      for (const [code, args] of shown) {
        expect(tCode(code, args as Record<string, string>), `${lang}: ${code}`).not.toBe(code);
      }
    }
    setLang('en');
  });
});

describe('screens that cannot be shown', () => {
  beforeEach(() => resetPage());

  it('an unknown screen marks <html> with unknown-screen and never ready', async () => {
    const out = await outcomeOf('?fixture=nope&theme=light&lang=en');
    expect(out.error).toBe('unknown-screen');
    expect(out.ready).toBe(false);
    await new Promise((r) => setTimeout(r, 300));
    expect(html().hasAttribute('data-fixture-ready')).toBe(false);
    expect(html().getAttribute('data-fixture-error')).toBe('unknown-screen');
  }, 20_000);

  it('the entry on ?fixture=nope marks <html> with unknown-screen', async () => {
    resetPage();
    window.history.replaceState(null, '', '/?fixture=nope&theme=light');
    vi.resetModules();
    await import('../main');
    await waitFor(() => expect(html().getAttribute('data-fixture-error')).toBe('unknown-screen'));
    expect(html().hasAttribute('data-fixture-ready')).toBe(false);
  });

  it('a listed screen without a module marks <html> with screen-not-built', async (ctx) => {
    const missing = screenIds().find((s) => !BUILT.includes(s));
    if (!missing) return ctx.skip();
    const out = await outcomeOf(`?fixture=${missing}&theme=light&lang=en`);
    expect(out.error).toBe('screen-not-built');
    expect(out.ready).toBe(false);
  }, 20_000);
});

describe('production build', () => {
  it('the fixture marker is in the dev sources', () => {
    const dev = `${uiRoot}/src/dev`;
    const sources = fs
      .readdirSync(dev, { recursive: true })
      .map((f) => `${dev}/${f}`)
      .filter((f) => /\.(ts|svelte)$/.test(f) && !f.endsWith('.test.ts') && fs.statSync(f).isFile());
    expect(sources.some((f) => fs.readFileSync(f, 'utf8').includes(MARKER))).toBe(true);
  });

  it('contains no fixture marker', async () => {
    const { build } = await import('vite');
    const outDir = fs.mkdtempSync(`${os.tmpdir()}/sendrook-dist-`);
    try {
      await build({
        root: uiRoot,
        configFile: `${uiRoot}/vite.config.ts`,
        mode: 'production',
        logLevel: 'silent',
        build: { outDir, emptyOutDir: true },
      });
      const files = fs
        .readdirSync(outDir, { recursive: true })
        .map((f) => `${outDir}/${f}`)
        .filter((f) => fs.statSync(f).isFile());
      expect(files.some((f) => f.endsWith('.js')), 'the build wrote scripts').toBe(true);
      expect(files.filter((f) => fs.readFileSync(f, 'utf8').includes(MARKER))).toEqual([]);
    } finally {
      fs.rmSync(outDir, { recursive: true, force: true });
    }
  }, 180_000);
});
