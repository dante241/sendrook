// Fixture harness: the screen table, every screen module ready on its root in light and dark, the
// locale from `lang` applied before ready, unknown and not-yet-built screens reported on `<html>`,
// and no fixture code in a production build; the GraphQL and Realtime screens with their fidelity
// pairs, responsive entries and sample data (AC-26.c, AC-26.d); the gRPC and MCP screens with their
// fidelity pairs, responsive entries and fake IPC (AC-23.b–d, AC-24); the MQTT and SOAP screens with their
// responsive entries, sample data and fake IPC, and no `phase: "M8B"` mask left (AC-26.b–d); the API Design
// screens with their fidelity pairs, the exempt mock areas, no M9 phase mask and their responsive entries
// (AC-32.c, AC-33.a); the Git screens with their fidelity pairs, the Git window state of the artboard, the
// main window's Git status, no M10 phase mask and their responsive entries (AC-28); the Extensions screen in the
// artboard's Cognito state, its fidelity pairs scored on four regions with nothing exempt, the auth-types screen
// offering the Cognito plugin type with no M11 phase mask left, and the responsive entries of the Extensions and
// plugin screens (AC-36); the Assistant screens in the artboard's state, their fidelity pairs scored on the four
// panel regions, the D67 toolbar masks, the D39 Settings row mask and their responsive entries (AC-29, AC-30).

import { cleanup, waitFor } from '@testing-library/svelte';
import { afterAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { currentLang, setLang, t, tCode } from '../lib/i18n';
import { ipc } from '../lib/ipc';
import { calls, emitEvent } from '../test/ipc-mock';

// Every event a fixture screen emits, whether or not a listener is registered yet.
vi.mock('../test/ipc-mock', async (importOriginal) => {
  const real = await importOriginal<typeof import('../test/ipc-mock')>();
  return { ...real, emitEvent: vi.fn(real.emitEvent) };
});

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
  ['graphql', 'request-pane'],
  ['realtime', 'request-pane'],
  ['grpc', 'request-pane'],
  ['mcp', 'request-pane'],
  ['realtime-sio', 'request-pane'],
  ['graphql-subscribe', 'request-pane'],
  ['realtime-mqtt', 'request-pane'],
  ['soap', 'request-pane'],
  ['apidesign', 'spec-problems'],
  ['apidesign-docs', 'spec-docs'],
  ['apidesign-sync', 'spec-sync-sheet'],
  ['apidesign-name', 'spec-name-sheet'],
  ['apidesign-delete', 'spec-delete-sheet'],
  ['apidesign-mock', 'mock-bar'],
  ['git', 'git-window'],
  ['git-diff', 'git-window'],
  ['git-branch', 'prompt-dialog'],
  ['extensions', 'ext-plugin-permissions'],
  ['extensions-preview', 'ext-preview-sheet'],
  ['extensions-template', 'ext-template-preview'],
  ['extensions-no-plugins', 'ext-gallery'],
  ['auth-plugin-missing', 'auth-plugin-banner'],
  ['assistant', 'assistant-artifact'],
  ['assistant-checks', 'assistant-artifact'],
  ['assistant-off', 'assistant-off'],
  ['assistant-agent', 'assistant-agent-step'],
  ['assistant-agent-review', 'assistant-agent-review'],
  ['settings-assistant', 'settings-assistant'],
  ['mcp-activity', 'mcp-activity-sheet'],
  ['mcp-ask', 'mcp-ask-alert'],
  ['update', 'update-sheet'],
];
const TABLE_ROOT = new Map(TABLE);
/** Screens of the table whose module exists. */
const BUILT_SCREENS = TABLE.map(([s]) => s).filter((s) => BUILT.includes(s));

type Fs = {
  mkdtempSync(prefix: string): string;
  readdirSync(path: string, opts: { recursive: true }): string[];
  readFileSync(path: string, encoding: 'utf8'): string;
  readFileSync(path: string): Uint8Array;
  statSync(path: string): { isFile(): boolean };
  rmSync(path: string, opts: { recursive: true; force: true }): void;
};
const node = (globalThis as unknown as { process: { getBuiltinModule(id: string): unknown; cwd(): string } }).process;
const fs = node.getBuiltinModule('node:fs') as Fs;
const os = node.getBuiltinModule('node:os') as { tmpdir(): string };
const uiRoot = node.cwd().replace(/\/$/, '');
const repo = `${uiRoot}/../..`;

/** The responsive gate's screen list, read by Node itself (the gate lives outside the UI sources Vite serves). */
function responsiveScreens(): { id: string; screen: string; theme: string; lang: string }[] {
  const { execFileSync } = node.getBuiltinModule('node:child_process') as {
    execFileSync(cmd: string, args: string[], opts: { encoding: 'utf8' }): string;
  };
  const gate = `${repo}/tools/fidelity/responsive.js`;
  // A bare Windows path is not a valid module specifier, so import through a file: URL.
  const script = `import('node:url').then((u) => import(u.pathToFileURL(${JSON.stringify(gate)}).href)).then((m) => console.log(JSON.stringify(m.SCREENS)))`;
  return JSON.parse(execFileSync('node', ['--input-type=module', '-e', script], { encoding: 'utf8' }));
}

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

  // The first test to import every screen module: it pays for their cold transform.
  it('every screen module names the root its table row gives', async () => {
    for (const screen of BUILT_SCREENS) {
      expect((await moduleOf(screen)).default.root, screen).toBe(TABLE_ROOT.get(screen));
    }
  }, 60_000);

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
    const langs = responsiveScreens()
      .filter((s) => s.screen === 'save-to-collection')
      .map((s) => s.lang);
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

describe('GraphQL and Realtime screens', () => {
  type Mask = { phase?: string; reason?: string };
  type Pair = { id: string; screen: string; theme: string; artboard: string; regions?: unknown[]; masks: Mask[] } & Record<string, unknown>;
  const pairs = (): Pair[] => JSON.parse(fs.readFileSync(`${repo}/tools/fidelity/screens.json`, 'utf8'));

  /** Every object in `v`, nested ones included (pairs, regions, masks, exempt areas). */
  function objects(v: unknown, out: Record<string, unknown>[] = []): Record<string, unknown>[] {
    if (Array.isArray(v)) v.forEach((x) => objects(x, out));
    else if (v && typeof v === 'object') {
      out.push(v as Record<string, unknown>);
      Object.values(v).forEach((x) => objects(x, out));
    }
    return out;
  }

  const NEW_PAIRS: [id: string, screen: string, theme: string, ref: string][] = [
    ['graphql-light', 'graphql', 'light', 'GraphQL'],
    ['graphql-dark', 'graphql', 'dark', 'GraphQLDark'],
    ['realtime-light', 'realtime', 'light', 'Realtime'],
    ['realtime-dark', 'realtime', 'dark', 'RealtimeDark'],
  ];

  it.for(NEW_PAIRS)('screens.json pairs %s with its screen, theme and 1440×900 reference', ([id, screen, theme, ref]) => {
    const pair = pairs().find((p) => p.id === id);
    expect(pair, id).toBeDefined();
    expect([pair!.screen, pair!.theme]).toEqual([screen, theme]);
    expect(pair!.artboard).toBe(`tools/fidelity/refs/${ref}.png`);
    const keys = ['id', 'screen', 'theme', 'lang', 'artboard', 'note', 'regions', 'exempt', 'masks'];
    expect(
      Object.keys(pair!).filter((k) => !keys.includes(k)),
      'keys outside the existing pair keys',
    ).toEqual([]);
    expect(pair!.regions?.length ?? 0, 'scored regions').toBeGreaterThan(0);
    // PNG signature, then IHDR width and height (big-endian) at bytes 16..24.
    const png = fs.readFileSync(`${repo}/${pair!.artboard}`);
    expect([...png.subarray(1, 4)].map((b) => String.fromCharCode(b)).join('')).toBe('PNG');
    const view = new DataView(png.buffer, png.byteOffset, png.byteLength);
    expect([view.getUint32(16), view.getUint32(20)]).toEqual([1440, 900]);
  });

  it('AC-26.c: masks of the four new pairs carry only the allowed phases, each with a reason', () => {
    // This phase's own reasons, or the user decisions shipped before M7A that main-light masks with.
    const allowed = [
      ...['native', 'M7A-D18', 'M7A-D20', 'M7A-D21', 'M7A-D23', 'M7B'],
      ...['D57', 'D59', 'D62', 'D64', 'D63', 'D65', 'D70', 'D73', 'D39', 'D67', 'M12B'],
    ];
    const ids = NEW_PAIRS.map(([id]) => id);
    const masks = pairs()
      .filter((p) => ids.includes(p.id))
      .flatMap((p) => p.masks.map((m) => ({ pair: p.id, ...m })));
    expect(
      masks.filter((m) => !allowed.includes(m.phase ?? '')),
      'masks outside the allowed phases',
    ).toEqual([]);
    expect(
      masks.filter((m) => !m.reason),
      'masks without a reason',
    ).toEqual([]);
  });

  it('AC-23.d: no `phase: "M7"` or `phase: "M7B"` mask is left', () => {
    const all = objects(pairs());
    expect(all.filter((o) => o.phase === 'M7').map((o) => o.reason)).toEqual([]);
    expect(all.filter((o) => o.phase === 'M7B').map((o) => o.reason)).toEqual([]);
  });

  it('the responsive gate renders graphql and realtime in English and Vietnamese', () => {
    const got = responsiveScreens()
      .filter((s) => ['graphql', 'graphql-vi', 'realtime', 'realtime-vi'].includes(s.id))
      .map(({ id, screen, lang }) => ({ id, screen, lang }));
    expect(got).toEqual(
      expect.arrayContaining([
        { id: 'graphql', screen: 'graphql', lang: 'en' },
        { id: 'graphql-vi', screen: 'graphql', lang: 'vi' },
        { id: 'realtime', screen: 'realtime', lang: 'en' },
        { id: 'realtime-vi', screen: 'realtime', lang: 'vi' },
      ]),
    );
    expect(got).toHaveLength(4);
  });

  it('the sample tree lists Protocols with their request kinds', async () => {
    const { fixtureData } = await import('./fixture-data');
    const protocols = fixtureData('light', 'en').tree.nodes.find((n) => n.name === 'Protocols');
    expect(protocols?.children.map((c) => [c.name, c.request_kind])).toEqual([
      ['Countries', 'graphql'],
      ['Chat stream', 'websocket'],
      ['Live prices', 'sse'],
      ['Sensors', 'mqtt'],
      ['Notifications', 'socketio'],
      ['CurrencyConverter', 'soap'],
      ['Greeter.SayHello', 'grpc'],
      ['Local tools', 'mcp'],
    ]);
  });

  it('graphql serves the schema fetched at 23:01 local time', async () => {
    resetPage();
    expect((await outcomeOf('?fixture=graphql&theme=light&lang=en')).ready, 'graphql').toBe(true);
    const { fixtureData } = await import('./fixture-data');
    const protocols = fixtureData('light', 'en').tree.nodes.find((n) => n.name === 'Protocols');
    const countries = protocols?.children.find((c) => c.name === 'Countries');
    expect(countries, 'Countries in the tree').toBeDefined();
    const info: any = await ipc.call('graphql_schema', { id: countries!.id, refresh: false } as never);
    expect(info.fetched_unix_ms).toBe(new Date(2026, 11, 13, 23, 1).getTime());
  }, 60_000);

  it('realtime emits its log on session:// from 23:11:02.114 local time', async () => {
    resetPage();
    vi.mocked(emitEvent).mockClear();
    expect((await outcomeOf('?fixture=realtime&theme=light&lang=en')).ready, 'realtime').toBe(true);
    const stamps = () =>
      vi
        .mocked(emitEvent)
        .mock.calls.filter(([name]) => name.startsWith('session://'))
        .map(([, payload]) => payload as { type?: string; at_unix_us?: number })
        .filter((p) => p.type === 'message')
        .map((p) => p.at_unix_us!);
    await waitFor(() => expect(stamps().length, 'session:// message events').toBeGreaterThan(0), { timeout: 8000 });
    expect(Math.min(...stamps())).toBe(new Date(2026, 11, 13, 23, 11, 2, 114).getTime() * 1000);
  }, 60_000);
});

describe('gRPC and MCP screens', () => {
  type Mask = { phase?: string; reason?: string };
  type Pair = { id: string; screen: string; theme: string; artboard: string; regions?: unknown[]; masks: Mask[] } & Record<string, unknown>;
  const pairs = (): Pair[] => JSON.parse(fs.readFileSync(`${repo}/tools/fidelity/screens.json`, 'utf8'));

  const NEW_PAIRS: [id: string, screen: string, theme: string, ref: string][] = [
    ['grpc-light', 'grpc', 'light', 'Grpc'],
    ['mcp-light', 'mcp', 'light', 'McpClient'],
  ];

  it.for(NEW_PAIRS)('AC-23.b: screens.json pairs %s with its screen, theme and 1440×900 reference', ([id, screen, theme, ref]) => {
    const pair = pairs().find((p) => p.id === id);
    expect(pair, id).toBeDefined();
    expect([pair!.screen, pair!.theme]).toEqual([screen, theme]);
    expect(pair!.artboard).toBe(`tools/fidelity/refs/${ref}.png`);
    const keys = ['id', 'screen', 'theme', 'lang', 'artboard', 'note', 'regions', 'exempt', 'masks'];
    expect(
      Object.keys(pair!).filter((k) => !keys.includes(k)),
      'keys outside the existing pair keys',
    ).toEqual([]);
    expect(pair!.regions?.length ?? 0, 'scored regions').toBeGreaterThan(0);
    // PNG signature, then IHDR width and height (big-endian) at bytes 16..24.
    const png = fs.readFileSync(`${repo}/${pair!.artboard}`);
    expect([...png.subarray(1, 4)].map((b) => String.fromCharCode(b)).join('')).toBe('PNG');
    const view = new DataView(png.buffer, png.byteOffset, png.byteLength);
    expect([view.getUint32(16), view.getUint32(20)]).toEqual([1440, 900]);
  });

  it('AC-23.c: masks of the two new pairs carry only the allowed phases, each with a reason', () => {
    // Native chrome, the editor-bar move, or the user decisions main-light masks with.
    const allowed = [
      ...['native', 'M7B-D42'],
      ...['D57', 'D59', 'D62', 'D64', 'D63', 'D65', 'D70', 'D73', 'D39', 'M7A-D65', 'D67', 'M12B'],
    ];
    const ids = NEW_PAIRS.map(([id]) => id);
    const masks = pairs()
      .filter((p) => ids.includes(p.id))
      .flatMap((p) => p.masks.map((m) => ({ pair: p.id, ...m })));
    expect(
      masks.filter((m) => !allowed.includes(m.phase ?? '')),
      'masks outside the allowed phases',
    ).toEqual([]);
    expect(
      masks.filter((m) => !m.reason),
      'masks without a reason',
    ).toEqual([]);
  });

  it('AC-24: the responsive gate renders grpc and mcp in English and Vietnamese', () => {
    const got = responsiveScreens()
      .filter((s) => ['grpc', 'grpc-vi', 'mcp', 'mcp-vi'].includes(s.id))
      .map(({ id, screen, lang }) => ({ id, screen, lang }));
    expect(got).toEqual(
      expect.arrayContaining([
        { id: 'grpc', screen: 'grpc', lang: 'en' },
        { id: 'grpc-vi', screen: 'grpc', lang: 'vi' },
        { id: 'mcp', screen: 'mcp', lang: 'en' },
        { id: 'mcp-vi', screen: 'mcp', lang: 'vi' },
      ]),
    );
    expect(got).toHaveLength(4);
  });

  async function protocolRequest(name: string) {
    const { fixtureData } = await import('./fixture-data');
    const protocols = fixtureData('light', 'en').tree.nodes.find((n) => n.name === 'Protocols');
    const node = protocols?.children.find((c) => c.name === name);
    expect(node, `${name} in the tree`).toBeDefined();
    return node!;
  }

  // Shapes per bindings.ts: GrpcServices, McpEntry_Serialize, SessionEvent on `session://<tab>`.
  const KINDS = ['unary', 'server', 'client', 'bidi'];
  const stringOrNull = (v: unknown) => v === null || typeof v === 'string';

  /** The `session://<tab>` events the screen emitted, in order. */
  const sessionEvents = () =>
    vi
      .mocked(emitEvent)
      .mock.calls.filter(([name]) => name.startsWith('session://'))
      .map(([event, payload]): Record<string, any> => ({ ...(payload as Record<string, any>), event }));

  it('grpc answers grpc_services with services whose methods carry a contract kind', async () => {
    resetPage();
    expect((await outcomeOf('?fixture=grpc&theme=light&lang=en')).ready, 'grpc').toBe(true);
    const greeter = await protocolRequest('Greeter.SayHello');
    const info: any = await ipc.call('grpc_services', { id: greeter.id, refresh: false, draft: null } as never);
    expect(typeof info.fetched_unix_ms, 'fetched_unix_ms').toBe('number');
    expect(
      info.services.some((s: { methods: unknown[] }) => s.methods.length > 0),
      'a service with a method',
    ).toBe(true);
    for (const service of info.services) {
      expect(typeof service.name, 'service name').toBe('string');
      for (const m of service.methods) {
        expect([m.name, m.path, m.input, m.output].map((v) => typeof v), m.name).toEqual(['string', 'string', 'string', 'string']);
        expect(KINDS, m.name).toContain(m.kind);
      }
    }
  }, 60_000);

  it('grpc emits a received message, then a status or closed event, on one session://<tab>', async () => {
    resetPage();
    vi.mocked(emitEvent).mockClear();
    const final = (e: Record<string, any>) => e.type === 'status' || e.type === 'closed';
    expect((await outcomeOf('?fixture=grpc&theme=light&lang=en')).ready, 'grpc').toBe(true);
    await waitFor(() => expect(sessionEvents().some(final), 'a status or closed event').toBe(true), { timeout: 8000 });
    const events = sessionEvents();
    const status = events.findIndex(final);
    const received = events.findIndex((e) => e.type === 'message' && e.dir === 'received' && e.event === events[status]!.event);
    expect(received, 'a received message on the status tab').toBeGreaterThanOrEqual(0);
    expect(received, 'the message comes before the status').toBeLessThan(status);
  }, 60_000);

  it('mcp answers mcp_list with tool entries of the McpEntry shape', async () => {
    resetPage();
    expect((await outcomeOf('?fixture=mcp&theme=light&lang=en')).ready, 'mcp').toBe(true);
    const tools = await protocolRequest('Local tools');
    const entries: any[] = (await ipc.call('mcp_list', { tabId: tools.id, kind: 'tool' } as never)) as any;
    expect(entries.length, 'tools').toBeGreaterThan(0);
    for (const e of entries) {
      expect(typeof e.name, 'name').toBe('string');
      expect([e.title, e.description, e.schema_json, e.uri, e.mime_type].every(stringOrNull), e.name).toBe(true);
      expect([typeof e.destructive, typeof e.read_only], e.name).toEqual(['boolean', 'boolean']);
    }
  }, 60_000);

  it('mcp emits a ready event and a message on session://<tab>', async () => {
    resetPage();
    vi.mocked(emitEvent).mockClear();
    expect((await outcomeOf('?fixture=mcp&theme=light&lang=en')).ready, 'mcp').toBe(true);
    await waitFor(
      () => {
        expect(sessionEvents().some((e) => e.type === 'ready' || e.type === 'open'), 'a ready or open event').toBe(true);
        expect(sessionEvents().some((e) => e.type === 'message'), 'a message event').toBe(true);
      },
      { timeout: 8000 },
    );
  }, 60_000);
});

describe('MQTT and SOAP screens', () => {
  const pairs = (): { id: string; masks: { phase?: string }[] }[] =>
    JSON.parse(fs.readFileSync(`${repo}/tools/fidelity/screens.json`, 'utf8'));

  it('AC-26.b: no `phase: "M8B"` mask is left', () => {
    expect(pairs().flatMap((p) => p.masks.filter((m) => m.phase === 'M8B').map(() => p.id))).toEqual([]);
  });

  it('AC-27: the responsive gate renders realtime-mqtt and soap in English and Vietnamese', () => {
    const ids = ['realtime-mqtt', 'realtime-mqtt-vi', 'soap', 'soap-vi'];
    const got = responsiveScreens()
      .filter((s) => ids.includes(s.id))
      .map(({ id, screen, lang }) => ({ id, screen, lang }));
    expect(got).toEqual([
      { id: 'realtime-mqtt', screen: 'realtime-mqtt', lang: 'en' },
      { id: 'realtime-mqtt-vi', screen: 'realtime-mqtt', lang: 'vi' },
      { id: 'soap', screen: 'soap', lang: 'en' },
      { id: 'soap-vi', screen: 'soap', lang: 'vi' },
    ]);
  });

  const sessionMessages = () =>
    vi
      .mocked(emitEvent)
      .mock.calls.filter(([name]) => name.startsWith('session://'))
      .map(([, payload]) => payload as Record<string, any>)
      .filter((p) => p.type === 'message');

  it('realtime-mqtt plays the retained reading and the acked publish with their topic, QoS and packet id', async () => {
    resetPage();
    vi.mocked(emitEvent).mockClear();
    expect((await outcomeOf('?fixture=realtime-mqtt&theme=light&lang=en')).ready, 'realtime-mqtt').toBe(true);
    await waitFor(() => expect(sessionMessages().some((m) => m.event === 'PUBACK'), 'the PUBACK row').toBe(true), { timeout: 8000 });
    const rows = sessionMessages().map((m) => [m.dir, m.event, m.topic ?? null, m.qos ?? null, m.retain ?? null, m.packet_id ?? null, m.preview]);
    expect(rows).toEqual([
      ['sent', 'CONNECT', null, null, null, null, expect.any(String)],
      ['received', 'CONNACK', null, null, null, null, expect.any(String)],
      ['sent', 'SUBSCRIBE', null, null, null, 1, '[{"filter":"sensors/#","qos":1}]'],
      ['received', 'SUBACK', null, null, null, 1, '[1]'],
      ['received', 'PUBLISH', 'sensors/temp', 1, true, null, '21.5'],
      ['sent', 'PUBLISH', 'sensors/led', 1, true, 2, 'on'],
      ['received', 'PUBACK', null, null, null, 2, ''],
    ]);
  }, 60_000);

  it('soap answers soap_operations with the converter on a SOAP 1.1 and a SOAP 1.2 port', async () => {
    resetPage();
    expect((await outcomeOf('?fixture=soap&theme=light&lang=en')).ready, 'soap').toBe(true);
    const { fixtureData } = await import('./fixture-data');
    const converter = fixtureData('light', 'en')
      .tree.nodes.find((n) => n.name === 'Protocols')
      ?.children.find((c) => c.name === 'CurrencyConverter');
    expect(converter, 'CurrencyConverter in the tree').toBeDefined();
    const info: any = await ipc.call('soap_operations', { id: converter!.id, refresh: false, draft: null } as never);
    expect(
      info.services.map((s: any) => [s.name, s.ports.map((p: any) => [p.name, p.version, p.operations.map((o: any) => o.name)])]),
    ).toEqual([
      [
        'CurrencyConverter',
        [
          ['CurrencyConverterSoap', 'soap11', ['ConvertCurrency', 'ListCurrencies']],
          ['CurrencyConverterSoap12', 'soap12', ['ConvertCurrency', 'ListCurrencies']],
        ],
      ],
    ]);
  }, 60_000);
});

describe('ApiDesign', () => {
  type Box = [number, number, number, number];
  type Pair = {
    id: string;
    screen: string;
    theme: string;
    artboard: string;
    regions?: { name: string; app: Box; ref: Box }[];
    exempt?: unknown[];
    masks: { phase?: string }[];
  };
  const pairs = (): Pair[] => JSON.parse(fs.readFileSync(`${repo}/tools/fidelity/screens.json`, 'utf8'));
  const PAIRS: [id: string, theme: string, ref: string][] = [
    ['apidesign-light', 'light', 'ApiDesign'],
    ['apidesign-dark', 'dark', 'ApiDesignDark'],
  ];

  it.for(PAIRS)('AC-32.c: %s scores 7 regions, no exempt, covering the 1416x854 window', ([id, theme, ref]) => {
    const pair = pairs().find((p) => p.id === id);
    expect(pair, id).toBeDefined();
    expect([pair!.screen, pair!.theme, pair!.artboard]).toEqual(['apidesign', theme, `tools/fidelity/refs/${ref}.png`]);
    const regions = pair!.regions ?? [];
    expect(regions.map((r) => r.name)).toEqual([
      'sidebar specs',
      'mock servers',
      'toolbar',
      'mock bar',
      'editor',
      'problems',
      'mock traffic',
    ]);
    expect(pair!.exempt ?? []).toEqual([]);
    // The app boxes are the mockup boxes, and together they cover the window.
    const area = (b: Box) => b[2] * b[3];
    for (const r of regions) expect(r.app, r.name).toEqual(r.ref);
    expect(regions.reduce((sum, r) => sum + area(r.ref), 0)).toBe(1416 * 854);
    const covered = (x: number, y: number) =>
      regions.some(({ ref: [rx, ry, w, h] }) => x >= rx && x < rx + w && y >= ry && y < ry + h);
    const holes: string[] = [];
    for (let y = 0; y < 854; y += 2) for (let x = 0; x < 1416; x += 2) if (!covered(x, y)) holes.push(`${x},${y}`);
    expect(holes.slice(0, 5)).toEqual([]);
  });

  // M9A D36: besides native window chrome, the pairs carry only the shared D65 selected-segment masks.
  it('AC-32.c: no mask carries an M9 phase, and the pairs mask only native window chrome and D65 selected segments', () => {
    expect(pairs().flatMap((p) => p.masks.filter((m) => m.phase?.startsWith('M9')).map(() => p.id))).toEqual([]);
    const ids = PAIRS.map(([id]) => id);
    expect(
      pairs()
        .filter((p) => ids.includes(p.id))
        .flatMap((p) => p.masks.filter((m) => m.phase !== 'native' && m.phase !== 'D65').map(() => p.id)),
    ).toEqual([]);
  });

  // AC-33.a names five screens; the New Spec and Move to Trash sheets join them, as every new sheet
  // gets a responsive entry (ui-contrast-layout "New screens"). `apidesign` shows a running mock with
  // its traffic, `apidesign-mock` a stopped one.
  it('AC-33.a: the responsive gate renders the API Design screens and sheets', () => {
    const ids = [
      'apidesign',
      'apidesign-vi',
      'apidesign-docs',
      'apidesign-sync',
      'apidesign-sync-vi',
      'apidesign-name',
      'apidesign-name-vi',
      'apidesign-delete',
      'apidesign-delete-vi',
      'apidesign-mock',
      'apidesign-mock-vi',
    ];
    const got = responsiveScreens()
      .filter((s) => ids.includes(s.id))
      .map(({ id, screen, lang }) => ({ id, screen, lang }));
    expect(got).toEqual([
      { id: 'apidesign', screen: 'apidesign', lang: 'en' },
      { id: 'apidesign-vi', screen: 'apidesign', lang: 'vi' },
      { id: 'apidesign-docs', screen: 'apidesign-docs', lang: 'en' },
      { id: 'apidesign-sync', screen: 'apidesign-sync', lang: 'en' },
      { id: 'apidesign-sync-vi', screen: 'apidesign-sync', lang: 'vi' },
      { id: 'apidesign-name', screen: 'apidesign-name', lang: 'en' },
      { id: 'apidesign-name-vi', screen: 'apidesign-name', lang: 'vi' },
      { id: 'apidesign-delete', screen: 'apidesign-delete', lang: 'en' },
      { id: 'apidesign-delete-vi', screen: 'apidesign-delete', lang: 'vi' },
      { id: 'apidesign-mock', screen: 'apidesign-mock', lang: 'en' },
      { id: 'apidesign-mock-vi', screen: 'apidesign-mock', lang: 'vi' },
    ]);
  });

  it('apidesign shows the artboard spec, its three problems and the error first', async () => {
    resetPage();
    expect((await outcomeOf('?fixture=apidesign&theme=light&lang=en')).ready, 'apidesign').toBe(true);
    const rows = [...document.querySelectorAll<HTMLElement>('[data-testid="spec-problem"]')];
    expect(rows.map((r) => [r.dataset.severity, r.dataset.line])).toEqual([
      ['error', '14'],
      ['warning', '8'],
      ['warning', '17'],
    ]);
    expect(document.querySelector('[data-testid="apidesign-title"]')?.textContent).toBe('users.openapi.yaml');
    expect([...document.querySelectorAll('[data-testid="mock-server-row"]')].map((r) => r.textContent)).toEqual([
      expect.stringContaining('Users mock'),
      expect.stringContaining('Petstore mock'),
    ]);
    expect(document.querySelector('[data-testid="mock-url"]')?.textContent).toBe('http://127.0.0.1:4010');
    const hits = [...document.querySelectorAll<HTMLElement>('[data-testid="mock-hit"]')];
    expect(hits.map((h) => [h.dataset.seq, h.querySelector('[data-testid="mock-hit-status"]')?.textContent])).toEqual([
      ['1', '200'],
      ['2', '201'],
      ['3', '500'],
      ['4', '200'],
    ]);
  }, 60_000);

  it('apidesign-mock shows the stopped Petstore mock refused port 4011', async () => {
    resetPage();
    expect((await outcomeOf('?fixture=apidesign-mock&theme=light&lang=en')).ready, 'apidesign-mock').toBe(true);
    expect(document.querySelector('[data-testid="apidesign-title"]')?.textContent).toBe('petstore.yaml');
    expect(document.querySelector<HTMLInputElement>('[data-testid="mock-toggle"]')?.checked).toBe(false);
    expect(document.querySelector<HTMLElement>('[data-testid="mock-bar-error"]')?.dataset.code).toBe('mock.port_in_use');
    expect(document.querySelector('[data-testid="mock-hit"]')).toBeNull();
  }, 60_000);

  it('apidesign-docs previews Pets API and apidesign-sync opens the plan of scenario S', async () => {
    resetPage();
    expect((await outcomeOf('?fixture=apidesign-docs&theme=light&lang=en')).ready, 'apidesign-docs').toBe(true);
    expect(document.querySelector('[data-testid="spec-doc-title"]')?.textContent).toContain('Pets API');
    expect(document.querySelectorAll('[data-testid="spec-doc-op"]')).toHaveLength(3);
    resetPage();
    expect((await outcomeOf('?fixture=apidesign-sync&theme=light&lang=en')).ready, 'apidesign-sync').toBe(true);
    const keys = [...document.querySelectorAll<HTMLElement>('[data-testid="spec-sync-row"]')].map((r) => r.dataset.key!.split(':')[0]);
    expect(keys.sort()).toEqual(['add', 'con', 'con', 'del', 'upd', 'upd']);
  }, 60_000);

  it('apidesign-name shows the refused long name with its error and apidesign-delete asks about the long spec', async () => {
    resetPage();
    expect((await outcomeOf('?fixture=apidesign-name&theme=light&lang=en')).ready, 'apidesign-name').toBe(true);
    const name = 'quan-ly-don-hang-va-thanh-toan-cua-cua-hang-demo.openapi.yaml';
    expect(document.querySelector<HTMLInputElement>('[data-testid="spec-name-input"]')?.value).toBe(name);
    expect(document.querySelector('[data-testid="spec-name-sheet"]')?.textContent).toContain(
      t('spec-exists', { path: `specs/${name}` }),
    );
    resetPage();
    expect((await outcomeOf('?fixture=apidesign-delete&theme=light&lang=en')).ready, 'apidesign-delete').toBe(true);
    expect(document.querySelector('[data-testid="spec-delete-sheet"]')?.textContent).toContain(
      t('apidesign-spec-delete-confirm', { name }),
    );
  }, 60_000);
});

describe('Git screens', () => {
  type Pair = { id: string; screen: string; theme: string; artboard: string; exempt?: unknown; masks: { phase?: string }[] };
  const pairs = (): Pair[] => JSON.parse(fs.readFileSync(`${repo}/tools/fidelity/screens.json`, 'utf8'));
  const all = (id: string) => [...document.querySelectorAll<HTMLElement>(`[data-testid="${id}"]`)];
  const text = (el: Element | null | undefined) => (el?.textContent ?? '').replace(/\s+/g, ' ').trim();

  it('AC-28.a: git-light and git-dark score the git screen against the Git refs, with no exempt area', () => {
    const got = pairs()
      .filter((p) => p.screen === 'git')
      .map(({ id, theme, artboard, exempt }) => ({ id, theme, artboard, exempt }));
    expect(got).toEqual([
      { id: 'git-light', theme: 'light', artboard: 'tools/fidelity/refs/Git.png', exempt: undefined },
      { id: 'git-dark', theme: 'dark', artboard: 'tools/fidelity/refs/GitDark.png', exempt: undefined },
    ]);
    const masks = pairs()
      .filter((p) => p.screen === 'git')
      .flatMap((p) => p.masks.map((m) => m.phase));
    expect(masks.filter((phase) => phase !== 'native' && phase !== 'D65')).toEqual([]);
  });

  // The New Branch sheet has no artboard, so only the responsive gate checks it (ui-contrast-layout "New screens").
  it('AC-28.c: the responsive gate renders git (English and Vietnamese), git-diff and the New Branch sheet', () => {
    const ids = ['git', 'git-vi', 'git-diff', 'git-branch', 'git-branch-vi'];
    const got = responsiveScreens()
      .filter((s) => ids.includes(s.id))
      .map(({ id, screen, lang }) => ({ id, screen, lang }));
    expect(got).toEqual([
      { id: 'git', screen: 'git', lang: 'en' },
      { id: 'git-vi', screen: 'git', lang: 'vi' },
      { id: 'git-diff', screen: 'git-diff', lang: 'en' },
      { id: 'git-branch', screen: 'git-branch', lang: 'en' },
      { id: 'git-branch-vi', screen: 'git-branch', lang: 'vi' },
    ]);
    expect(pairs().filter((p) => p.screen === 'git-branch')).toEqual([]);
  });

  it('git-branch opens the New Branch sheet over the Git window with the long name typed and Create on', async () => {
    resetPage();
    setLang('en');
    expect((await outcomeOf('?fixture=git-branch&theme=light&lang=en')).ready, 'git-branch').toBe(true);
    const { LONG_BRANCH } = await import('./screens/git-branch');
    const sheet = document.querySelector('[data-testid="prompt-dialog"]');
    expect(document.querySelector('[data-testid="git-window"]')).not.toBeNull();
    expect(text(sheet)).toContain(t('git-branch-new'));
    expect(text(sheet)).toContain(t('git-branch-name'));
    expect(document.querySelector<HTMLInputElement>('[data-testid="prompt-dialog-input"]')?.value).toBe(LONG_BRANCH);
    expect(document.querySelector<HTMLButtonElement>('[data-testid="prompt-dialog-ok"]')?.disabled).toBe(false);
    expect(text(document.querySelector('[data-testid="prompt-dialog-ok"]'))).toBe(t('git-branch-create'));
    expect(calls('git_switch')).toEqual([]);
  }, 60_000);

  it('git shows the conflict with the artboard choices, the staged changes, the message and the recent commits', async () => {
    resetPage();
    setLang('en');
    expect((await outcomeOf('?fixture=git&theme=light&lang=en')).ready, 'git').toBe(true);
    const pressed = (field: string) =>
      [...document.querySelectorAll<HTMLElement>(`[data-testid="git-conflict-field"][data-field="${field}"] [aria-pressed="true"]`)].map((b) => b.dataset.testid);
    expect(['url', 'headers.Idempotency-Key', 'body.currency', 'settings.timeout'].map(pressed)).toEqual([
      ['git-keep-mine'],
      ['git-keep-mine'],
      [],
      ['git-keep-theirs'],
    ]);
    expect(all('git-conflict-row').map((r) => text(r))).toEqual([expect.stringContaining('orders/create-order.req.yaml')]);
    expect(all('git-change-row').map((r) => r.dataset.path)).toEqual([
      'demo/post-json.req.yaml',
      'users-api/create-user.req.yaml',
      'environments/dev.env.yaml',
      'legacy/old-login.req.yaml',
    ]);
    expect(all('git-change-status').map((s) => text(s))).toEqual(['M', 'A', 'M', 'D']);
    expect(document.querySelector<HTMLTextAreaElement>('[data-testid="git-commit-message"]')?.value).toBe('feat: add create-user request');
    expect(all('git-log-row').map((r) => text(r))).toEqual([
      expect.stringMatching(/^9de62d2 chore: rename staging host an · 2h$/),
      expect.stringMatching(/^f690551 feat: orders v2 requests you · 5h$/),
      expect.stringMatching(/^5c70b64 docs: Users API overview minh · 1d$/),
    ]);
  }, 60_000);

  it('git-diff shows the staged diff of post-json in two hunks', async () => {
    resetPage();
    expect((await outcomeOf('?fixture=git-diff&theme=light&lang=en')).ready, 'git-diff').toBe(true);
    expect(document.querySelector('[data-testid="git-conflict-row"]')).toBeNull();
    expect(calls('git_diff')).toContainEqual({ path: 'demo/post-json.req.yaml', staged: true });
    expect(text(document.querySelector('[data-testid="git-diff"]')).match(/@@ -/g)).toHaveLength(2);
  }, 60_000);

  it('main shows `main ↑1 · 2 changed` and the M / A letters of Post JSON and Create user', async () => {
    resetPage();
    expect((await outcomeOf('?fixture=main&theme=light&lang=en')).ready, 'main').toBe(true);
    await waitFor(() => expect(text(document.querySelector('[data-testid="sidebar-git-branch"]'))).toBe('main'));
    expect(text(document.querySelector('[data-testid="sidebar-git-summary"]'))).toBe(t('git-bar-summary', { ahead: 1, behind: 0, count: 2 }));
    const { ID } = await import('./fixture-data');
    const marks = all('tree-row-git').map((m) => [m.closest<HTMLElement>('[data-testid="tree-row"]')?.dataset.id, m.dataset.git]);
    expect(marks.sort()).toEqual(
      [
        [ID.postJson, 'modified'],
        [ID.create, 'new'],
      ].sort(),
    );
  }, 60_000);
});

describe('Extensions screen', () => {
  type Box = [number, number, number, number];
  type Tagged = { phase?: string; reason?: string };
  type Pair = {
    id: string;
    screen: string;
    theme: string;
    artboard: string;
    regions?: { name: string; app: Box; ref: Box }[];
    exempt?: (Tagged & { name: string; app?: Box[]; ref?: Box[] })[];
    masks: Tagged[];
  };
  const pairs = (): Pair[] => JSON.parse(fs.readFileSync(`${repo}/tools/fidelity/screens.json`, 'utf8'));
  const all = (id: string) => [...document.querySelectorAll<HTMLElement>(`[data-testid="${id}"]`)];
  const text = (el: Element | null | undefined) => (el?.textContent ?? '').replace(/\s+/g, ' ').trim();

  it('AC-36.a: extensions-light and extensions-dark score four aligned regions tiling the window, nothing exempt', () => {
    const got = pairs().filter((p) => p.screen === 'extensions');
    expect(got.map(({ id, theme, artboard }) => ({ id, theme, artboard }))).toEqual([
      { id: 'extensions-light', theme: 'light', artboard: 'tools/fidelity/refs/Extensions.png' },
      { id: 'extensions-dark', theme: 'dark', artboard: 'tools/fidelity/refs/ExtensionsDark.png' },
    ]);
    for (const pair of got) {
      const regions = pair.regions ?? [];
      expect(regions.map((r) => r.name).sort(), pair.id).toEqual(
        ['plugin detail', 'sidebar foot', 'sidebar plugins + themes + templates', 'themes gallery'],
      );
      for (const r of regions) expect(r.app, `${pair.id} ${r.name}`).toEqual(r.ref);
      expect(pair.exempt, pair.id).toBeUndefined();
      expect(pair.masks.filter((m) => m.phase !== 'native' && m.phase !== 'D65'), pair.id).toEqual([]);
      expect(pair.masks.filter((m) => m.phase === 'native'), pair.id).toHaveLength(9);
      for (const m of pair.masks) expect(m.reason, pair.id).toBeTruthy();
      expect(pair.masks.filter((m) => m.phase === 'D65').map((m) => m.reason?.includes('Cognito Auth')), pair.id).toEqual([true]);
      // Every window pixel, on either side, lies in a region.
      for (const side of ['app', 'ref'] as const) {
        const boxes = regions.map((r) => r[side]);
        const covered = (x: number, y: number) => boxes.some(([bx, by, w, h]) => x >= bx && x < bx + w && y >= by && y < by + h);
        const holes: string[] = [];
        for (let y = 0; y < 854; y += 2) for (let x = 0; x < 1416; x += 2) if (!covered(x, y)) holes.push(`${x},${y}`);
        expect(holes.slice(0, 5), `${pair.id} ${side}`).toEqual([]);
      }
    }
  });

  it('AC-36.b, AC-36.e: auth-types-light has no plugin mask, and no mask or exempt area names an M11 phase', () => {
    const auth = pairs().find((p) => p.id === 'auth-types-light');
    expect(auth!.masks.filter((m) => m.reason?.includes('Amazon Cognito'))).toEqual([]);
    const tagged = pairs().flatMap((p) => [...p.masks, ...(p.exempt ?? [])].map((m) => ({ pair: p.id, phase: m.phase ?? '' })));
    expect(tagged.filter((m) => m.phase.startsWith('M11'))).toEqual([]);
  });

  it('AC-36.d: the responsive gate renders the Extensions and plugin screens in English and Vietnamese', () => {
    const screens = ['extensions', 'extensions-preview', 'extensions-template', 'extensions-no-plugins', 'auth-plugin-missing'];
    const got = responsiveScreens()
      .filter((s) => screens.includes(s.screen))
      .map(({ id, screen, lang }) => ({ id, screen, lang }));
    expect(got).toEqual(
      screens.flatMap((screen) => [
        { id: screen, screen, lang: 'en' },
        { id: `${screen}-vi`, screen, lang: 'vi' },
      ]),
    );
  });

  it('AC-36.a: extensions shows the artboard plugins, themes and templates with Cognito Auth selected', async () => {
    resetPage();
    setLang('en');
    expect((await outcomeOf('?fixture=extensions&theme=light&lang=en')).ready, 'extensions').toBe(true);
    expect(all('ext-row').map((r) => [r.dataset.item, r.getAttribute('aria-selected')])).toEqual([
      ['plugin:cognito-auth', 'true'],
      ['plugin:faker', 'false'],
      ['plugin:thunder', 'false'],
      ['theme:builtin:sendrook-default', 'false'],
      ['theme:builtin:nord', 'false'],
      ['template:templates/paginated-get.req.yaml', 'false'],
      ['template:templates/tenant-headers.snippet.yaml', 'false'],
    ]);
    expect(all('ext-badge').map(text)).toEqual(['new', 'off', t('extensions-badge-request'), t('extensions-badge-snippet')]);
    expect(text(document.querySelector('[data-testid="ext-toolbar-title"]'))).toBe('Cognito Auth');
    expect(text(document.querySelector('[data-testid="ext-toolbar-subtitle"]'))).toBe('Plugin · WASM · 1.2.0 · cognito-auth.wasm');
    expect(document.querySelector('[data-testid="ext-plugin-permissions"]')?.getAttribute('data-attention')).toBe('true');
    expect(all('ext-swatch').map((s) => [s.dataset.id, s.getAttribute('aria-checked')])).toEqual([
      ['builtin:sendrook-default', 'true'],
      ['builtin:nord', 'false'],
    ]);
  }, 60_000);

  it('extensions-no-plugins shows the themes and templates with Sendrook Default selected and in use', async () => {
    resetPage();
    setLang('en');
    expect((await outcomeOf('?fixture=extensions-no-plugins&theme=light&lang=en')).ready, 'extensions-no-plugins').toBe(true);
    expect(all('ext-row').map((r) => [r.dataset.item, text(r), r.getAttribute('aria-selected')])).toEqual([
      ['theme:builtin:sendrook-default', 'Sendrook Default', 'true'],
      ['theme:builtin:nord', 'Nord', 'false'],
      ['template:templates/paginated-get.req.yaml', `Paginated GET ${t('extensions-badge-request')}`, 'false'],
      ['template:templates/tenant-headers.snippet.yaml', `Tenant headers ${t('extensions-badge-snippet')}`, 'false'],
    ]);
    expect(text(document.querySelector('[data-testid="ext-toolbar-title"]'))).toBe('Sendrook Default');
    const use = document.querySelector<HTMLButtonElement>('[data-testid="ext-use-theme"]');
    expect([text(use), use?.disabled]).toEqual([t('extensions-in-use'), true]);
    expect(all('ext-swatch').map((s) => [s.dataset.id, s.getAttribute('aria-checked')])).toEqual([
      ['builtin:sendrook-default', 'true'],
      ['builtin:nord', 'false'],
    ]);
    expect(document.querySelector('[data-testid="ext-import-theme"]')).not.toBeNull();
  }, 60_000);

  it('AC-36.b: auth-types offers the enabled Cognito plugin type after the built-in ones', async () => {
    resetPage();
    setLang('en');
    expect((await outcomeOf('?fixture=auth-types&theme=light&lang=en')).ready, 'auth-types').toBe(true);
    const select = document.querySelector<HTMLSelectElement>('[data-testid="auth-editor"] select');
    await waitFor(() => expect([...(select?.options ?? [])].map((o) => o.value)).toContain('plugin:cognito-auth:cognito'));
  }, 60_000);

  it('auth-plugin-missing shows the not-installed plugin type, its raw field and the banner', async () => {
    resetPage();
    setLang('en');
    expect((await outcomeOf('?fixture=auth-plugin-missing&theme=light&lang=en')).ready, 'auth-plugin-missing').toBe(true);
    expect(document.querySelector('[data-testid="auth-plugin-banner-open"]')).not.toBeNull();
    const raw = document.querySelector<HTMLInputElement>('[data-testid="auth-plugin-raw-field"] input, input[data-testid="auth-plugin-raw-field"]');
    expect(raw?.value).toBe('abc');
  }, 60_000);
});

describe('Assistant screens', () => {
  type Box = [number, number, number, number];
  type Mask = { x: number; y: number; w: number; h: number; phase?: string; reason?: string };
  type Pair = {
    id: string;
    screen: string;
    theme: string;
    lang: string;
    artboard: string;
    regions?: { name: string; app: Box; ref: Box }[];
    exempt?: { name: string; app?: Box[]; ref?: Box[]; reason?: string }[];
    masks: Mask[];
  };
  const pairs = (): Pair[] => JSON.parse(fs.readFileSync(`${repo}/tools/fidelity/screens.json`, 'utf8'));
  const all = (id: string) => [...document.querySelectorAll<HTMLElement>(`[data-testid="${id}"]`)];
  const one = (id: string) => document.querySelector<HTMLElement>(`[data-testid="${id}"]`);
  const text = (el: Element | null | undefined) => (el?.textContent ?? '').replace(/\s+/g, ' ').trim();
  const D67 = 'D67: no window action buttons; the Assistant opens from View menu, ⌘⇧A, palette';
  const PANEL = ['assistant header', 'assistant conversation', 'assistant preview', 'assistant composer', 'assistant mcp card'];

  it('AC-29.a: assistant-light and assistant-dark score the five panel regions, masking only native chrome and the D46 button', () => {
    const got = pairs().filter((p) => p.screen === 'assistant');
    expect(got.map(({ id, theme, lang, artboard }) => ({ id, theme, lang, artboard }))).toEqual([
      { id: 'assistant-light', theme: 'light', lang: 'en', artboard: 'tools/fidelity/refs/Assistant.png' },
      { id: 'assistant-dark', theme: 'dark', lang: 'en', artboard: 'tools/fidelity/refs/AssistantDark.png' },
    ]);
    for (const pair of got) {
      const png = fs.readFileSync(`${repo}/${pair.artboard}`);
      const view = new DataView(png.buffer, png.byteOffset, png.byteLength);
      expect([view.getUint32(16), view.getUint32(20)], pair.id).toEqual([1440, 900]);
      const regions = pair.regions ?? [];
      expect(regions.map((r) => r.name), pair.id).toEqual(PANEL);
      // The panel's top edge: the mockup's 44 px is the app's --h-pane (44 px), so the header does not move.
      const header = regions.find((r) => r.name === 'assistant header')!;
      expect([header.app[1], header.ref[1]], pair.id).toEqual([44, 44]);
      for (const r of regions) expect([r.app[2], r.app[3]], `${pair.id} ${r.name}`).toEqual([r.ref[2], r.ref[3]]);
      // The light field border (3:1 contrast token) is masked as four 1 px strips, D49; dark meets the gate without.
      const phases = pair.theme === 'light' ? ['D46', 'D49', 'M12C', 'native'] : ['D46', 'M12C', 'native'];
      expect([...new Set(pair.masks.map((m) => m.phase))].sort(), pair.id).toEqual(phases);
      const border = pair.masks.filter((m) => m.phase === 'D49');
      expect(border.length, pair.id).toBe(pair.theme === 'light' ? 4 : 0);
      for (const m of border) {
        expect(m.reason, pair.id).toBe('field border 3:1 contrast token (--field-border) vs artboard .20, D49');
        expect(Math.min(m.w, m.h), pair.id).toBe(1);
      }
      // Window chrome (traffic lights, corners, border) and the panel's vibrancy over the D62 Send button (D47).
      expect(pair.masks.filter((m) => m.phase === 'native'), pair.id).toHaveLength(10);
      // Review and Send is disabled under the empty question (AC-24.e); the artboard draws it enabled.
      const review = pair.masks.filter((m) => m.phase === 'D46');
      expect(review.map((m) => m.reason), pair.id).toEqual(['disabled while the question is empty (AC-24.e) vs enabled in the artboard, D46']);
      for (const m of pair.masks) expect(m.reason, pair.id).toBeTruthy();
      // The composer and the MCP server card under it are not moved; the body above them is 120 px on both sides.
      const box = (name: string) => regions.find((r) => r.name === name)!;
      expect([box('assistant composer').app, box('assistant composer').ref], pair.id).toEqual([
        [1037, 618, 372, 112],
        [1037, 618, 372, 112],
      ]);
      expect([box('assistant mcp card').app, box('assistant mcp card').ref], pair.id).toEqual([
        [1037, 730, 372, 117],
        [1037, 730, 372, 117],
      ]);
      const body = (pair.exempt ?? []).find((e) => e.name === 'panel body below the preview')!;
      expect([body.app, body.ref], pair.id).toEqual([[[1037, 498, 372, 120]], [[1037, 498, 372, 120]]]);
      expect((pair.exempt ?? []).map((e) => e.name), pair.id).not.toContain('MCP server card');
      for (const e of pair.exempt ?? []) expect(e.reason, `${pair.id} ${e.name}`).toBeTruthy();
      // Every window pixel, on either side, lies in a region or an exempt area.
      for (const side of ['app', 'ref'] as const) {
        const boxes = [...regions.map((r) => r[side]), ...(pair.exempt ?? []).flatMap((e) => e[side] ?? [])];
        const covered = (x: number, y: number) => boxes.some(([bx, by, w, h]) => x >= bx && x < bx + w && y >= by && y < by + h);
        const holes: string[] = [];
        for (let y = 0; y < 854; y += 2) for (let x = 0; x < 1416; x += 2) if (!covered(x, y)) holes.push(`${x},${y}`);
        expect(holes.slice(0, 5), `${pair.id} ${side}`).toEqual([]);
      }
    }
  });

  it('AC-29.b: the 25 toolbar masks of the Assistant button are D67, and no mask is left on phase M12', () => {
    const masks = pairs().flatMap((p) => p.masks.map((m) => ({ pair: p.id, ...m })));
    expect(masks.filter((m) => m.phase === 'M12')).toEqual([]);
    const d67 = masks.filter((m) => m.reason === D67);
    expect(d67).toHaveLength(25);
    expect(d67.every((m) => m.phase === 'D67')).toBe(true);
    expect(new Set(d67.map((m) => m.pair)).size).toBe(25);
  });

  it('AC-29.c: settings-light and settings-dark each add exactly one D39 mask, on the Assistant section row', () => {
    for (const id of ['settings-light', 'settings-dark']) {
      const pair = pairs().find((p) => p.id === id)!;
      const d39 = pair.masks.filter((m) => m.phase === 'D39');
      expect(d39.map((m) => m.reason), id).toEqual(['Assistant section has no mockup, D39']);
      // The row box measured on the fixture DOM (the last sidebar row, under Data, both 30 px high).
      expect(d39.map(({ x, y, w, h }) => [x, y, w, h]), id).toEqual([[8, 293, 197, 30]]);
    }
  });

  it('AC-29.c: the Settings sidebar ends with the Assistant section, after Data', async () => {
    resetPage();
    setLang('en');
    expect((await outcomeOf('?fixture=settings&theme=light&lang=en')).ready, 'settings').toBe(true);
    const rows = [...document.querySelectorAll<HTMLElement>('[data-testid^="settings-section-"]')].map((r) => r.dataset.testid);
    expect(rows.slice(-2)).toEqual(['settings-section-data', 'settings-section-assistant']);
  }, 60_000);

  it('AC-30.a: the responsive gate renders assistant, assistant-off and settings-assistant in English and Vietnamese', () => {
    const screens = ['assistant', 'assistant-off', 'settings-assistant'];
    const got = responsiveScreens()
      .filter((s) => screens.includes(s.screen))
      .map(({ id, screen, lang }) => ({ id, screen, lang }));
    expect(got).toEqual(
      screens.flatMap((screen) => [
        { id: screen, screen, lang: 'en' },
        { id: `${screen}-vi`, screen, lang: 'vi' },
      ]),
    );
    expect(pairs().filter((p) => p.screen === 'assistant-off' || p.screen === 'settings-assistant')).toEqual([]);
  });

  it('assistant shows the artboard exchange: asked with the body, sent, three passing assertions and what was sent', async () => {
    resetPage();
    setLang('en');
    expect((await outcomeOf('?fixture=assistant&theme=light&lang=en')).ready, 'assistant').toBe(true);
    const { ID } = await import('./fixture-data');
    expect(calls('ai_prepare')).toEqual([
      {
        ask: {
          request_id: ID.postJson,
          snapshot_id: ID.snapshot,
          include_body: true,
          include_error: false,
          question: 'Write assertions for this response',
          locale: 'en',
          conversation_id: null,
          agent: false,
        },
      },
    ]);
    expect(calls('ai_send')).toHaveLength(1);
    expect(text(one('assistant-provider'))).toContain('Claude · your key');
    expect(text(one('assistant-bubble-user'))).toBe('Write assertions for this response');
    expect(text(one('assistant-bubble-reply'))).toContain('Here are three checks based on the body you received:');
    expect(all('assistant-artifact-row').map((r) => [text(r.children[0]), text(r.children[1]), text(r.children[2].querySelector('[data-testid="assistant-artifact-expected"]')), r.dataset.passed])).toEqual([
      [t('assertions-target-status'), t('assertions-op-eq'), '200', 'true'],
      ['$.json.email', t('assertions-op-matches'), '.+@.+', 'true'],
      ['$.json.roles', t('assertions-op-contains'), '"admin"', 'true'],
    ]);
    const preview = one('assistant-preview') as HTMLDetailsElement | null;
    expect(preview?.open).toBe(true);
    expect(text(preview?.querySelector('summary'))).toBe('What was sent to Claude');
    expect(one('assistant-preview-context')?.textContent).toBe(
      [
        'POST https://httpbin.org/post',
        'Authorization: Bearer ***',
        'X-Api-Key: ***',
        '{"name":"Sendrook","email":"team@example.com",…}',
        '→ 200 OK, 1.2 KB body',
      ].join('\n'),
    );
    expect(one('assistant-preview-caption')?.dataset.count).toBe('2');
    expect((one('assistant-preview-details') as HTMLDetailsElement | null)?.open).toBe(false);
    expect((one('assistant-include-body') as HTMLInputElement | null)?.checked).toBe(true);
    expect((one('assistant-question') as HTMLTextAreaElement | null)?.value).toBe('');
    const footer = one('assistant-footer');
    expect([...(footer?.children ?? [])].map((c) => (c as HTMLElement).dataset.testid)).toEqual(['mcp-server-card']);
    expect(text(footer?.querySelector('[data-testid="mcp-server-state"]'))).toBe('Connected: Claude Desktop');
    expect((footer?.querySelector('[data-testid="mcp-server-switch"]') as HTMLInputElement | null)?.checked).toBe(true);
    expect(document.activeElement === document.body || document.activeElement === null).toBe(true);
  }, 60_000);

  it('assistant-off shows the set-up prompt with no composer', async () => {
    resetPage();
    setLang('en');
    expect((await outcomeOf('?fixture=assistant-off&theme=light&lang=en')).ready, 'assistant-off').toBe(true);
    expect(one('assistant-setup')).not.toBeNull();
    expect(one('assistant-question')).toBeNull();
    expect(text(one('assistant-provider'))).toContain(t('assistant-provider-off'));
  }, 60_000);

  it('settings-assistant shows the gateway with its URL, saved key, tenant header, two models and idle timeout', async () => {
    resetPage();
    setLang('en');
    expect((await outcomeOf('?fixture=settings-assistant&theme=light&lang=en')).ready, 'settings-assistant').toBe(true);
    expect(one('settings-assistant-kind')?.dataset.kind).toBe('gateway');
    const field = (id: string) => document.querySelector<HTMLInputElement>(`[data-testid="${id}"] input, input[data-testid="${id}"]`)?.value;
    expect(field('settings-assistant-base')).toBe('https://ai-gateway.example.com');
    expect(one('settings-assistant-key-saved')).not.toBeNull();
    expect(all('settings-assistant-header').map((r) => [...r.querySelectorAll('input')].map((i) => i.value))).toEqual([['X-Tenant', 'team-a']]);
    expect(all('settings-assistant-model').map((m) => text(m))).toEqual([
      expect.stringContaining('claude-sonnet-4-5'),
      expect.stringContaining('claude-haiku-4-5'),
    ]);
    expect(field('settings-assistant-idle')).toBe('60');
    expect(calls('ai_models')).toEqual([]);
    expect(calls('ai_test_connection')).toEqual([]);
  }, 60_000);

  it('ac37_a_assistant_pairs_mask_the_agent_toggle_once_clear_of_the_vibrancy_mask', () => {
    // The toggle's box on the fixture DOM (headless Chrome, 1416×854): [1195.9, 55.1, 43.1, 16.8].
    const toggle = [1195.875, 55.125, 43.125, 16.75];
    const vibrancy = [1300, 44, 109, 29];
    const meets = (a: number[], b: number[]) => a[0]! < b[0]! + b[2]! && b[0]! < a[0]! + a[2]! && a[1]! < b[1]! + b[3]! && b[1]! < a[1]! + a[3]!;
    for (const id of ['assistant-light', 'assistant-dark']) {
      const masks = pairs().find((p) => p.id === id)!.masks.filter((m) => m.phase === 'M12C');
      expect(masks.map((m) => m.reason), id).toEqual(['agent toggle has no artboard']);
      const box = [masks[0]!.x, masks[0]!.y, masks[0]!.w, masks[0]!.h];
      expect(box[0]! <= toggle[0]! && box[1]! <= toggle[1]!, id).toBe(true);
      expect(box[0]! + box[2]! >= toggle[0]! + toggle[2]! && box[1]! + box[3]! >= toggle[1]! + toggle[3]!, id).toBe(true);
      box.forEach((v, i) => expect(Math.abs(v - toggle[i]!), `${id} [${i}]`).toBeLessThanOrEqual(2));
      expect(meets(box, vibrancy), id).toBe(false);
    }
  });

  it('ac37_e_assistant_keeps_agent_off_with_no_step_or_continue_card', async () => {
    resetPage();
    setLang('en');
    expect((await outcomeOf('?fixture=assistant&theme=light&lang=en')).ready, 'assistant').toBe(true);
    expect(one('assistant-agent')?.getAttribute('aria-pressed')).toBe('false');
    expect(all('assistant-agent-step')).toEqual([]);
    expect(one('assistant-agent-review')).toBeNull();
  }, 60_000);

  it('ac38_a_the_responsive_gate_renders_both_agent_screens_in_english_and_vietnamese_with_no_pair', () => {
    const screens = ['assistant-agent', 'assistant-agent-review'];
    const got = responsiveScreens()
      .filter((s) => screens.includes(s.screen))
      .map(({ id, screen, theme, lang }) => ({ id, screen, theme, lang }));
    expect(got).toEqual(
      screens.flatMap((screen) => [
        { id: screen, screen, theme: 'light', lang: 'en' },
        { id: `${screen}-vi`, screen, theme: 'light', lang: 'vi' },
      ]),
    );
    expect(pairs().filter((p) => screens.includes(p.screen))).toEqual([]);
  });

  it('ac38_c_assistant_agent_shows_three_passed_steps_and_the_reply', async () => {
    resetPage();
    setLang('en');
    expect((await outcomeOf('?fixture=assistant-agent&theme=light&lang=en')).ready, 'assistant-agent').toBe(true);
    expect(one('assistant-agent')?.getAttribute('aria-pressed')).toBe('true');
    expect(text(one('assistant-bubble-user'))).toBe('find the login request and try it');
    const steps = all('assistant-agent-step');
    expect(steps.map((s) => [s.dataset.tool, s.dataset.state])).toEqual([
      ['list_collections', 'ok'],
      ['get_request', 'ok'],
      ['send_request', 'ok'],
    ]);
    expect(steps.map((s) => s.querySelector('[data-testid="assistant-agent-step-detail"]') === null)).toEqual([false, false, false]);
    expect(text(steps[2])).toContain(t('assistant-agent-step-send_request', { request: 'POST Login', status: '200' }));
    expect(text(all('assistant-bubble-reply').at(-1))).toBe('Login returned 200.');
    expect(one('assistant-agent-review')).toBeNull();
    expect(calls('ai_send').map((c) => (c as { previewId: string }).previewId)).toEqual(['pv-agent-1', 'pv-agent-2', 'pv-agent-3', 'pv-agent-4']);
  }, 60_000);

  it('ac38_c_assistant_agent_review_waits_for_continue_after_the_first_round', async () => {
    resetPage();
    setLang('en');
    expect((await outcomeOf('?fixture=assistant-agent-review&theme=light&lang=en')).ready, 'assistant-agent-review').toBe(true);
    expect(all('assistant-agent-step').map((s) => [s.dataset.tool, s.dataset.state])).toEqual([['list_collections', 'ok']]);
    const card = one('assistant-agent-review');
    expect(text(card)).toContain(t('assistant-agent-review-title', { provider: 'Claude' }));
    expect(text(one('assistant-agent-review-text'))).toMatch(/^list_collections: \{"nodes":/);
    expect(one('assistant-agent-continue')).not.toBeNull();
    expect(calls('ai_send').map((c) => (c as { previewId: string }).previewId)).toEqual(['pv-agent-1']);
  }, 60_000);
});

describe('MCP server screens', () => {
  const all = (id: string) => [...document.querySelectorAll<HTMLElement>(`[data-testid="${id}"]`)];
  const one = (id: string) => document.querySelector<HTMLElement>(`[data-testid="${id}"]`);
  const text = (el: Element | null | undefined) => (el?.textContent ?? '').replace(/\s+/g, ' ').trim();

  it('the responsive gate renders mcp-activity and mcp-ask in English and Vietnamese', () => {
    const screens = ['mcp-activity', 'mcp-ask'];
    const got = responsiveScreens()
      .filter((s) => screens.includes(s.screen))
      .map(({ id, screen, lang }) => ({ id, screen, lang }));
    expect(got).toEqual(
      screens.flatMap((screen) => [
        { id: screen, screen, lang: 'en' },
        { id: `${screen}-vi`, screen, lang: 'vi' },
      ]),
    );
  });

  it('mcp-activity shows every outcome, a call without a workspace and the long request name in its title', async () => {
    for (const lang of ['en', 'vi'] as const) {
      resetPage();
      expect((await outcomeOf(`?fixture=mcp-activity&theme=light&lang=${lang}`)).ready, lang).toBe(true);
      const rows = all('mcp-activity-row').map((r) => [...r.children].map((c) => text(c)));
      expect(rows.map((r) => r.slice(1, 3)), lang).toEqual([
        ['Claude Desktop', 'list_workspaces'],
        ['Claude Desktop', 'list_collections'],
        ['Claude Desktop', 'send_request'],
        ['Cursor', 'send_request'],
        ['Cursor', 'send_request'],
        ['Claude Desktop', 'get_request'],
        ['Claude Desktop', 'send_request'],
      ]);
      expect(rows.map((r) => r[5]), lang).toEqual(
        ['ok', 'ok', 'ok', 'denied', 'timeout', 'error', 'ok'].map((outcome) => t('assistant-mcp-outcome', { outcome })),
      );
      expect(rows.map((r) => r[3]), lang).toEqual(['', ...Array(6).fill('payments-api')]);
      expect(rows.map((r) => r[6]), lang).toEqual(['', '', '200', '', '', '', '404']);
      const long = all('mcp-activity-row')[4]!.children[4] as HTMLElement;
      expect(long.title.length, lang).toBeGreaterThan(80);
      expect(text(long), lang).toBe(long.title);
    }
    setLang('en');
  }, 60_000);

  it('mcp-ask asks about Post JSON with unsaved edits and a masked curl, Allow and Deny offered', async () => {
    for (const lang of ['en', 'vi'] as const) {
      resetPage();
      expect((await outcomeOf(`?fixture=mcp-ask&theme=light&lang=${lang}`)).ready, lang).toBe(true);
      const alert = one('mcp-ask-alert');
      expect(text(alert), lang).toContain(t('assistant-mcp-ask-title', { client: 'Claude Desktop' }));
      expect(text(alert), lang).toContain('Post JSON');
      expect(one('mcp-ask-unsaved'), lang).not.toBeNull();
      const snippet = one('mcp-ask-snippet')?.textContent ?? '';
      expect(snippet.startsWith('curl'), lang).toBe(true);
      expect(snippet.match(/\*\*\*/g), lang).toHaveLength(3);
      expect([text(one('mcp-ask-allow')), text(one('mcp-ask-deny'))], lang).toEqual([t('assistant-mcp-ask-allow'), t('assistant-mcp-ask-deny')]);
    }
    setLang('en');
  }, 60_000);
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
