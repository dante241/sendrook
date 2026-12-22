// The screens rebuild the artboard data (Import.dc.html,
// DragDrop.dc.html) on the committed components and are checked through their existing testids and classes
// (import-*, drop-overlay-*, resp-tab-<id>, tree-row, dragging / drop-into / drop-before), the artboard text
// ("Dropped from Finder…", team.postman_collection.json) and the IPC of a fresh mock per boot (one
// `import_preview_paths` with the artboard's 4 paths, no pasted text).
//
// The interop fixture screens: `import` reaches its Review step through the drop path with the
// artboard's batch, `drag-drop` is the main window with the drop overlay over a sidebar row mid-drag.
//
// Clause → test:
//   AC-18.b  import: drop of 4 paths → one `import_preview_paths`, "Import 4 files", 6 rows, "Import 67 Requests"
//   AC-18.c  drag-drop: overlay "Drop to import" naming the hovered file, Headers response tab, HTML5 drag-demo
//            on a sidebar row, nothing parsed while hovering
//   AC-18.a  screens.json: no `phase: "M4C"` mask, no "single pasted source" cause
//   AC-19    responsive.js SCREENS lists import and drag-drop

import { cleanup, waitFor } from '@testing-library/svelte';
import { afterAll, beforeEach, describe, expect, it } from 'vitest';
import { calls } from '../test/ipc-mock';

const FIXTURE = Object.values(
  import.meta.glob<{ installFixture(screen: string, theme: 'light' | 'dark'): Promise<void> }>('./fixture.ts', {
    eager: true,
  }),
)[0]!;
const BUILT = Object.keys(import.meta.glob('./screens/*.ts')).map((p) => p.replace(/^\.\/screens\/(.*)\.ts$/, '$1'));

const html = () => document.documentElement;
const before = window.location.href;
const one = (id: string) => document.querySelector<HTMLElement>(`[data-testid="${id}"]`);
const all = (id: string) => [...document.querySelectorAll<HTMLElement>(`[data-testid="${id}"]`)];
const textOf = (el: Element | null | undefined) => (el?.textContent ?? '').replace(/\s+/g, ' ').trim();

function resetPage() {
  cleanup();
  for (const attr of [...html().getAttributeNames()]) {
    if (attr.startsWith('data-') || attr === 'lang' || attr === 'class' || attr === 'style')
      html().removeAttribute(attr);
  }
  document.body.innerHTML = '<div id="app"></div>';
}

/** Boots `screen` in `theme` (en) and waits until it is ready or reports an error. */
async function boot(screen: string, theme: 'light' | 'dark') {
  expect(BUILT, `screens/${screen}.ts`).toContain(screen);
  window.history.replaceState(null, '', `/?fixture=${screen}&theme=${theme}&lang=en`);
  void FIXTURE.installFixture(screen, theme).catch(() => undefined);
  await waitFor(
    () => expect(html().hasAttribute('data-fixture-ready') || html().hasAttribute('data-fixture-error')).toBe(true),
    { timeout: 8000 },
  );
  expect(html().getAttribute('data-fixture-error'), screen).toBeNull();
}

beforeEach(() => resetPage());
afterAll(() => {
  window.history.replaceState(null, '', before);
  resetPage();
});

describe('import fixture', () => {
  it.for(['light', 'dark'] as const)(
    'drops 4 paths and opens Review on the artboard batch (%s)',
    { timeout: 60_000 },
    async (theme) => {
      await boot('import', theme);
      await waitFor(() => expect(one('import-step-review')?.getAttribute('aria-pressed')).toBe('true'));
      // The fixture serves IPC from a fresh mock per boot: these are the calls of this boot only.
      const previews = calls('import_preview_paths') as Array<{ paths: string[] }>;
      expect(previews, 'one preview of the dropped paths').toHaveLength(1);
      expect(previews[0]!.paths).toHaveLength(4);
      expect(calls('import_preview_text'), 'nothing pasted').toHaveLength(0);
      const dialog = one('import-dialog');
      expect(textOf(dialog)).toContain('Import 4 files');
      expect(textOf(one('import-caption'))).toMatch(/^Dropped/);
      expect(all('import-row')).toHaveLength(6);
      expect(textOf(one('import-commit'))).toBe('Import 67 Requests');
    },
  );
});

describe('drag-drop fixture', () => {
  it('shows the drop overlay over the main window with a sidebar row mid-drag', async () => {
    await boot('drag-drop', 'light');
    expect(one('drop-overlay'), 'overlay').not.toBeNull();
    expect(textOf(one('drop-overlay-title'))).toBe('Drop to import');
    expect(textOf(one('drop-overlay-caption'))).toBe('team.postman_collection.json');
    expect(one('resp-tab-headers')?.getAttribute('aria-selected'), 'Headers response tab').toBe('true');
    const rows = all('tree-row');
    expect(
      rows.filter((r) => r.classList.contains('dragging')),
      'a sidebar row being dragged',
    ).toHaveLength(1);
    expect(
      rows.filter((r) => r.classList.contains('drop-into') || r.classList.contains('drop-before')),
      'a sidebar row under the drag',
    ).toHaveLength(1);
    expect(calls('import_preview_paths'), 'nothing parsed while hovering (D6)').toHaveLength(0);
    expect(one('import-dialog'), 'no sheet while hovering').toBeNull();
  }, 60_000);
});

describe('fidelity and responsive config', () => {
  const node = (globalThis as unknown as { process: { getBuiltinModule(id: string): unknown; cwd(): string } }).process;
  const repo = `${node.cwd().replace(/\/$/, '')}/../..`;

  /** Every object in the parsed `screens.json`, nested ones included (pairs, regions, masks, exempt areas). */
  function objects(v: unknown, out: Record<string, unknown>[] = []): Record<string, unknown>[] {
    if (Array.isArray(v)) v.forEach((x) => objects(x, out));
    else if (v && typeof v === 'object') {
      out.push(v as Record<string, unknown>);
      Object.values(v).forEach((x) => objects(x, out));
    }
    return out;
  }

  it('screens.json keeps no M4C mask and no "single pasted source" cause (AC-18.a)', () => {
    const fs = node.getBuiltinModule('node:fs') as { readFileSync(path: string, enc: 'utf8'): string };
    const all = objects(JSON.parse(fs.readFileSync(`${repo}/tools/fidelity/screens.json`, 'utf8')));
    expect(all.length, 'screens.json parsed').toBeGreaterThan(0);
    expect(all.filter((o) => o.phase === 'M4C').map((o) => o.reason)).toEqual([]);
    const pasted = (s: unknown) => typeof s === 'string' && s.includes('single pasted source');
    expect(all.filter((o) => pasted(o.cause) || pasted(o.reason)).map((o) => o.name ?? o.reason)).toEqual([]);
  });

  it('the responsive gate renders import and drag-drop (AC-19)', () => {
    const { execFileSync } = node.getBuiltinModule('node:child_process') as {
      execFileSync(cmd: string, args: string[], opts: { encoding: 'utf8' }): string;
    };
    const gate = `${repo}/tools/fidelity/responsive.js`;
    // A bare Windows path is not a valid module specifier, so import through a file: URL.
    const script = `import('node:url').then((u) => import(u.pathToFileURL(${JSON.stringify(gate)}).href)).then((m) => console.log(JSON.stringify(m.SCREENS)))`;
    const SCREENS = JSON.parse(execFileSync('node', ['--input-type=module', '-e', script], { encoding: 'utf8' })) as {
      screen: string;
    }[];
    expect(SCREENS.map((s) => s.screen)).toEqual(expect.arrayContaining(['import', 'drag-drop']));
  });
});
