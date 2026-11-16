import { cleanup, render, waitFor } from '@testing-library/svelte';
import { afterAll, afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import App from '../App.svelte';
import { mockCommands } from '../test/ipc-mock';

interface FixtureModule {
  FIXTURE_SCREENS: readonly string[];
  installFixture(screen: string, theme: 'light' | 'dark'): Promise<void>;
}

// Loaded through a glob so an absent module fails each test on its contract, not the whole file.
const loaded = Object.values(import.meta.glob<FixtureModule>('./fixture.ts', { eager: true }))[0];

function fixture(): FixtureModule {
  expect(loaded?.FIXTURE_SCREENS, 'dev/fixture exports FIXTURE_SCREENS').toBeDefined();
  expect(loaded?.installFixture, 'dev/fixture exports installFixture').toBeTypeOf('function');
  return loaded!;
}

/** Screen id → the root test id that screen shows. */
const SCREENS: [string, string][] = [
  ['sidebar', 'sidebar-tree'],
  ['tabs', 'tabbar'],
  ['url-bar', 'url-bar'],
  ['kv-table', 'kv-table'],
  ['body-editor', 'body-editor'],
  ['viewer', 'response-viewer'],
  ['sent-timeline', 'sent-panel'],
  ['settings', 'settings-screen'],
  ['toast', 'toast-stack'],
  ['dialog-confirm', 'confirm-dialog'],
  ['dialog-conflict', 'conflict-dialog'],
  ['workspace-start', 'workspace-menu'],
];
const IDS = SCREENS.map(([id]) => id);

const MARKER = 'SENDROOK_FIXTURE';

const mainSource = Object.values(
  import.meta.glob('../main.ts', { query: '?raw', import: 'default', eager: true }) as Record<string, string>,
)[0];
const devSources = import.meta.glob(['./**/*.ts', './**/*.svelte', '!./**/*.test.ts'], {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;
const appSources = import.meta.glob(['/src/**/*.ts', '/src/**/*.svelte', '!/src/dev/**', '!/src/**/*.test.ts'], {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;

const html = () => document.documentElement;
const byTestId = (id: string) => document.querySelector<HTMLElement>(`[data-testid="${id}"]`);

/** The system colour scheme reports `dark`, so a theme can only come from the fixture. */
function systemScheme(dark: boolean) {
  window.matchMedia = ((query: string) => ({
    matches: query.includes('dark') ? dark : false,
    media: query,
    onchange: null,
    addEventListener() {},
    removeEventListener() {},
    addListener() {},
    removeListener() {},
    dispatchEvent: () => false,
  })) as never;
}

function resetPage() {
  cleanup();
  for (const attr of ['class', 'style', 'data-theme', 'data-theme-ready', 'data-fixture-ready']) html().removeAttribute(attr);
}

async function boot(screen: string, theme: 'light' | 'dark') {
  resetPage();
  systemScheme(theme === 'light');
  await fixture().installFixture(screen, theme);
  render(App);
  await waitFor(() => expect(html().hasAttribute('data-fixture-ready')).toBe(true), { timeout: 4000 });
}

describe('fixture screens', () => {
  beforeEach(() => resetPage());

  it('lists exactly the twelve screens', () => {
    expect([...fixture().FIXTURE_SCREENS]).toEqual(IDS);
  });

  it.each(['light', 'dark'] as const)('boots in the %s theme and marks the page ready', async (theme) => {
    await boot('tabs', theme);
    expect(html().dataset.theme).toBe(theme);
  });

  it.each(SCREENS)('screen %s shows %s', async (screen, testid) => {
    await boot(screen, 'light');
    await waitFor(() => expect(byTestId(testid)).not.toBeNull());
  });

  it('an unknown screen is rejected with the list of valid screens', async () => {
    const err = await fixture()
      .installFixture('no-such-screen', 'light')
      .then(
        () => null,
        (e: unknown) => e,
      );
    expect(err).toBeInstanceOf(Error);
    for (const id of IDS) expect((err as Error).message).toContain(id);
  });
});

describe('fixture code stays out of a normal boot', () => {
  it('the entry loads the fixture only lazily, behind the dev flag', () => {
    expect(mainSource).not.toMatch(/^\s*import\s[^;]*['"]\.\/dev\//m);
    expect(mainSource).toMatch(/import\.meta\.env\.DEV/);
    expect(mainSource).toMatch(/import\(\s*['"]\.\/dev\//);
  });

  it('the fixture marker lives in the dev module and nowhere else in the app', () => {
    expect(Object.values(devSources).some((text) => text.includes(MARKER))).toBe(true);
    const leaks = Object.entries(appSources)
      .filter(([, text]) => text.includes(MARKER))
      .map(([path]) => path);
    expect(leaks).toEqual([]);
  });
});

describe('entry with an unknown fixture screen', () => {
  const before = window.location.href;
  afterAll(() => {
    window.history.replaceState({}, '', before);
    document.body.innerHTML = '';
  });

  it('shows the error with the valid screen ids on the page', async () => {
    resetPage();
    document.body.innerHTML = '<div id="app"></div>';
    // Whatever the entry mounts talks to a backend that knows no command.
    mockCommands({});
    window.history.replaceState({}, '', '/?fixture=no-such-screen&theme=light');
    vi.resetModules();
    await import('../main');
    await waitFor(() => {
      const text = document.body.textContent ?? '';
      for (const id of IDS) expect(text).toContain(id);
    });
  });
});

describe('entry without a fixture', () => {
  const before = window.location.href;
  afterEach(() => {
    vi.doUnmock('./fixture');
    window.history.replaceState({}, '', before);
    document.body.innerHTML = '';
  });

  /** Boots the entry at `url` with the fixture module replaced by a probe; resolves whether it was loaded. */
  async function fixtureLoadedBy(url: string): Promise<boolean> {
    let loadedByEntry = false;
    vi.doMock('./fixture', () => {
      loadedByEntry = true;
      return {
        FIXTURE_SCREENS: IDS,
        installFixture: async () => {
          mockCommands({});
          html().setAttribute('data-fixture-ready', '');
        },
      };
    });
    resetPage();
    document.body.innerHTML = '<div id="app"></div>';
    mockCommands({});
    window.history.replaceState({}, '', url);
    vi.resetModules();
    await import('../main');
    await new Promise((r) => setTimeout(r, 50));
    return loadedByEntry;
  }

  it('a fixture URL loads the dev module (probe works)', async () => {
    expect(await fixtureLoadedBy('/?fixture=tabs&theme=light')).toBe(true);
  });

  it('a boot without ?fixture never loads the dev module', async () => {
    expect(await fixtureLoadedBy('/')).toBe(false);
  });
});

describe('production build', () => {
  type Fs = {
    mkdtempSync(prefix: string): string;
    readdirSync(path: string, opts: { recursive: true }): string[];
    readFileSync(path: string, encoding: 'utf8'): string;
    statSync(path: string): { isFile(): boolean };
    rmSync(path: string, opts: { recursive: true; force: true }): void;
  };
  const node = (globalThis as unknown as { process: { getBuiltinModule(id: string): unknown } }).process;
  const fs = node.getBuiltinModule('node:fs') as Fs;
  const os = node.getBuiltinModule('node:os') as { tmpdir(): string };
  const here = decodeURIComponent(new URL(import.meta.url).pathname);
  const uiRoot = here.replace(/\/src\/dev\/[^/]+$/, '');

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
      const withMarker = files.filter((f) => fs.readFileSync(f, 'utf8').includes(MARKER));
      expect(withMarker).toEqual([]);
    } finally {
      fs.rmSync(outDir, { recursive: true, force: true });
    }
  }, 180_000);
});
