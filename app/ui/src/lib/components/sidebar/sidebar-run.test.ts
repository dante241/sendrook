// The Runner from the sidebar context menu, through the whole app.
// Clauses: AC-17.b (`ctx-run` on collection rows "Run Collection…" and folder rows "Run Folder…" opens
// the Runner on that row: `window_open_runner({kind: "item", id})`), AC-17.c (a collection or folder
// whose subtree holds no request shows the item disabled with "(no requests)" and calls nothing),
// AC-28.b (the item has its own vi text, without `—`).
import { waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import {
  ID,
  bootWorkspace,
  callCount,
  defaultRequests,
  lastCall,
  menuIds,
  menuItem,
  openMenu,
  row,
  type Json,
} from '../../../../tests/acceptance/harness';
import { executeCommand } from '../../commands';
import { setLang } from '../../i18n';

const RUNNER_LABEL = 'runner-01HXRUNCTX00000000000000W1';

/** Boots the default workspace with only `keep` of its requests (all when omitted), every row expanded. */
async function boot(keep?: string[]) {
  const all = defaultRequests();
  const requests = keep ? Object.fromEntries(keep.map((id) => [id, all[id]])) : all;
  await bootWorkspace({
    requests,
    handlers: { window_open_runner: () => RUNNER_LABEL },
  });
  await executeCommand('expand-all');
}

async function runEntry(rowId: string) {
  return menuItem((await openMenu(await row(rowId))).menu, 'ctx-run');
}

beforeEach(() => setLang('en'));
afterEach(() => setLang('en'));

describe('ac17_b ctx-run opens the Runner on the row', () => {
  it('ac17_b_collection_row_runs_the_collection', async () => {
    await boot();
    const entry = await runEntry(ID.users);
    expect(entry.label).toBe('Run Collection…');
    expect(entry.enabled).not.toBe(false);
    await entry.action();
    await waitFor(() => expect(callCount('window_open_runner')).toBe(1));
    expect(lastCall('window_open_runner')).toEqual({
      target: { kind: 'item', id: ID.users },
    });
  });

  it('ac17_b_folder_row_runs_the_folder', async () => {
    await boot();
    const entry = await runEntry(ID.auth);
    expect(entry.label).toBe('Run Folder…');
    expect(entry.enabled).not.toBe(false);
    await entry.action();
    await waitFor(() => expect(callCount('window_open_runner')).toBe(1));
    expect(lastCall('window_open_runner')).toEqual({
      target: { kind: 'item', id: ID.auth },
    });
  });

  it('ac17_b_requests_only_inside_a_subfolder_still_count', async () => {
    await boot([ID.login]);
    const entry = await runEntry(ID.users);
    expect(entry.enabled).not.toBe(false);
    await entry.action();
    await waitFor(() =>
      expect(lastCall('window_open_runner')).toEqual({
        target: { kind: 'item', id: ID.users },
      }),
    );
  });

  it('ac17_b_request_rows_have_no_run_item', async () => {
    await boot();
    const { menu } = await openMenu(await row(ID.list));
    expect(menuIds(menu)).not.toContain('ctx-run');
  });
});

describe('ac17_c empty subtree', () => {
  it('ac17_c_empty_folder_is_disabled_with_no_requests', async () => {
    // Auth keeps no request; Users still has List users.
    await boot([ID.list, ID.stats]);
    const entry = await runEntry(ID.auth);
    expect(entry.enabled).toBe(false);
    expect(entry.label).toContain('Run Folder…');
    expect(entry.label).toContain('(no requests)');
    await new Promise((r) => setTimeout(r, 50));
    expect(callCount('window_open_runner')).toBe(0);
  });

  it('ac17_c_empty_collection_is_disabled_with_no_requests', async () => {
    // Admin keeps no request.
    await boot([ID.list]);
    const entry = await runEntry(ID.admin);
    expect(entry.enabled).toBe(false);
    expect(entry.label).toContain('Run Collection…');
    expect(entry.label).toContain('(no requests)');
    expect(callCount('window_open_runner')).toBe(0);
  });
});

describe('ac28_b vi text', () => {
  it('ac28_b_ctx_run_labels_have_their_own_vi_text', async () => {
    await boot([ID.list]);
    setLang('vi');
    const labels: Json[] = [
      (await runEntry(ID.users)).label,
      (await runEntry(ID.auth)).label,
      (await runEntry(ID.admin)).label,
    ];
    for (const label of labels) {
      expect(label).toBeTruthy();
      expect(label).not.toContain('—');
    }
    expect(labels[0]).not.toContain('Run Collection…');
    expect(labels[1]).not.toContain('Run Folder…');
    expect(labels[2]).not.toContain('(no requests)');
  });
});
