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
