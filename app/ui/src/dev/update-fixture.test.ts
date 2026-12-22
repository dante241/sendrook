// Fixture screen `update` and its fidelity / responsive config.
// Out of scope here (capture + `fidelity` / `responsive` gate steps): the pixel / SSIM / src_hash
// scores of the update-light pair and the six REPORT.md rows. These tests assert the configuration only.
//
// | Covered | Test |
// | update-light fidelity pair | ac09_a_update_light_pair_matches_the_contract |
// | masks of update-light | ac09_b_mask_phases_are_native_or_m13, ac09_b_every_mask_has_a_reason,
// |         | ac09_b_exactly_two_m13_masks_recording_d7 |
// | fixture screen update | ac09_d_update_is_in_fixture_screens, ac09_d_update_screen_root_is_update_sheet,
// |         | ac09_d_update_is_ready_in_light (en + vi), ac09_d_update_shows_the_mockup_data;
// |         | TABLE row: src/dev/fixture.test.ts, SCREENS row: tests/acceptance/m4r/fixture.test.ts |
// Checked outside this file: which updater mask covers which region (fidelity heatmap) and the
// responsive gate's screen list (`responsive.js --check` report).

import { cleanup, waitFor } from '@testing-library/svelte';
import { afterAll, describe, expect, it } from 'vitest';
import { setLang } from '../lib/i18n';
import '../test/ipc-mock';

interface FixtureModule {
  FIXTURE_SCREENS: readonly string[] | Record<string, unknown>;
  installFixture(screen: string, theme: 'light' | 'dark'): Promise<void>;
}

// Loaded through a glob so an absent module fails each test on its contract, not the whole file.
const loaded = Object.values(import.meta.glob<FixtureModule>('./fixture.ts', { eager: true }))[0];
const MODULES = import.meta.glob<{ default: { root: string } }>('./screens/*.ts');

const node = (globalThis as unknown as { process: { getBuiltinModule(id: string): unknown; cwd(): string } }).process;
const fs = node.getBuiltinModule('node:fs') as { readFileSync(path: string, encoding: 'utf8'): string };
const repo = `${node.cwd().replace(/\/$/, '')}/../..`;

type Mask = { phase?: string; reason?: string } & Record<string, unknown>;
type Pair = { id: string; screen?: string; theme?: string; lang?: string; artboard?: string; masks?: Mask[] };
const pair = (): Pair | undefined =>
  (JSON.parse(fs.readFileSync(`${repo}/tools/fidelity/screens.json`, 'utf8')) as Pair[]).find((p) => p.id === 'update-light');
const masks = (): Mask[] => pair()?.masks ?? [];

const html = () => document.documentElement;
const sheet = () => document.querySelector<HTMLElement>('[data-testid="update-sheet"]');
const before = window.location.href;

function resetPage() {
  cleanup();
  for (const attr of [...html().getAttributeNames()]) {
    if (attr.startsWith('data-') || attr === 'lang' || attr === 'class' || attr === 'style') html().removeAttribute(attr);
  }
  document.body.innerHTML = '<div id="app"></div>';
}

/** Opens `/?fixture=update&theme=light&lang=…` and waits until `<html>` reports ready or an error. */
async function openUpdate(lang: 'en' | 'vi') {
  resetPage();
  expect(loaded?.installFixture, 'dev/fixture exports installFixture').toBeTypeOf('function');
  window.history.replaceState(null, '', `/?fixture=update&theme=light&lang=${lang}`);
  void loaded!.installFixture('update', 'light').catch(() => undefined);
  await waitFor(
    () => expect(html().hasAttribute('data-fixture-ready') || html().hasAttribute('data-fixture-error')).toBe(true),
    { timeout: 8000 },
  );
  expect(html().getAttribute('data-fixture-error'), lang).toBeNull();
  expect(html().hasAttribute('data-fixture-ready'), lang).toBe(true);
}

afterAll(() => {
  setLang('en');
  window.history.replaceState(null, '', before);
  resetPage();
});

describe('AC-09.d fixture screen update', () => {
  it('ac09_d_update_is_in_fixture_screens', () => {
    const ids = Array.isArray(loaded?.FIXTURE_SCREENS) ? loaded.FIXTURE_SCREENS : Object.keys(loaded?.FIXTURE_SCREENS ?? {});
    expect(ids).toContain('update');
  });

  it('ac09_d_update_screen_root_is_update_sheet', async () => {
    const mod = MODULES['./screens/update.ts'];
    expect(mod, 'src/dev/screens/update.ts').toBeDefined();
    expect((await mod!()).default.root).toBe('update-sheet');
  });

  it.for(['en', 'vi'] as const)('ac09_d_update_is_ready_in_light (%s)', { timeout: 30_000 }, async (lang) => {
    await openUpdate(lang);
    expect(sheet(), `[data-testid="update-sheet"] (${lang})`).not.toBeNull();
  });

  // Mockup data named by the task: version [NEW VERSION], current [VERSION], checkbox on.
  // The release-notes text ("notes như mockup") is not quoted by the spec; it is judged by the fidelity pair.
  it('ac09_d_update_shows_the_mockup_data', async () => {
    await openUpdate('en');
    const root = sheet();
    expect(root, 'update-sheet root').not.toBeNull();
    const shown = (root!.textContent ?? '').replace(/\s+/g, ' ');
    expect(shown).toContain('[NEW VERSION]');
    expect(shown).toContain('[VERSION]');
    const boxes = [...root!.querySelectorAll<HTMLInputElement>('input[type="checkbox"], [role="checkbox"]')];
    const on = boxes.filter((b) => b.checked || b.getAttribute('aria-checked') === 'true');
    expect(on.length, 'a checked checkbox').toBeGreaterThan(0);
  }, 30_000);
});

describe('AC-09.a fidelity pair update-light', () => {
  it('ac09_a_update_light_pair_matches_the_contract', () => {
    const p = pair();
    expect(p, 'update-light in screens.json').toBeDefined();
    expect({ screen: p!.screen, theme: p!.theme, lang: p!.lang, artboard: p!.artboard }).toEqual({
      screen: 'update',
      theme: 'light',
      lang: 'en',
      artboard: 'tools/fidelity/refs/UpdateAbout.png',
    });
    expect(Array.isArray(p!.masks), 'masks is an array').toBe(true);
  });
});

describe('AC-09.b masks of update-light', () => {
  it('ac09_b_mask_phases_are_native_or_m13', () => {
    expect(masks().length, 'update-light has masks').toBeGreaterThan(0);
    // `D61` is the app-logo mask every pair carries since the logo changed after the artboards.
    const allowed = new Set(['native', 'M13', 'D61']);
    expect(masks().filter((m) => !allowed.has(String(m.phase))), 'masks outside native / M13 / D61').toEqual([]);
  });

  it('ac09_b_every_mask_has_a_reason', () => {
    expect(masks().length, 'update-light has masks').toBeGreaterThan(0);
    expect(masks().filter((m) => typeof m.reason !== 'string' || !m.reason.trim()), 'masks without a reason').toEqual([]);
  });

  it('ac09_b_exactly_two_m13_masks_recording_d7', () => {
    const m13 = masks().filter((m) => m.phase === 'M13');
    expect(m13, 'M13 masks').toHaveLength(2);
    expect(m13.filter((m) => !String(m.reason ?? '').includes('D7')), 'M13 masks not recording D7').toEqual([]);
  });
});
