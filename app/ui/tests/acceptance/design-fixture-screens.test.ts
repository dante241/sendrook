// Every registered fixture screen module (`src/dev/screens/<screen>.ts`) is an offered screen and
// boots through the entry to `data-fixture-ready` with its root on the page, in light and in dark.

import { waitFor } from '@testing-library/svelte';
import { afterAll, describe, expect, it, vi } from 'vitest';
import { FIXTURE_SCREENS, type FixtureScreenModule } from '../../src/dev/fixture';
import { installBrowserStubs } from './harness';

const MODULES = import.meta.glob<{ default: FixtureScreenModule }>('../../src/dev/screens/*.ts');
const SCREENS = Object.keys(MODULES)
  .map((path) => [path.replace(/^.*\/(.*)\.ts$/, '$1'), MODULES[path]] as const)
  .sort(([a], [b]) => a.localeCompare(b));

/** Screens whose root the table fixes: the GraphQL, Realtime, gRPC, MCP, Socket.IO, GraphQL subscribe, MQTT and SOAP
 *  windows are ready on the request pane; the API Design window on its Problems panel, Docs Preview, Sync sheet,
 *  New Spec sheet, Move to Trash sheet or mock bar; the Git window (merge conflict, diff) on itself, its New Branch
 *  sheet on the prompt dialog; the Extensions window on the Cognito Auth permission card, its theme preview sheet,
 *  a template or (no plugin installed) its Themes gallery; the auth editor of a missing plugin on its banner. */
const TABLE: [screen: string, root: string][] = [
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
];

const html = () => document.documentElement;
const before = window.location.href;

function resetPage() {
  for (const attr of [...html().getAttributeNames()]) {
    if (attr.startsWith('data-') || attr === 'class' || attr === 'style' || attr === 'lang') html().removeAttribute(attr);
  }
  document.body.innerHTML = '<div id="app"></div>';
}

afterAll(() => {
  window.history.replaceState({}, '', before);
  resetPage();
});

describe('registered fixture screens', () => {
  it('every module is an offered screen with a root test id', async () => {
    for (const [screen, load] of SCREENS) {
      expect(FIXTURE_SCREENS as readonly string[], screen).toContain(screen);
      const module = (await load()).default;
      expect(module.root, screen).toMatch(/^[a-z][a-z0-9-]*$/);
      expect(module.setup, screen).toBeTypeOf('function');
    }
  });

  it('the table screens are registered with their roots', async () => {
    for (const [screen, root] of TABLE) {
      const load = SCREENS.find(([s]) => s === screen)?.[1];
      expect(load, `screens/${screen}.ts`).toBeDefined();
      expect((await load!()).default.root, screen).toBe(root);
    }
  });

  it.for(['light', 'dark'] as const)('every module is ready with its root (%s)', { timeout: 600_000 }, async (theme) => {
    for (const [screen, load] of SCREENS) {
      const { root } = (await load()).default;
      resetPage();
      installBrowserStubs({ darkScheme: theme === 'dark' });
      window.history.replaceState({}, '', `/?fixture=${screen}&theme=${theme}&lang=en`);
      vi.resetModules();
      await import('../../src/main');
      await waitFor(() => expect(html().hasAttribute('data-fixture-ready'), `${screen} (${theme}) ready`).toBe(true), { timeout: 10_000 });
      expect(html().hasAttribute('data-fixture-error'), screen).toBe(false);
      expect(document.querySelector(`[data-testid="${root}"]`), `${screen}: [data-testid=${root}]`).not.toBeNull();
    }
  });
});
