// The scripts fixture screens (ScriptsTests.dc.html, WorkspaceTrust.dc.html), booted through the existing loader
// `installFixture(screen, theme)` and checked through the contract's testids only: `scripts-panel`,
// `resp-tab-tests`, `tests-row`, `console-script-line`, `trust-alert*`.
//
// Contract (M5A-CONTEXT, T17): `/?fixture=scripts-tests&theme=light` → `html[data-fixture-ready]`, root
// `scripts-panel`, tab `Tests 3/3`, 3 rows, console with `console-script-line`; `/?fixture=workspace-trust&theme=light`
// → root `trust-alert` titled for "payments-api".
//
// Clause → test (AC-25.d and AC-26 are proven by the verify gates `compare.py` and `responsive.js --check`):
//   AC-25.b  scripts-tests: root scripts-panel, Tests tab 3/3, 3 result rows, ≥1 console-script-line
//   AC-25.c  workspace-trust: root trust-alert, title naming payments-api, its 3 answers
//   AC-25.a/e screens.json: no `phase: "M5"` mask anywhere; exactly one M5C mask in the whole file, on
//            scripts-tests-light, covering "Assertions (no code)" and citing D26; every mask of the two new
//            pairs (scripts-tests-light, workspace-trust-light) cites a decision code D<n>; both pairs declared

import { cleanup, waitFor } from '@testing-library/svelte';
import { afterAll, beforeEach, describe, expect, it } from 'vitest';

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

/** Boots `screen` in light (en) and waits until it is ready or reports an error. */
async function boot(screen: string) {
  expect(BUILT, `screens/${screen}.ts`).toContain(screen);
  window.history.replaceState(null, '', `/?fixture=${screen}&theme=light&lang=en`);
  void FIXTURE.installFixture(screen, 'light').catch(() => undefined);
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

describe('scripts-tests fixture (AC-25.b)', () => {
  it('shows the Scripts panel, Tests 3/3 with 3 rows and a script line in the console', async () => {
    await boot('scripts-tests');
    expect(one('scripts-panel'), 'root scripts-panel').not.toBeNull();
    expect(textOf(one('resp-tab-tests'))).toContain('3/3');
    expect(all('tests-row')).toHaveLength(3);
    expect(all('console-script-line').length).toBeGreaterThanOrEqual(1);
  }, 60_000);
});

describe('workspace-trust fixture (AC-25.c)', () => {
  it('asks whether to trust the scripts of payments-api', async () => {
    await boot('workspace-trust');
    expect(one('trust-alert'), 'root trust-alert').not.toBeNull();
    expect(textOf(one('trust-alert-title'))).toContain('payments-api');
    for (const id of ['trust-alert-trust', 'trust-alert-deny', 'trust-alert-review']) {
      expect(one(id), id).not.toBeNull();
    }
  }, 60_000);
});

describe('fidelity config', () => {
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

  it('screens.json keeps no M5 mask and its only new mask is the M5C "Assertions (no code)" one (AC-25.a, AC-25.e)', () => {
    const fs = node.getBuiltinModule('node:fs') as { readFileSync(path: string, enc: 'utf8'): string };
    const pairs = JSON.parse(fs.readFileSync(`${repo}/tools/fidelity/screens.json`, 'utf8')) as Record<
      string,
      unknown
    >[];
    const every = objects(pairs);
    expect(every.filter((o) => o.phase === 'M5').map((o) => o.reason)).toEqual([]);
    expect(pairs.map((p) => p.id)).toEqual(expect.arrayContaining(['scripts-tests-light', 'workspace-trust-light']));
    type Mask = { pair: string; phase?: string; reason?: string; label?: string; name?: string };
    const masks: Mask[] = pairs.flatMap((p) =>
      ((p.masks ?? []) as Omit<Mask, 'pair'>[]).map((m) => ({ ...m, pair: p.id as string })),
    );
    const m5c = masks.filter((m) => m.phase === 'M5C');
    expect(
      m5c.map((m) => m.pair),
      'exactly one M5C mask, on scripts-tests-light',
    ).toEqual(['scripts-tests-light']);
    const label = `${m5c[0].reason ?? ''} ${m5c[0].label ?? ''} ${m5c[0].name ?? ''}`;
    expect(label).toContain('Assertions');
    expect(m5c[0].reason).toContain('D26');
    // nor any M5C entry outside the masks lists (regions, exempt areas)
    expect(every.filter((o) => o.phase === 'M5C')).toHaveLength(1);
    // native window chrome and later-phase deferrals (M5C, M6–M13) carry no decision code; every other mask does
    const deferredOrNative = (phase = '') => phase === 'native' || /^M(5C|[6-9]|1[0-3])$/.test(phase);
    const newPairMasks = masks.filter((x) => x.pair === 'scripts-tests-light' || x.pair === 'workspace-trust-light');
    for (const m of newPairMasks.filter((x) => !deferredOrNative(x.phase)))
      expect(m.reason ?? '', `${m.pair} mask ${JSON.stringify(m)}`).toMatch(/D\d+/);
  });
});
