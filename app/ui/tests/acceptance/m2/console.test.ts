// The console panel: opening, rows and details, filters, clear and copy,
// keyboard use, revision-coalesced refresh and polite announcements.

import { fireEvent, waitFor } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import { executeCommand } from '../../../src/lib/commands';
import {
  boot,
  bootWorkspace,
  byTestId,
  callCount,
  clipboard,
  consoleEntry,
  emitEvent,
  errorInfo,
  lastCall,
  one,
  tabIds,
  toast,
  typeInto,
  userSettings,
  type Json,
  type World,
} from '../harness';
import { find, gone, settle, trCode, ulid } from './helpers';

const OK = ulid('X', 1);
const FAILED = ulid('X', 2);
const WARNED = ulid('X', 3);

function entries(): Json[] {
  return [
    consoleEntry(WARNED, {
      request_name: 'Stats',
      method: 'GET',
      url: 'https://api.x/stats',
      warnings: [{ code: 'request.path_param_empty', args: { name: 'id' }, message: 'empty' }],
      truncated: true,
    }),
    consoleEntry(FAILED, {
      request_name: 'Đăng nhập',
      method: 'POST',
      url: 'https://api.x/login',
      outcome: 'failed',
      sent: null,
      response: null,
      error: errorInfo('http.connect'),
    }),
    consoleEntry(OK),
  ];
}

async function openConsole(patch: Partial<World> = {}) {
  const booted = await bootWorkspace({ consoleEntries: entries(), consoleRevision: 3, ...patch });
  await fireEvent.click(await find('console-toggle'));
  const panel = await find('console-panel');
  return { ...booted, panel };
}

function consoleRows(): HTMLElement[] {
  return byTestId('console-row');
}

function rowOf(id: string): HTMLElement {
  const r = consoleRows().find((el) => el.dataset.executionId === id);
  if (!r) throw new Error(`no console row ${id}`);
  return r;
}

describe('opening the console', () => {
  it('the toggle and the command open a labelled region even without tabs', async () => {
    await boot();
    expect(tabIds()).toEqual([]);
    await fireEvent.click(await find('console-toggle'));
    const panel = await find('console-panel');
    expect(panel.getAttribute('role')).toBe('region');
    expect((panel.getAttribute('aria-label') ?? '').trim()).not.toBe('');
    await executeCommand('toggle-console');
    await gone('console-panel');
    await executeCommand('toggle-console');
    await find('console-panel');
  });
});

describe('console rows and details', () => {
  it('one row per entry with method, URL, a textual outcome and a localised duration', async () => {
    await openConsole();
    await waitFor(() => expect(consoleRows()).toHaveLength(3));
    const ok = rowOf(OK);
    expect(ok.textContent).toContain('GET');
    expect(ok.textContent).toContain('https://api.x/users');
    expect(ok.textContent).toMatch(/1[.,\s]?2/);
    const failed = rowOf(FAILED);
    expect(failed.textContent).toContain('POST');
    expect((failed.textContent ?? '').replace(/POST|https:\/\/api\.x\/login|Đăng nhập|[\d\s.,:]/g, '').length).toBeGreaterThan(0);
    expect(failed.textContent).not.toBe(ok.textContent);
  });

  it('query, outcome and level filters are passed to the console and the count shows filtered of total', async () => {
    await openConsole();
    await waitFor(() => expect(consoleRows()).toHaveLength(3));
    await typeInto(one('console-filter')!, 'HTTP.CONNECT');
    await waitFor(() => expect(lastCall('console_list').filter.query).toBe('HTTP.CONNECT'));
    await waitFor(() => expect(consoleRows().map((r) => r.dataset.executionId)).toEqual([FAILED]));
    const count = one('console-count')!.textContent ?? '';
    expect(count).toContain('1');
    expect(count).toContain('3');

    await typeInto(one('console-filter')!, '');
    await fireEvent.change(one('console-outcome')!, { target: { value: 'failed' } });
    await waitFor(() => expect(lastCall('console_list').filter.outcome).toBe('failed'));
    await fireEvent.change(one('console-outcome')!, { target: { value: '' } });
    await fireEvent.change(one('console-level')!, { target: { value: 'warn' } });
    await waitFor(() => expect(lastCall('console_list').filter.level).toBe('warn'));
    await waitFor(() => expect(consoleRows().map((r) => r.dataset.executionId)).toEqual([WARNED]));
    const outcomes = Array.from((one('console-outcome') as HTMLSelectElement).options).map((o) => o.value);
    expect(outcomes).toEqual(expect.arrayContaining(['completed', 'failed', 'cancelled', 'running']));
    const levels = Array.from((one('console-level') as HTMLSelectElement).options).map((o) => o.value);
    expect(levels).toEqual(expect.arrayContaining(['error', 'warn', 'info']));
  });

  it('selecting a row loads the redacted detail with headers, preview, translated warnings and truncation', async () => {
    await openConsole();
    await waitFor(() => expect(consoleRows()).toHaveLength(3));
    await fireEvent.click(rowOf(WARNED));
    await waitFor(() => expect(lastCall('console_get')).toEqual({ id: WARNED }));
    const detail = await find('console-detail');
    expect(detail.textContent).toContain('***');
    expect(detail.textContent).toContain('Content-Type');
    expect(one('console-response-preview', detail)?.textContent).toContain('"name": "a"');
    expect(one('console-warning', detail)?.textContent).toContain(trCode('en', 'request.path_param_empty', { name: 'id' }));
    expect(one('console-truncated', detail)).not.toBeNull();

    rowOf(OK).focus();
    await fireEvent.keyDown(rowOf(OK), { key: 'Enter' });
    await waitFor(() => expect(lastCall('console_get')).toEqual({ id: OK }));
  });

  it('clear empties the console; copy writes the selected or filtered entries to the clipboard', async () => {
    await openConsole();
    await waitFor(() => expect(consoleRows()).toHaveLength(3));
    await fireEvent.click(rowOf(FAILED));
    await fireEvent.click(one('console-copy')!);
    await waitFor(() => expect(lastCall('console_copy')).toEqual({ ids: [FAILED] }));
    await waitFor(() => expect(clipboard.writeText).toHaveBeenLastCalledWith(JSON.stringify([entries()[1]])));

    const shown = consoleRows().map((r) => r.dataset.executionId);
    await fireEvent.click(one('console-copy-filtered')!);
    await waitFor(() => expect(lastCall('console_copy')).toEqual({ ids: shown }));
    await waitFor(() => expect(clipboard.writeText).toHaveBeenCalledTimes(2));

    await fireEvent.click(one('console-clear')!);
    await waitFor(() => expect(callCount('console_clear')).toBe(1));
    await waitFor(() => expect(consoleRows()).toHaveLength(0));
  });

  it('arrow keys move the selection and Escape closes back to the toggle', async () => {
    await openConsole();
    await waitFor(() => expect(consoleRows()).toHaveLength(3));
    const selected = () => consoleRows().findIndex((r) => r.getAttribute('aria-selected') === 'true');
    await fireEvent.click(consoleRows()[0]);
    await waitFor(() => expect(selected()).toBe(0));
    await fireEvent.keyDown(consoleRows()[0], { key: 'ArrowDown' });
    await waitFor(() => expect(selected()).toBe(1));
    await fireEvent.keyDown(consoleRows()[1], { key: 'ArrowUp' });
    await waitFor(() => expect(selected()).toBe(0));
    await fireEvent.keyDown(consoleRows()[0], { key: 'Escape' });
    await gone('console-panel');
    expect(document.activeElement).toBe(one('console-toggle'));
  });

  it('shows how many entries were evicted, or the empty state', async () => {
    await openConsole({ evicted: 44 });
    expect((await find('console-evicted')).textContent).toContain('44');
    await openConsole({ consoleEntries: [] });
    await find('console-empty');
  });
});

describe('console refresh and announcements', () => {
  it('a burst of change events while open reloads once; while closed not at all', async () => {
    const { world } = await openConsole();
    await waitFor(() => expect(consoleRows()).toHaveLength(3));
    await settle(50);
    const before = callCount('console_list');
    for (let r = 4; r <= 8; r++) {
      world.consoleRevision = r;
      void emitEvent('console://changed', { revision: r });
    }
    await settle(100);
    expect(callCount('console_list')).toBe(before + 1);

    await fireEvent.click(one('console-toggle')!);
    await gone('console-panel');
    const closed = callCount('console_list');
    for (let r = 9; r <= 13; r++) void emitEvent('console://changed', { revision: r });
    await settle(100);
    expect(callCount('console_list')).toBe(closed);
  });

  it('a new entry is announced politely once and nothing is assertive', async () => {
    const { world } = await openConsole();
    await waitFor(() => expect(consoleRows()).toHaveLength(3));
    const live = await find('console-live');
    expect(live.getAttribute('aria-live')).toBe('polite');
    const before = live.textContent;
    world.consoleEntries = [consoleEntry(ulid('X', 9)), ...world.consoleEntries];
    world.consoleRevision += 1;
    await emitEvent('console://changed', { revision: world.consoleRevision });
    await waitFor(() => expect(consoleRows()).toHaveLength(4));
    await waitFor(() => expect(live.textContent).not.toBe(before));
    expect(live.textContent).toMatch(/4/);
    expect(document.querySelector('[aria-live="assertive"]')).toBeNull();
  });

  it('a copy over the limit shows a translated toast; switching to Vietnamese relabels but keeps names and URLs', async () => {
    await openConsole({
      handlers: {
        console_copy: () => {
          throw errorInfo('engine.console_limit', { limit: '1048576' });
        },
      },
    });
    await waitFor(() => expect(consoleRows()).toHaveLength(3));
    await fireEvent.click(one('console-copy-filtered')!);
    await toast('engine.console_limit');

    const label = one('console-panel')!.getAttribute('aria-label');
    await emitEvent('settings://changed', { settings: userSettings({ language: 'vi' }), revision: 99 });
    await waitFor(() => expect(one('console-panel')!.getAttribute('aria-label')).not.toBe(label));
    expect(rowOf(FAILED).textContent).toContain('Đăng nhập');
    expect(rowOf(FAILED).textContent).toContain('https://api.x/login');
  });
});
