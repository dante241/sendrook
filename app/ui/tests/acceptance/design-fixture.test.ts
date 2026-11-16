// Dev fixture mode for screenshots: twelve named screens booted on sample data
// with the requested theme and a ready marker, a readable error for unknown
// screens, and nothing of it reachable from a normal (or production) boot.

import { cleanup, render, waitFor } from '@testing-library/svelte';
import { afterAll, beforeEach, describe, expect, it, vi } from 'vitest';
import App from '../../src/App.svelte';
import { FIXTURE_SCREENS, installFixture } from '../../src/dev/fixture';
import { source } from './design-css';
import { installBrowserStubs, one } from './harness';

const SCREENS: Record<string, string> = {
  sidebar: 'sidebar-tree',
  tabs: 'tabbar',
  'url-bar': 'url-bar',
  'kv-table': 'kv-table',
  'body-editor': 'body-editor',
  viewer: 'response-viewer',
  'sent-timeline': 'sent-panel',
  settings: 'settings-screen',
  toast: 'toast-stack',
  'dialog-confirm': 'confirm-dialog',
  'dialog-conflict': 'conflict-dialog',
  'workspace-start': 'workspace-menu',
};

const appSources = import.meta.glob(['../../src/**/*.ts', '../../src/**/*.svelte', '!../../src/dev/**', '!../../src/**/*.test.ts'], {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;

const html = () => document.documentElement;

function resetPage() {
  cleanup();
  for (const attr of ['class', 'style', 'data-theme', 'data-theme-ready', 'data-fixture-ready']) html().removeAttribute(attr);
}

async function bootFixture(screen: string, theme: 'light' | 'dark') {
  resetPage();
  installBrowserStubs({ darkScheme: theme === 'light' });
  await installFixture(screen, theme);
  render(App);
  await waitFor(() => expect(html().hasAttribute('data-fixture-ready')).toBe(true), { timeout: 4000 });
}

describe('fixture mode', () => {
  beforeEach(() => resetPage());

  it('offers exactly the twelve screens', () => {
    expect([...FIXTURE_SCREENS]).toEqual(Object.keys(SCREENS));
  });

  it.each(['light', 'dark'] as const)('boots a screen in the %s theme and marks it ready', async (theme) => {
    await bootFixture('viewer', theme);
    expect(html().dataset.theme).toBe(theme);
    expect(one('response-viewer')).not.toBeNull();
  });

  it.each(Object.entries(SCREENS))('screen %s shows %s', async (screen, testid) => {
    await bootFixture(screen, 'light');
    await waitFor(() => expect(one(testid)).not.toBeNull());
  });

  it('an unknown screen fails with the list of valid screens', async () => {
    const err = await installFixture('nope', 'light').then(
      () => null,
      (e: unknown) => e,
    );
    expect(err).toBeInstanceOf(Error);
    for (const id of Object.keys(SCREENS)) expect((err as Error).message).toContain(id);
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

  describe('entry with an unknown screen', () => {
    const before = window.location.href;
    afterAll(() => window.history.replaceState({}, '', before));

    it('shows the valid screen ids on the page instead of a blank window', async () => {
      resetPage();
      installBrowserStubs();
      document.body.innerHTML = '<div id="app"></div>';
      window.history.replaceState({}, '', '/?fixture=nope&theme=light');
      vi.resetModules();
      await import('../../src/main');
      await waitFor(() => {
        const text = document.body.textContent ?? '';
        for (const id of Object.keys(SCREENS)) expect(text).toContain(id);
      });
    });
  });
});
