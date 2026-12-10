import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { FluentBundle, FluentResource } from '@fluent/bundle';
import { get, type Readable } from 'svelte/store';
import { afterEach, describe, expect, it, vi } from 'vitest';
import App from '../../../App.svelte';
import { calls, mockCommands } from '../../../test/ipc-mock';
import type { CommandName } from '../../ipc';
import { settings } from '../../stores/settings';

const sources = import.meta.glob('../../../../../../locales/*/*.ftl', {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;

function tr(language: string, id: string): string {
  for (const l of [language, 'en']) {
    const bundle = new FluentBundle(l, { useIsolating: false });
    for (const [path, text] of Object.entries(sources)) {
      if (path.includes(`/locales/${l}/`)) bundle.addResource(new FluentResource(text));
    }
    const msg = bundle.getMessage(id);
    if (msg?.value) return bundle.formatPattern(msg.value);
  }
  return id;
}

type Handlers = Partial<Record<CommandName, (args: any) => unknown>>;

function userSettings(patch: Record<string, unknown> = {}): any {
  return {
    language: 'en',
    theme: 'Light',
    editor_font: null,
    editor_font_size: 13,
    ui_zoom_pct: 100,
    layout: { orientation: 'Vertical', sidebar_visible: true, sidebar_px: 260, split_ratio: 0.5 },
    defaults: {},
    ca_cert_path: null,
    display_limit_bytes: 2097152,
    allow_outside_workspace: false,
    recent_workspaces: ['/w'],
    ...patch,
  };
}

function world(initial: any): Handlers {
  let current = initial;
  let revision = 0;
  const tree = { root: '/w', name: 'Demo WS', read_only: false, nodes: [] };
  return {
    app_info: () => ({ version: '0.1.0', system_locale: 'en-US', settings_path: '/data/settings.json', data_dir: '/data', startup_ms: 1 }),
    settings_get: () => ({ settings: current, revision }),
    settings_set: (a) => {
      current = a.settings;
      revision += 1;
      return { settings: current, revision };
    },
    window_bootstrap: () => ({
      label: 'main',
      window_key: 'main',
      workspace: null,
      startup_workspace: current.recent_workspaces?.[0] ?? null,
      tabs: [],
      active_tab: null,
      secondary_tab: null,
      settings: { settings: current, revision },
    }),
    workspace_open: () => ({ tree, warnings: [] }),
    workspace_tree: () => tree,
    workspace_recent: () => current.recent_workspaces,
    workspace_local_get: () => ({ tabs: [], active_tab: null, secondary_tab: null, focused_pane: 'primary' }),
    workspace_local_set: () => null,
    workspace_dirty: () => [],
  };
}

async function boot(initial: any = userSettings()) {
  cleanup();
  // Settings are module state: each boot starts unloaded, like a fresh page.
  settings.reset();
  mockCommands(world(initial));
  render(App);
  await waitFor(() => expect(calls('workspace_local_get').length).toBeGreaterThan(0));
  await waitFor(() => expect(one('split-pane')).not.toBeNull());
}

function one(id: string): HTMLElement | null {
  return document.querySelector<HTMLElement>(`[data-testid="${id}"]`);
}

/** Hidden = detached, `hidden`, `aria-hidden`, or not rendered (`display: none` / `visibility: hidden`). */
function shown(el: HTMLElement | null): boolean {
  if (!el || !el.isConnected) return false;
  for (let e: HTMLElement | null = el; e; e = e.parentElement) {
    if (e.hidden || e.getAttribute('aria-hidden') === 'true') return false;
    const style = getComputedStyle(e);
    if (style.display === 'none' || style.visibility === 'hidden') return false;
  }
  return true;
}

function pressMod(key: string, code: string, alt = false) {
  fireEvent.keyDown(document.activeElement ?? document.body, { key, code, ctrlKey: true, altKey: alt, bubbles: true });
}

/**
 * jsdom has no layout engine: every element measures as a `px`×`px` box at the origin, whatever
 * element or API (rect, client/offset size) the split pane uses to turn pointer positions into a share.
 */
function viewport(px: number) {
  vi.spyOn(Element.prototype, 'getBoundingClientRect').mockReturnValue({
    x: 0, y: 0, left: 0, top: 0, width: px, height: px, right: px, bottom: px, toJSON: () => ({}),
  } as DOMRect);
  vi.spyOn(Element.prototype, 'clientWidth', 'get').mockReturnValue(px);
  vi.spyOn(Element.prototype, 'clientHeight', 'get').mockReturnValue(px);
  vi.spyOn(HTMLElement.prototype, 'offsetWidth', 'get').mockReturnValue(px);
  vi.spyOn(HTMLElement.prototype, 'offsetHeight', 'get').mockReturnValue(px);
}

/**
 * Drags the splitter from `from` px (where it currently sits) to `to` px on both axes, so absolute
 * and delta-based splitters land on the same share. Events follow a real browser: each pointer event
 * is followed by its compatibility mouse event unless the pointerdown was default-prevented.
 */
async function drag(from: number, to: number) {
  const splitter = one('splitter')!;
  const at = (x: number, buttons: number) => ({ pointerId: 1, button: 0, buttons, clientX: x, clientY: x });
  const compat = await fireEvent.pointerDown(splitter, at(from, 1));
  if (compat) await fireEvent.mouseDown(splitter, at(from, 1));
  await fireEvent.pointerMove(splitter, at(to, 1));
  if (compat) await fireEvent.mouseMove(splitter, at(to, 1));
  await fireEvent.pointerUp(splitter, at(to, 0));
  if (compat) await fireEvent.mouseUp(splitter, at(to, 0));
}

function lastSettings(): any {
  const all = calls('settings_set') as any[];
  return all[all.length - 1]?.settings;
}

function savedRatio(): number {
  return lastSettings()?.layout?.split_ratio;
}

/** `layout.split_ratio` held by the `settings` store, when the store exposes the settings value. */
function storeRatio(): unknown {
  const store = settings as unknown as Partial<Readable<any>>;
  const value = typeof store.subscribe === 'function' ? get(store as Readable<any>) : undefined;
  return value?.layout?.split_ratio;
}

afterEach(() => vi.restoreAllMocks());

describe('split pane', () => {
  it('Mod+Alt+L toggles the orientation and back (AC-13.a)', async () => {
    await boot();
    const initial = one('split-pane')?.dataset.orientation;
    expect(initial).toBeTruthy();
    pressMod('l', 'KeyL', true);
    await waitFor(() => expect(one('split-pane')?.dataset.orientation).not.toBe(initial));
    await waitFor(() => expect(lastSettings()?.layout?.orientation).toBe('Horizontal'));
    pressMod('l', 'KeyL', true);
    await waitFor(() => expect(one('split-pane')?.dataset.orientation).toBe(initial));
    await waitFor(() => expect(lastSettings()?.layout?.orientation).toBe('Vertical'));
  });

  it('dragging the splitter to 30% saves layout.split_ratio 0.3 via settings_set (AC-13.b)', async () => {
    await boot();
    viewport(1000);
    await drag(500, 300);
    await waitFor(() => expect(savedRatio()).toBeCloseTo(0.3, 5));
  });

  it('the ratio is clamped to 0.15–0.85 (AC-13.e)', async () => {
    await boot();
    viewport(1000);
    await drag(500, 20);
    await waitFor(() => expect(savedRatio()).toBeCloseTo(0.15, 5));
    await drag(150, 990);
    await waitFor(() => expect(savedRatio()).toBeCloseTo(0.85, 5));
  });

  it('resizing the window keeps the stored ratio (AC-13.f)', async () => {
    await boot();
    viewport(1000);
    await drag(500, 300);
    await waitFor(() => expect(calls('settings_set').length).toBeGreaterThan(0));
    await new Promise((r) => setTimeout(r, 20));
    const captured = savedRatio();
    expect(typeof captured).toBe('number');
    const before = calls('settings_set').length;
    viewport(2000);
    window.dispatchEvent(new Event('resize'));
    await new Promise((r) => setTimeout(r, 50));
    for (const c of (calls('settings_set') as any[]).slice(before)) {
      expect(c.settings.layout.split_ratio).toBe(captured);
    }
    const held = storeRatio();
    if (held !== undefined) expect(held).toBe(captured);
  });
});

describe('sidebar', () => {
  it('Mod+B hides and shows the sidebar (AC-13.c)', async () => {
    await boot();
    expect(shown(one('sidebar'))).toBe(true);
    pressMod('b', 'KeyB');
    await waitFor(() => expect(shown(one('sidebar'))).toBe(false));
    pressMod('b', 'KeyB');
    await waitFor(() => expect(shown(one('sidebar'))).toBe(true));
  });
});

describe('status bar', () => {
  it('shows the workspace name, the no-env label and the manual proxy host (AC-13.d)', async () => {
    await boot(userSettings({ network: { proxy_mode: 'manual', proxy_url: 'http://proxy.corp:3128' } }));
    await waitFor(() => expect(one('status-workspace')?.textContent).toContain('Demo WS'));
    expect(tr('en', 'status-env-none')).not.toBe('status-env-none');
    expect(one('status-env')?.querySelector('.face')?.textContent?.trim()).toBe(tr('en', 'status-env-none'));
    expect(shown(one('status-proxy'))).toBe(true);
    expect(one('status-proxy')?.textContent?.trim()).toBe('Proxy: proxy.corp:3128');
  });

  it('shows the system proxy when the settings carry no network section (AC-13.e)', async () => {
    await boot();
    await waitFor(() => expect(one('status-workspace')?.textContent).toContain('Demo WS'));
    expect(one('status-proxy')?.textContent?.trim()).toBe(tr('en', 'status-proxy-system'));
  });
});
