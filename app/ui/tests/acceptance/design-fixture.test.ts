// Dev fixture mode for screenshots: booted through the entry on `?fixture=`, a screen that is not
// offered or has no module yet is reported on `<html>` instead of a blank window, and nothing of
// the fixture is reachable from a normal (or production) boot.

import { waitFor } from '@testing-library/svelte';
import { afterAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { FIXTURE_SCREENS } from '../../src/dev/fixture';
import { source } from './design-css';
import { installBrowserStubs } from './harness';

const appSources = import.meta.glob(['../../src/**/*.ts', '../../src/**/*.svelte', '!../../src/dev/**', '!../../src/**/*.test.ts'], {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;

const built = new Set(Object.keys(import.meta.glob('../../src/dev/screens/*.ts')).map((p) => p.replace(/^.*\/(.*)\.ts$/, '$1')));

const html = () => document.documentElement;
const before = window.location.href;

function resetPage() {
  for (const attr of [...html().getAttributeNames()]) {
    if (attr.startsWith('data-') || attr === 'class' || attr === 'style' || attr === 'lang') html().removeAttribute(attr);
  }
  document.body.innerHTML = '<div id="app"></div>';
}

async function bootEntry(search: string) {
  resetPage();
  installBrowserStubs();
  window.history.replaceState({}, '', `/${search}`);
  vi.resetModules();
  await import('../../src/main');
}

afterAll(() => {
  window.history.replaceState({}, '', before);
  resetPage();
});

describe('fixture mode', () => {
  beforeEach(() => resetPage());

  it('an unknown screen is marked on <html>, never ready, and the page lists the valid screens', async () => {
    await bootEntry('?fixture=nope&theme=light');
    await waitFor(() => expect(html().getAttribute('data-fixture-error')).toBe('unknown-screen'));
    expect(html().hasAttribute('data-fixture-ready')).toBe(false);
    const text = document.body.textContent ?? '';
    for (const id of FIXTURE_SCREENS) expect(text).toContain(id);
  });

  it('a listed screen without a module is marked screen-not-built', async (ctx) => {
    const missing = FIXTURE_SCREENS.find((s) => !built.has(s));
    if (!missing) return ctx.skip();
    await bootEntry(`?fixture=${missing}&theme=dark&lang=vi`);
    await waitFor(() => expect(html().getAttribute('data-fixture-error')).toBe('screen-not-built'));
    expect(html().hasAttribute('data-fixture-ready')).toBe(false);
  });

  it('the fixture module is only loaded lazily from a dev-only branch of the entry', () => {
    const main = source('main.ts');
    expect(main).not.toMatch(/^\s*import\s[^;]*['"]\.\/dev\//m);
    expect(main).toMatch(/import\.meta\.env\.DEV/);
    expect(main).toMatch(/import\(\s*['"]\.\/dev\//);
    const leaks = Object.entries(appSources)
      .filter(([, text]) => text.includes('SENDROOK_FIXTURE'))
      .map(([path]) => path);
    expect(leaks).toEqual([]);
  });
});
