// The load test window from the sidebar context menu, through the whole app.
// Clauses: AC-08.d (request, folder and collection rows have `ctx-load-test` "Load Test…", which calls
// `window_open_load_test({open: {target: {kind: "item", id: <row>}, section: "load", monitor_id: null,
// run_id: null}})`), AC-20.b (the item has its own vi text, without `—`).
import { waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { ID, bootWorkspace, callCount, lastCall, menuItem, openMenu, row } from '../../../../tests/acceptance/harness';
import { executeCommand } from '../../commands';
import { setLang } from '../../i18n';

const LOADTEST_LABEL = 'loadtest-01HXLOADCTX00000000000000W1';

async function boot() {
  await bootWorkspace({ handlers: { window_open_load_test: () => LOADTEST_LABEL } });
  await executeCommand('expand-all');
}

async function loadTestEntry(rowId: string) {
  return menuItem((await openMenu(await row(rowId))).menu, 'ctx-load-test');
}

/** Runs `ctx-load-test` on `rowId` and returns the `window_open_load_test` args. */
async function openFromRow(rowId: string) {
  const entry = await loadTestEntry(rowId);
  expect(entry.label).toBe('Load Test…');
  expect(entry.enabled).not.toBe(false);
  await entry.action();
  await waitFor(() => expect(callCount('window_open_load_test')).toBe(1));
  return lastCall('window_open_load_test');
}

const opened = (id: string) => ({
  open: { target: { kind: 'item', id }, section: 'load', monitor_id: null, run_id: null },
});

beforeEach(() => setLang('en'));
afterEach(() => setLang('en'));

describe('ac08_d ctx-load-test opens the load test window on the row', () => {
  it('ac08_d_request_row_targets_the_request', async () => {
    await boot();
    expect(await openFromRow(ID.list)).toEqual(opened(ID.list));
  });

  it('ac08_d_folder_row_targets_the_folder', async () => {
    await boot();
    expect(await openFromRow(ID.auth)).toEqual(opened(ID.auth));
  });

  it('ac08_d_collection_row_targets_the_collection', async () => {
    await boot();
    expect(await openFromRow(ID.admin)).toEqual(opened(ID.admin));
  });
});

describe('ac20_b vi text', () => {
  it('ac20_b_ctx_load_test_has_its_own_vi_text', async () => {
    await boot();
    setLang('vi');
    const label = (await loadTestEntry(ID.list)).label;
    expect(label.trim()).not.toBe('');
    expect(label).not.toContain('—');
  });
});
