// The Mock traffic panel (AC-30): a `Mock traffic` bar with `last 5`; the running mock's last calls
// as rows without a header, oldest first: method badge, path and status in mono, the status coloured
// as an error only from 400, and the source of the reply for each of the 8 kinds; no calls yet.

import { cleanup, render } from '@testing-library/svelte';
import { compile } from 'svelte/compiler';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { mockCommands } from '../../../test/ipc-mock';
import type { MockHit, MockHitSource, MockInfo, SavedMock } from '../../bindings';
import { setLang, t } from '../../i18n';
import { loadMocks, resetMocks } from '../../stores/mock';
import MockTraffic from './MockTraffic.svelte';

const knobs = { latency_ms: 0, error_rate: null };
const USERS: SavedMock = {
  id: 'm-users',
  workspace_id: 'ws',
  root: '/w',
  name: 'Users mock',
  source: { type: 'spec', path: 'specs/users.yaml' },
  port: 4010,
  knobs,
  seed: null,
};
const RUNNING = {
  id: 'm-users',
  name: 'Users mock',
  source: USERS.source,
  port: 4010,
  url: 'http://127.0.0.1:4010',
  running: true,
  knobs,
  operations: 5,
  examples: 2,
  error: null,
  warnings: [],
} as MockInfo;

function hit(seq: number, method: string, path: string, status: number, source: MockHitSource, ms: number): MockHit {
  return { mock: 'm-users', seq, at_ms: 1_700_000_000_000 + seq, method, path, status, ms, source, operation: null };
}

// The GUI fixture's traffic, oldest first.
const FIXTURE: MockHit[] = [
  hit(1, 'GET', '/users?page=1', 200, { kind: 'example', name: 'page 1' }, 124),
  hit(2, 'POST', '/users', 201, { kind: 'example', name: '201 Created' }, 131),
  hit(3, 'POST', '/users', 500, { kind: 'injected' }, 120),
  hit(4, 'GET', '/users/43', 200, { kind: 'generated' }, 122),
];

async function mount(traffic: MockHit[] = FIXTURE) {
  mockCommands({
    mock_server_list: () => [USERS],
    mock_list: () => [RUNNING],
    mock_traffic: () => traffic,
  });
  await loadMocks();
  return render(MockTraffic, { id: 'm-users' });
}

const byTestId = (id: string, root: ParentNode = document) => root.querySelector<HTMLElement>(`[data-testid="${id}"]`);
const rows = () => Array.from(document.querySelectorAll<HTMLElement>('[data-testid="mock-hit"]'));
const textOf = (el: Element | null | undefined) => (el?.textContent ?? '').replace(/\s+/g, ' ').trim();
const cell = (row: HTMLElement, id: string) => byTestId(id, row);

const source = Object.values(
  import.meta.glob('./MockTraffic.svelte', { query: '?raw', import: 'default', eager: true }) as Record<string, string>,
)[0];

// Stand-ins for the two tokens, told apart after jsdom resolves `var()`.
const ERR = 'rgb(255, 59, 48)';
const FG = 'rgb(29, 29, 31)';

/**
 * The panel's own stylesheet with the mounted scope class, so jsdom applies it (Vitest drops component
 * CSS), plus `--err` / `--fg` on the root.
 */
function injectCss(scope: string): HTMLStyleElement {
  const { css } = compile(source, { filename: 'MockTraffic.svelte', css: 'external', cssHash: () => scope });
  const style = document.createElement('style');
  style.textContent = `:root { --err: ${ERR}; --fg: ${FG}; }\n${css?.code ?? ''}`;
  document.head.append(style);
  return style;
}

beforeEach(() => {
  setLang('en');
  resetMocks();
});

afterEach(() => {
  cleanup();
  resetMocks();
  setLang('en');
});

describe('mock traffic', () => {
  it('ac30_a the bar reads Mock traffic and last 5', async () => {
    await mount();
    const panel = byTestId('mock-traffic');
    expect(panel).not.toBeNull();
    expect(textOf(panel!.querySelector('.bar b'))).toBe('Mock traffic');
    expect(textOf(byTestId('mock-traffic-last'))).toBe('last 5');
  });

  it('ac30_b four hits by seq, oldest first, in a headerless data table', async () => {
    await mount();
    expect(rows().map((r) => r.dataset.seq)).toEqual(['1', '2', '3', '4']);
    const table = byTestId('mock-traffic')!.querySelector('table');
    expect(table?.hasAttribute('data-table')).toBe(true);
    expect(table?.querySelector('thead, th')).toBeNull();

    const [first, , , last] = rows();
    const method = cell(first, 'mock-hit-method');
    expect(method?.classList.contains('meth')).toBe(true);
    expect(method?.classList.contains('m-get')).toBe(true);
    expect(textOf(method)).toBe('GET');
    expect(cell(rows()[1], 'mock-hit-method')?.classList.contains('m-post')).toBe(true);
    // Path and query as received, not translated or cut.
    expect(textOf(cell(first, 'mock-hit-path'))).toBe('/users?page=1');
    expect(textOf(cell(last, 'mock-hit-path'))).toBe('/users/43');
    expect(cell(first, 'mock-hit-path')?.classList.contains('mono')).toBe(true);
    expect(textOf(cell(first, 'mock-hit-status'))).toBe('200');
    expect(cell(first, 'mock-hit-status')?.classList.contains('mono')).toBe(true);
  });

  it('ac30_c only a status from 400 carries data-error and --err; 2xx stays --fg', async () => {
    await mount([...FIXTURE, hit(5, 'GET', '/nope', 404, { kind: 'no_route' }, 1)]);
    const status = rows().map((r) => cell(r, 'mock-hit-status')!);
    expect(status.map((s) => textOf(s))).toEqual(['200', '201', '500', '200', '404']);
    expect(status.map((s) => s.hasAttribute('data-error'))).toEqual([false, false, true, false, true]);

    const scope = [...status[0].classList].find((c) => c.startsWith('svelte-'));
    expect(scope).toBeDefined();
    const style = injectCss(scope!);
    try {
      expect(getComputedStyle(status[2]).color).toBe(ERR);
      expect(getComputedStyle(status[4]).color).toBe(ERR);
      expect(getComputedStyle(status[0]).color).toBe(FG);
      expect(getComputedStyle(status[1]).color).toBe(FG);
      expect(getComputedStyle(status[3]).color).toBe(FG);
    } finally {
      style.remove();
    }
  });

  it('ac30_d the source of each of the 8 kinds reads its sentence, an example its name in quotes', async () => {
    const kinds: [MockHitSource, string][] = [
      [{ kind: 'example', name: 'page 1' }, 'example “page 1”'],
      [{ kind: 'spec_example' }, 'spec example'],
      [{ kind: 'generated' }, 'generated from schema'],
      [{ kind: 'injected' }, 'injected error'],
      [{ kind: 'no_route' }, 'no matching route'],
      [{ kind: 'method_not_allowed' }, 'method not allowed'],
      [{ kind: 'no_response' }, 'no response'],
      [{ kind: 'preflight' }, 'preflight'],
    ];
    // Four rows at a time: the panel shows only the last five calls.
    for (const batch of [kinds.slice(0, 4), kinds.slice(4)]) {
      cleanup();
      resetMocks();
      await mount(batch.map(([s], i) => hit(i + 1, 'GET', '/users', 200, s, 1)));
      const labels = rows().map((r) => cell(r, 'mock-hit-source')!);
      expect(labels.map((l) => textOf(l))).toEqual(batch.map(([, text]) => text));
      // The whole sentence in the tooltip, for a cut one.
      expect(labels.map((l) => l.title)).toEqual(batch.map(([, text]) => text));
    }
  });

  it('ac30_d the sources follow the language', async () => {
    setLang('vi');
    await mount();
    const labels = rows().map((r) => textOf(cell(r, 'mock-hit-source')));
    expect(labels).toEqual([
      t('apidesign-mock-hit-example', { name: 'page 1' }),
      t('apidesign-mock-hit-example', { name: '201 Created' }),
      t('apidesign-mock-hit-injected'),
      t('apidesign-mock-hit-generated'),
    ]);
    expect(labels[0]).toBe('ví dụ “page 1”');
    expect(textOf(byTestId('mock-traffic-last'))).toBe('5 gần nhất');
    // User data stays as received.
    expect(textOf(cell(rows()[0], 'mock-hit-path'))).toBe('/users?page=1');
  });

  it('ac30_e a mock without calls shows No calls yet.', async () => {
    await mount([]);
    expect(byTestId('mock-traffic')).not.toBeNull();
    expect(rows()).toHaveLength(0);
    expect(byTestId('mock-traffic')!.querySelector('table')).toBeNull();
    const empty = byTestId('mock-traffic-empty');
    expect(empty?.classList.contains('empty')).toBe(true);
    expect(textOf(empty)).toBe('No calls yet.');
  });
});
