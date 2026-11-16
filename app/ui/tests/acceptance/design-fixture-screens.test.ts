// Fixture screens each show their own state, so screenshots of different screens
// never come out the same: a selected tree row, a dirty/pinned/preview tab set,
// a focused URL field, the headers and body sub-tabs, and a workspace start
// screen with no tree whose template buttons sit on one line.

import { cleanup, render, waitFor } from '@testing-library/svelte';
import { beforeEach, describe, expect, it } from 'vitest';
import App from '../../src/App.svelte';
import { FIXTURE_SCREENS, installFixture } from '../../src/dev/fixture';
import { parseCss, selectors, source, type Rule } from './design-css';
import { byTestId, installBrowserStubs, one, tabs } from './harness';

const html = () => document.documentElement;

function resetPage() {
  cleanup();
  for (const attr of ['class', 'style', 'data-theme', 'data-theme-ready', 'data-fixture-ready']) html().removeAttribute(attr);
}

async function bootFixture(screen: string) {
  resetPage();
  installBrowserStubs({ darkScheme: false });
  await installFixture(screen, 'light');
  render(App);
  await waitFor(() => expect(html().hasAttribute('data-fixture-ready')).toBe(true), { timeout: 4000 });
}

const selectedRows = () => byTestId('tree-row').filter((r) => r.hasAttribute('data-selected'));
const selectedTab = (testid: string) => one(testid)?.getAttribute('aria-selected');

const LANDMARKS = [
  'sidebar-tree',
  'tabbar',
  'url-bar',
  'kv-table',
  'body-editor',
  'request-settings',
  'response-viewer',
  'sent-panel',
  'settings-screen',
  'toast-stack',
  'confirm-dialog',
  'conflict-dialog',
  'ws-template-demo',
];

/** What the screen shows, independent of theme: regions present, selection, tab flags, sub-tab, focus. */
function signature(): string {
  const tabEls = tabs();
  const count = (attr: string) => tabEls.filter((t) => t.hasAttribute(attr)).length;
  return JSON.stringify({
    regions: LANDMARKS.filter((id) => one(id) !== null),
    toasts: byTestId('toast').length,
    rows: byTestId('tree-row').length,
    selectedRows: selectedRows().map((r) => r.dataset.id),
    tabs: { all: tabEls.length, dirty: count('data-dirty'), pinned: count('data-pinned'), preview: count('data-preview') },
    subTab: Array.from(document.querySelectorAll('[data-testid^="req-tab-"][aria-selected="true"]')).map(
      (el) => (el as HTMLElement).dataset.testid,
    ),
    autoHeaders: one('auto-headers-toggle')?.getAttribute('aria-expanded') ?? null,
    focus: (document.activeElement as HTMLElement | null)?.dataset?.testid ?? null,
  });
}

describe('each fixture screen shows its own state', () => {
  beforeEach(() => resetPage());

  it('sidebar has exactly one selected tree row', async () => {
    await bootFixture('sidebar');
    expect(selectedRows()).toHaveLength(1);
  });

  it('tabs shows at least three tabs including a dirty, a pinned and a preview tab', async () => {
    await bootFixture('tabs');
    const all = tabs();
    expect(all.length).toBeGreaterThanOrEqual(3);
    expect(all.filter((t) => t.hasAttribute('data-dirty')).length).toBeGreaterThanOrEqual(1);
    expect(all.filter((t) => t.hasAttribute('data-pinned')).length).toBeGreaterThanOrEqual(1);
    expect(all.filter((t) => t.hasAttribute('data-preview')).length).toBeGreaterThanOrEqual(1);
  });

  it('url-bar has the URL field focused', async () => {
    await bootFixture('url-bar');
    expect(one('url-input')).not.toBeNull();
    expect(document.activeElement).toBe(one('url-input'));
  });

  it('kv-table shows the Headers sub-tab with automatic headers expanded', async () => {
    await bootFixture('kv-table');
    expect(selectedTab('req-tab-headers')).toBe('true');
    expect(one('auto-headers-toggle')?.getAttribute('aria-expanded')).toBe('true');
  });

  it('body-editor shows the Body sub-tab with a JSON body', async () => {
    await bootFixture('body-editor');
    expect(selectedTab('req-tab-body')).toBe('true');
    expect((one('body-mode') as HTMLSelectElement | null)?.value).toBe('json');
    expect(document.querySelector('[data-testid="body-editor"] .cm-content')?.textContent ?? '').toContain('{');
  });

  it('no two of the twelve screens share the same DOM state', async () => {
    const seen = new Map<string, string>();
    for (const screen of FIXTURE_SCREENS) {
      await bootFixture(screen);
      const sig = signature();
      expect(seen.get(sig), `${screen} looks the same as ${seen.get(sig)}: ${sig}`).toBeUndefined();
      seen.set(sig, screen);
    }
    expect(seen.size).toBe(FIXTURE_SCREENS.length);
  }, 60_000);
});

describe('workspace start screen', () => {
  beforeEach(() => resetPage());

  it('shows no request tree while no workspace is open', async () => {
    await bootFixture('workspace-start');
    expect(one('ws-template-demo')).not.toBeNull();
    expect(byTestId('tree-row')).toHaveLength(0);
    await new Promise((r) => setTimeout(r, 200));
    expect(byTestId('tree-row')).toHaveLength(0);
  });

  it('keeps the template buttons on one line without fixed button widths', async () => {
    await bootFixture('workspace-start');
    const empty = one('ws-template-empty');
    const demo = one('ws-template-demo');
    expect(empty).not.toBeNull();
    expect(demo).not.toBeNull();

    let group: HTMLElement | null = empty!.parentElement;
    while (group && !group.contains(demo)) group = group.parentElement;
    expect(group).not.toBeNull();

    const menu = source('lib/components/workspace/WorkspaceMenu.svelte');
    const rules = parseCss(menu.match(/<style[^>]*>([\s\S]*?)<\/style>/)?.[1] ?? '').filter((r) => r.at.length === 0);
    const classes = Array.from(group!.classList).filter((c) => !c.startsWith('svelte-'));
    const own = (r: Rule) => selectors(r).some((s) => classes.some((c) => s === `.${c}`));
    const groupRules = rules.filter(own);
    expect(groupRules.length, `no style rule for the template group (${classes.join(' ')})`).toBeGreaterThan(0);

    const decl = (prop: string) => {
      let v: string | undefined;
      for (const r of groupRules) for (const d of r.decls) if (d.prop === prop) v = d.value.trim();
      return v;
    };
    const display = decl('display') ?? '';
    // One column: a grid with a single column track, or a flex column.
    const columns = decl('grid-template-columns') ?? '';
    let depth = 0;
    const topLevel = columns.replace(/[()]|[^()]/g, (c) => {
      if (c === '(') depth++;
      if (c === ')') depth--;
      return depth > 0 || c === ')' ? '' : c;
    });
    const tracks = topLevel.trim().split(/\s+/).filter(Boolean);
    const singleTrack = tracks.length === 1 && (!/^repeat$/i.test(tracks[0]) || /^repeat\(\s*1\s*,/i.test(columns.trim()));
    const oneColumn =
      (/flex/.test(display) && decl('flex-direction') === 'column') ||
      (/grid/.test(display) && decl('grid-auto-flow') !== 'column' && singleTrack);
    expect(oneColumn, `template group display=${display} grid-template-columns=${columns} flex-direction=${decl('flex-direction')}`).toBe(true);

    // Buttons inside the group size to their (translated) label.
    const inside = rules.filter((r) => selectors(r).some((s) => classes.some((c) => s.startsWith(`.${c} `))));
    for (const r of inside) {
      for (const d of r.decls) {
        if (!/^(inline-size|width|min-inline-size|min-width)$/.test(d.prop)) continue;
        expect(d.value, `${r.selector} { ${d.prop}: ${d.value} }`).toMatch(/^(auto|min-content|max-content|fit-content|0)$/);
      }
    }
  });
});
