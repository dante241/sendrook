// The entry picked in the History view belongs to the open workspace and to the stored history: it is
// let go when the window opens another workspace and when the history it came from is cleared, so the
// view never shows (nor opens) an entry of another workspace or one that no longer exists.

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { get } from 'svelte/store';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import SettingsWindow from '../../SettingsWindow.svelte';
import { userSettings } from '../../test/app-backend';
import { calls, emitEvent, mockCommands, setWindowLabel } from '../../test/ipc-mock';
import type { HistorySummary_Serialize } from '../bindings';
import { historyEntries } from './history';
import { historySelected } from './history-view';
import { tabs } from './tabs';
import { workspace } from './workspace';

type Json = any;

const WS = '01HXHSELW00000000000000W01';
const REQ = '01HXHSELR00000000000000R01';

function summary(n: number): HistorySummary_Serialize {
  return {
    id: `01HXHSELH0000000000000H${String(n).padStart(3, '0')}`,
    workspace_id: WS,
    request_id: REQ,
    request_name: `Request ${n}`,
    environment_id: null,
    environment_name: null,
    started_unix_ms: 1_800_000_000_000 - n * 60_000,
    elapsed_us: 1_000,
    method: 'GET',
    url: `https://api.x/r/${n}`,
    outcome: 'completed',
    status: 200,
    reason: 'OK',
    error_code: null,
    body_len: 10,
    truncated: false,
    redacted: false,
    preview: `/r/${n}`,
  };
}

const tree = (root: string): Json => ({ root, name: root, read_only: false, nodes: [] });
const NOT_FOUND = (id: string) => ({ code: 'history.not_found', message: 'gone', detail: { id } });

/** The stored history the engine answers from. */
let stored: HistorySummary_Serialize[] = [];
let stops: (() => void)[] = [];
const settle = (ms = 30) => new Promise((r) => setTimeout(r, ms));

function engine(extra: Record<string, (a: Json) => unknown> = {}) {
  mockCommands({
    history_list: () => ({ entries: stored, next: null, revision: 1 }),
    history_get: ({ id }: Json) => {
      const hit = stored.find((e) => e.id === id);
      if (!hit) throw NOT_FOUND(id);
      return hit;
    },
    workspace_open: ({ path }: Json) => ({ tree: tree(path), warnings: [] }),
    workspace_local_get: () => ({ tabs: [], focused_pane: 'primary' }),
    workspace_local_set: () => null,
    workspace_dirty: () => [],
    ...extra,
  } as never);
  setWindowLabel('main');
}

/** The History list is on show (its entries subscribed). */
async function showList() {
  stops.push(historyEntries.subscribe(() => {}));
  await settle();
}

function hideList() {
  for (const stop of stops.splice(0)) stop();
}

beforeEach(() => {
  stored = [summary(1), summary(2), summary(3)];
  engine();
  tabs.restore([], null);
  historySelected.set(null);
});

afterEach(() => {
  hideList();
  historySelected.set(null);
  tabs.restore([], null);
});

describe('picked history entry', () => {
  it('is let go when the window opens another workspace', async () => {
    await workspace.open('/shop');
    historySelected.set(stored[1]!);
    expect(await workspace.open('/bank')).toBe(true);
    expect(get(historySelected)).toBeNull();
  });

  it('stays when opening another workspace fails and the current one stays open', async () => {
    await workspace.open('/shop');
    historySelected.set(stored[1]!);
    engine({
      workspace_open: () => {
        throw { code: 'workspace.not_found', message: 'gone', detail: {} };
      },
    });
    expect(await workspace.open('/gone')).toBe(false);
    expect(get(historySelected)?.id).toBe(stored[1]!.id);
  });

  it('is let go when the history is cleared while the list is shown', async () => {
    await showList();
    historySelected.set(stored[0]!);
    stored = [];
    await emitEvent('history://changed', { workspace_id: null, revision: 2 });
    await settle();
    expect(get(historySelected)).toBeNull();
  });

  it('is let go when the history was cleared while the list was hidden, once it shows again', async () => {
    await showList();
    historySelected.set(stored[0]!);
    hideList();
    stored = [];
    await showList();
    expect(get(historySelected)).toBeNull();
  });

  it('stays when the history changes but still holds it (a new send)', async () => {
    await showList();
    const picked = stored[1]!;
    historySelected.set(picked);
    stored = [summary(0), ...stored];
    await emitEvent('history://changed', { workspace_id: WS, revision: 2 });
    await settle();
    expect(calls('history_list').length).toBeGreaterThan(1);
    expect(get(historySelected)?.id).toBe(picked.id);
  });

  it('is let go after Clear history in Settings, once the engine reports the change', async () => {
    engine({
      app_info: () => ({
        version: '0.1.0',
        system_locale: null,
        settings_path: '/data/settings.json',
        data_dir: '/data',
        startup_ms: 1,
        settings_error: null,
        data_dir_warnings: [],
        history_error: null,
        platform: 'macos',
        appearance: null,
      }),
      settings_get: () => ({ settings: userSettings(), revision: 1 }),
      window_has_main: () => true,
      // The engine empties the store and tells every window, as `history_clear` does.
      history_clear: () => {
        const count = stored.length;
        stored = [];
        void emitEvent('history://changed', { workspace_id: null, revision: 2 });
        return count;
      },
    });
    await showList();
    historySelected.set(stored[0]!);

    window.history.replaceState(null, '', '/?view=settings&section=data');
    render(SettingsWindow);
    window.history.replaceState(null, '', '/');
    const button = (id: string) =>
      waitFor(() => {
        const el = document.querySelector<HTMLElement>(`[data-testid="${id}"]`);
        if (!el) throw new Error(`no ${id}`);
        return el instanceof HTMLButtonElement ? el : el.querySelector('button')!;
      });
    await fireEvent.click(await button('settings-history-clear'));
    await fireEvent.click(await button('history-clear-confirm'));
    await waitFor(() => expect(calls('history_clear')).toEqual([{ scope: { scope: 'all' } }]));
    await waitFor(() => expect(get(historySelected)).toBeNull());
    cleanup();
  });
});
