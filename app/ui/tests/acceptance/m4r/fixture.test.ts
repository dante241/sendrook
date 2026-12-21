// Fixture harness: the screen table, one module per screen, ready in light and dark with the
// screen's root, locale from `lang`, unknown screens, and no fixture code in a production build
// (AC-28.a–d). Boots the real `src/main.ts` on `/?fixture=…`.
//
// | Clause  | Tests |
// | AC-28.a | ac28_a_screen_table, ac28_a_screen_module_exists, ac28_a_ready_with_root (light + dark) |
// | AC-28.b | ac28_b_lang_vi_applied_before_ready, ac28_b_unknown_lang_is_en |
// | AC-28.c | ac28_c_unknown_screen |
// | AC-28.d | ac28_d_no_fixture_marker_in_production_build |

import { afterAll, describe, expect, it } from 'vitest';
import { bootEntry, exists, fixtureReady, load, resetPage, settle } from './helpers';

const SCREENS: [string, string][] = [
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
  ['settings-data', 'settings-window'],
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
  // M7A D24: the GraphQL and realtime protocol screens.
  ['graphql', 'graphql-editor'],
  ['realtime', 'realtime-editor'],
  // M7B AC-23: the gRPC and MCP screens.
  ['grpc', 'grpc-editor'],
  ['mcp', 'mcp-editor'],
  // The Socket.IO and GraphQL subscribe screens.
  ['realtime-sio', 'realtime-editor'],
  ['graphql-subscribe', 'graphql-editor'],
  // The MQTT and SOAP screens.
  ['realtime-mqtt', 'realtime-editor'],
  ['soap', 'soap-editor'],
  // The API Design window: the editor with its problems, the Docs Preview, the Sync, New Spec and
  // Move to Trash sheets, the mock bar of a mock that failed to start.
  ['apidesign', 'spec-problems'],
  ['apidesign-docs', 'spec-docs'],
  ['apidesign-sync', 'spec-sync-sheet'],
  ['apidesign-name', 'spec-name-sheet'],
  ['apidesign-delete', 'spec-delete-sheet'],
  ['apidesign-mock', 'mock-bar'],
  // The Git window: the merge conflict of the artboard, a file's diff with no merge running, the New
  // Branch sheet with a long name typed.
  ['git', 'git-window'],
  ['git-diff', 'git-window'],
  ['git-branch', 'prompt-dialog'],
  // The Extensions window: the Cognito Auth plugin with its permission card; the preview sheet of a theme file
  // that replaces an installed theme; a request template opened from the URL; no plugin installed, on the theme
  // in use with its Themes gallery. The auth editor of a request whose plugin is not installed, on its banner.
  ['extensions', 'ext-plugin-permissions'],
  ['extensions-preview', 'ext-preview-sheet'],
  ['extensions-template', 'ext-template-preview'],
  ['extensions-no-plugins', 'ext-gallery'],
  ['auth-plugin-missing', 'auth-plugin-banner'],
  // The AI assistant: a reviewed artifact after a send, the MCP server card under it connected to Claude Desktop;
  // the panel while the assistant is off; the Agent demo done, and waiting for Continue; its Settings section.
  ['assistant', 'assistant-artifact'],
  ['assistant-checks', 'assistant-artifact'],
  ['assistant-off', 'assistant-off'],
  ['assistant-agent', 'assistant-agent-step'],
  ['assistant-agent-review', 'assistant-agent-review'],
  ['settings-assistant', 'settings-assistant'],
  // The MCP server's Activity sheet over the main window; the Allow / Deny Alert of a send asked by a client.
  ['mcp-activity', 'mcp-activity-sheet'],
  ['mcp-ask', 'mcp-ask-alert'],
  // The Update sheet over the main window in the UpdateAbout artboard state (M13 AC-09).
  ['update', 'update-sheet'],
];

const html = () => document.documentElement;
const root = (id: string) => document.querySelector(`[data-testid="${id}"]`);

afterAll(() => resetPage());

describe('fixture harness', () => {
  // First: an unknown screen must not depend on any screen module having loaded before.
  it('ac28_c_unknown_screen', async () => {
    await bootEntry('?fixture=nope&theme=light');
    await settle(400);
    expect(html().getAttribute('data-fixture-error')).toBe('unknown-screen');
    expect(html().hasAttribute('data-fixture-ready')).toBe(false);
  });

  it('ac28_a_screen_table', async () => {
    const { FIXTURE_SCREENS } = await load<{ FIXTURE_SCREENS: unknown }>('dev/fixture.ts');
    const ids = Array.isArray(FIXTURE_SCREENS) ? FIXTURE_SCREENS : Object.keys(FIXTURE_SCREENS as object);
    expect([...ids].sort()).toEqual(SCREENS.map(([s]) => s).sort());
  });

  it.each(SCREENS)('ac28_a_screen_module_exists %s', (screen) => {
    expect(exists(`dev/screens/${screen}.ts`), `src/dev/screens/${screen}.ts`).toBe(true);
  });

  for (const theme of ['light', 'dark'] as const) {
    it.each(SCREENS)(`ac28_a_ready_with_root %s (${theme})`, async (screen, testid) => {
      await bootEntry(`?fixture=${screen}&theme=${theme}&lang=en`);
      await fixtureReady();
      expect(html().hasAttribute('data-fixture-error')).toBe(false);
      expect(root(testid), `${screen}: [data-testid=${testid}]`).not.toBeNull();
      expect(html().dataset.theme).toBe(screen === 'main-dark' ? 'dark' : theme);
    }, 20_000);
  }

  it('ac28_b_lang_vi_applied_before_ready', async () => {
    const seen: (string | null)[] = [];
    const watch = new MutationObserver(() => {
      if (html().hasAttribute('data-fixture-ready')) seen.push(html().getAttribute('lang'));
    });
    watch.observe(html(), { attributes: true });
    await bootEntry('?fixture=main&theme=light&lang=vi');
    await fixtureReady();
    watch.disconnect();
    expect(html().lang).toBe('vi');
    expect(seen[0]).toBe('vi');
  }, 20_000);

  it('ac28_b_unknown_lang_is_en', async () => {
    await bootEntry('?fixture=main&theme=light&lang=xx');
    await fixtureReady();
    expect(html().lang).toBe('en');
  }, 20_000);
});

describe('production build', () => {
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
  // The acceptance config runs from `app/ui`; under jsdom `import.meta.url` is not a file URL.
  const uiRoot = node.cwd().replace(/\/$/, '');

  it('ac28_d_no_fixture_marker_in_production_build', async () => {
    const { build } = await import('vite');
    const outDir = fs.mkdtempSync(`${os.tmpdir()}/sendrook-m4r-dist-`);
    try {
      await build({ root: uiRoot, configFile: `${uiRoot}/vite.config.ts`, mode: 'production', logLevel: 'silent', build: { outDir, emptyOutDir: true } });
      const files = fs
        .readdirSync(outDir, { recursive: true })
        .map((f) => `${outDir}/${f}`)
        .filter((f) => fs.statSync(f).isFile());
      expect(files.some((f) => f.endsWith('.js'))).toBe(true);
      expect(files.filter((f) => fs.readFileSync(f, 'utf8').includes('SENDROOK_FIXTURE'))).toEqual([]);
    } finally {
      fs.rmSync(outDir, { recursive: true, force: true });
    }
  }, 180_000);
});
