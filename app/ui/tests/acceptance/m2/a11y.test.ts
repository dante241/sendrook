// Automated accessibility (axe-core) over the mounted app and every new overlay,
// translated accessible names for new controls, and the colour tokens and style
// guard of the new surfaces.

import { fireEvent, waitFor } from '@testing-library/svelte';
import axe from 'axe-core';
import { describe, expect, it } from 'vitest';
import { executeCommand } from '../../../src/lib/commands';
import {
  ID,
  bootWorkspace,
  contextMenu,
  diffRow,
  localeSources,
  one,
  openRequest,
  responseView,
  reveal,
  row,
  showResponse,
  tabs,
  tabRequestId,
  typeInto,
} from '../harness';
import {
  Palette,
  declValue,
  formatViolation,
  parseCss,
  rulesFor,
  sourcesMatching,
  tokenRules,
  violations,
  type Ctx,
} from '../design-css';
import { find, hasKey, openPalette } from './helpers';

const AXE_OPTIONS: axe.RunOptions = {
  runOnly: { type: 'tag', values: ['wcag2a', 'wcag2aa', 'wcag21aa'] },
  rules: { 'color-contrast': { enabled: false } },
};

async function axeViolations(root: Element = document.body): Promise<string[]> {
  const result = await axe.run(root, AXE_OPTIONS);
  return result.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(' ')).join(', ')}`);
}

async function withResponse(previous: string | null = '01HXACCEPTS0000000000000S1') {
  await bootWorkspace({ diffRows: [diffRow('equal', 1, 1, 'a'), diffRow('insert', null, 2, 'b')] });
  await showResponse(ID.list, responseView({ snapshot_id: '01HXACCEPTS0000000000000S2', previous_snapshot_id: previous }));
}

/** Each new overlay: how to open it and the element holding it. */
const OVERLAYS: [string, () => Promise<HTMLElement>][] = [
  [
    'palette',
    async () => {
      await bootWorkspace();
      await openPalette();
      return one('palette')!;
    },
  ],
  [
    'shortcut editor',
    async () => {
      await bootWorkspace();
      await executeCommand('edit-shortcuts');
      return find('shortcut-editor');
    },
  ],
  [
    'settings',
    async () => {
      await bootWorkspace();
      await executeCommand('open-settings');
      return find('settings-screen');
    },
  ],
  [
    'console panel',
    async () => {
      await bootWorkspace();
      await fireEvent.click(await find('console-toggle'));
      return find('console-panel');
    },
  ],
  [
    'collection docs',
    async () => {
      await bootWorkspace();
      await contextMenu(await row(ID.users), 'ctx-collection-docs');
      return find('collection-docs');
    },
  ],
  [
    'example save dialog',
    async () => {
      await withResponse();
      await fireEvent.click(await find('resp-save-example'));
      return find('example-save-dialog');
    },
  ],
  [
    'filter and diff view',
    async () => {
      await withResponse();
      const input = await reveal('resp-filter-input');
      await typeInto(input, '$.id');
      await fireEvent.keyDown(input, { key: 'Enter' });
      await find('resp-filter-result');
      await fireEvent.change(await reveal('resp-compare'), { target: { value: 'previous' } });
      await find('diff-view');
      return one('response-viewer') ?? document.body;
    },
  ],
  [
    'split with two panes',
    async () => {
      await bootWorkspace();
      await openRequest(ID.login, true);
      await openRequest(ID.list, true);
      const tab = tabs().find((t) => tabRequestId(t) === ID.login)!;
      await contextMenu(tab, 'tab-open-beside');
      await waitFor(() => expect(document.querySelectorAll('[data-testid="request-pane"]')).toHaveLength(2));
      return one('app-chrome') ?? document.body;
    },
  ],
];

describe('axe-core', () => {
  it('disables exactly the colour-contrast rule, which jsdom cannot compute', () => {
    expect(AXE_OPTIONS.rules).toEqual({ 'color-contrast': { enabled: false } });
    expect(AXE_OPTIONS.runOnly).toEqual({ type: 'tag', values: ['wcag2a', 'wcag2aa', 'wcag21aa'] });
  });

  it('the mounted app with a request and its response has no violations', async () => {
    await withResponse();
    expect(await axeViolations()).toEqual([]);
  });

  it.each(OVERLAYS)('the %s has no violations', async (_name, open) => {
    await open();
    expect(await axeViolations()).toEqual([]);
  });
});

// ---------------------------------------------------------------- accessible names

/** Every English message as a matcher (placeables match anything), with whether `vi` has it too. */
function messageMatchers(): { key: string; re: RegExp; vi: boolean }[] {
  const out: { key: string; re: RegExp; vi: boolean }[] = [];
  for (const [path, text] of Object.entries(localeSources())) {
    if (!path.includes('/locales/en/')) continue;
    for (const line of text.split('\n')) {
      const m = line.match(/^([a-z][a-z0-9-]*)\s*=\s*(.+)$/);
      if (!m) continue;
      const pattern = m[2]
        .trim()
        .split(/\{[^}]*\}/)
        .map((part) => part.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'))
        .join('.*');
      out.push({ key: m[1], re: new RegExp(`^${pattern}$`), vi: hasKey('vi', m[1]) });
    }
  }
  return out;
}

function accessibleName(el: HTMLElement): string {
  const labelledby = el.getAttribute('aria-labelledby');
  if (labelledby) return labelledby.split(/\s+/).map((id) => document.getElementById(id)?.textContent ?? '').join(' ').trim();
  const aria = el.getAttribute('aria-label');
  if (aria) return aria.trim();
  if (el.id) {
    const label = document.querySelector(`label[for="${el.id}"]`);
    if (label) return (label.textContent ?? '').trim();
  }
  const wrapping = el.closest('label');
  if (wrapping) return (wrapping.textContent ?? '').trim();
  if (el.tagName === 'BUTTON') return (el.textContent ?? '').trim() || (el.getAttribute('title') ?? '').trim();
  return (el.getAttribute('title') ?? el.getAttribute('placeholder') ?? '').trim();
}

const NEW_SURFACES = ['palette', 'shortcut-editor', 'console-panel', 'collection-docs', 'example-save-dialog', 'resp-filter', 'diff-view', 'example-list', 'desc-editor'];

describe('accessible names', () => {
  it.each(OVERLAYS)('every new control in the %s is named by a message present in en and vi', async (_name, open) => {
    await open();
    const matchers = messageMatchers();
    const controls = NEW_SURFACES.flatMap((id) => Array.from(document.querySelectorAll<HTMLElement>(`[data-testid="${id}"]`))).flatMap((root) =>
      Array.from(root.querySelectorAll<HTMLElement>('button, input, select, textarea')),
    );
    const problems: string[] = [];
    for (const el of controls) {
      const name = accessibleName(el);
      const testid = el.dataset.testid ?? el.tagName.toLowerCase();
      if (!name) {
        problems.push(`${testid}: no accessible name`);
        continue;
      }
      if (!matchers.some((m) => m.vi && m.re.test(name))) problems.push(`${testid}: "${name}" is not a translated message`);
    }
    expect(problems).toEqual([]);
  });
});

// ---------------------------------------------------------------- tokens and style guard

const NEW_TOKENS = ['diff-insert-bg', 'diff-delete-bg', 'palette-selected', 'console-error', 'console-warn', 'text-disabled'];

function lowContrast(palette: Palette, pairs: [string, string][], min: number): string[] {
  return pairs
    .map(([fg, bg]) => [fg, bg, palette.ratio(`--color-${fg}`, `--color-${bg}`)] as const)
    .filter(([, , r]) => r < min)
    .map(([fg, bg, r]) => `${fg}/${bg} ${r.toFixed(2)} < ${min}`);
}

const TEXT_PAIRS: [string, string][] = [
  ['text', 'diff-insert-bg'],
  ['text', 'diff-delete-bg'],
  ['text', 'palette-selected'],
  ['console-error', 'surface'],
  ['console-warn', 'surface'],
  ['text-disabled', 'surface'],
];

const CONTROL_PAIRS: [string, string][] = [
  ['focus-ring', 'surface'],
  ['focus-ring', 'palette-selected'],
  ['border-strong', 'surface'],
  ['border-strong', 'palette-selected'],
];

describe('colour tokens of the new surfaces', () => {
  it('every new token is an oklch colour in both the light and dark root', () => {
    const rules = tokenRules();
    for (const theme of ['light', 'dark'] as const) {
      const p = new Palette(rules, { theme });
      for (const t of NEW_TOKENS) {
        // The dark root block is `:root[data-theme='dark']` since M1B T1 (tokens.css); AC-24.a names that block.
        const own = declValue(rulesFor(rules, theme === 'light' ? ':root' : ':root[data-theme=dark]'), `--color-${t}`);
        expect(own, `${theme} --color-${t}`).toMatch(/^oklch\(/);
        expect(p.value(`--color-${t}`)).toMatch(/^oklch\(/);
      }
    }
  });

  for (const ctx of [{ theme: 'light' }, { theme: 'dark' }, { theme: 'light', contrastMore: true }, { theme: 'dark', contrastMore: true }] as Ctx[]) {
    const label = `${ctx.theme}${ctx.contrastMore ? ' with more contrast' : ''}`;
    it(`new text pairs reach 4.5:1 in ${label}`, () => {
      expect(lowContrast(new Palette(tokenRules(), ctx), TEXT_PAIRS, 4.5)).toEqual([]);
    });
  }

  for (const theme of ['light', 'dark'] as const) {
    it(`focus ring and control borders reach 3:1 on palette and console backgrounds in ${theme}`, () => {
      expect(lowContrast(new Palette(tokenRules(), { theme }), CONTROL_PAIRS, 3)).toEqual([]);
    });
  }

  it('the contrast check reports a deliberately poor pair', () => {
    const rules = parseCss(':root { --color-fg: oklch(0.6 0 0); --color-bg: oklch(0.65 0 0); }');
    expect(lowContrast(new Palette(rules, { theme: 'light' }), [['fg', 'bg']], 4.5)).toEqual([expect.stringMatching(/^fg\/bg \d+\.\d+ < 4\.5$/)]);
  });
});

describe('style guard over component folders', () => {
  it('covers every component folder, including the new ones, and they hold no literal styles', () => {
    const svelte = sourcesMatching(/^lib\/components\/[^/]+\/.*\.svelte$/);
    const folders = new Set(svelte.map(([p]) => p.split('/')[2]));
    for (const f of ['palette', 'console', 'docs', 'examples']) expect(folders.has(f), f).toBe(true);
    const found = svelte.flatMap(([file, text]) => violations(file, text)).map(formatViolation);
    expect(found).toEqual([]);
  });

  it('a new file with a literal colour fails with its file and line', () => {
    const file = 'lib/components/console/Injected.svelte';
    const src = '<div class="x"></div>\n<style>\n  .x {\n    color: #ff0000;\n  }\n</style>\n';
    const found = violations(file, src).map(formatViolation);
    expect(found).toHaveLength(1);
    expect(found[0]).toMatch(/^lib\/components\/console\/Injected\.svelte:4 /);
  });
});
