import { mockWindows } from '@tauri-apps/api/mocks';
import { get } from 'svelte/store';
import { beforeEach, describe, expect, it } from 'vitest';
import type { WorkspaceEntry } from '../bindings';
import { calls, emitEvent, mockCommands } from '../../test/ipc-mock';
import { notify } from './notify';
import { workspaces } from './workspaces';

const A = '/ws/alpha';
const B = '/ws/beta';
const C = '/ws/gone';

const entry = (path: string, patch: Partial<WorkspaceEntry> = {}): WorkspaceEntry => ({
  path,
  name: path.split('/').at(-1)!,
  missing: false,
  open: false,
  ...patch,
});

function info(path: string) {
  return {
    path,
    name: path.split('/').at(-1)!,
    format_version: 1,
    request_count: 3,
    environments: [],
    default_env: null,
    settings: { timeout_ms: 1000 },
    open: false,
  };
}

/** An engine whose recent list is `list`; forget / trash drop the row, move renames it. */
function engine(list: WorkspaceEntry[], extra: Record<string, (a: any) => unknown> = {}) {
  const state = { list };
  mockCommands({
    workspaces_list: () => state.list,
    workspaces_info: (a) => info(a.path),
    workspaces_forget: (a) => {
      state.list = state.list.filter((e) => e.path !== a.path);
      return null;
    },
    workspaces_trash: (a) => {
      state.list = state.list.filter((e) => e.path !== a.path);
      return null;
    },
    workspaces_move: (a) => {
      state.list = state.list.map((e) => (e.path === a.path ? { ...e, path: a.to } : e));
      return info(a.to);
    },
    ...extra,
  });
  return state;
}

const selected = () => get(workspaces).selected;

beforeEach(() => {
  notify.clear();
  workspaces.reset();
});

describe('workspaces store', () => {
  it('keeps the requested workspace selected and loads its details', async () => {
    engine([entry(A), entry(B)]);
    workspaces.reset(B);
    await workspaces.load();
    expect(selected()).toBe(B);
    expect(get(workspaces).info?.path).toBe(B);
    expect(calls('workspaces_info')).toEqual([{ path: B }]);
  });

  it('selects the first row when the requested path is not listed', async () => {
    engine([entry(A), entry(B)]);
    workspaces.reset('/ws/unknown');
    await workspaces.load();
    expect(selected()).toBe(A);
  });

  it('does not ask for the details of a workspace whose folder is missing', async () => {
    engine([entry(C, { missing: true })]);
    await workspaces.load();
    expect(selected()).toBe(C);
    expect(get(workspaces).info).toBeNull();
    expect(calls('workspaces_info')).toHaveLength(0);
  });

  it('selects the row that took the removed one’s place, or the new last row', async () => {
    engine([entry(A), entry(B), entry(C)]);
    workspaces.reset(B);
    await workspaces.load();
    expect(await workspaces.forget(B)).toBe(true);
    expect(calls('workspaces_forget')).toEqual([{ path: B }]);
    expect(selected()).toBe(C);
    await workspaces.trash(C);
    expect(selected()).toBe(A);
    await workspaces.forget(A);
    expect(selected()).toBeNull();
  });

  it('follows a moved workspace to its new folder', async () => {
    engine([entry(A), entry(B)]);
    workspaces.reset(B);
    await workspaces.load();
    await workspaces.move(B, '/vol/beta');
    expect(selected()).toBe('/vol/beta');
    expect(get(workspaces).info?.path).toBe('/vol/beta');
  });

  it('shows a failed command’s error and keeps the list as it was, without reloading', async () => {
    engine([entry(A), entry(B)], {
      workspaces_rename: () => {
        throw { code: 'workspace.io', message: 'disk full', detail: {} };
      },
    });
    await workspaces.load();
    const before = calls('workspaces_list').length;
    expect(await workspaces.rename(A, 'New')).toBe(false);
    expect(get(notify.errors).map((e) => e.error.code)).toEqual(['workspace.io']);
    expect(calls('workspaces_list')).toHaveLength(before);
    expect(get(workspaces).entries.map((e) => e.path)).toEqual([A, B]);
  });

  it('sets or clears the checkout’s file change policy, then reloads', async () => {
    engine([entry(A)], { workspaces_set_file_change: (a) => ({ ...info(a.path), file_change: a.policy }) });
    await workspaces.load();
    expect(await workspaces.setFileChange(A, 'keep_mine')).toBe(true);
    expect(await workspaces.setFileChange(A, null)).toBe(true);
    expect(calls('workspaces_set_file_change')).toEqual([
      { path: A, policy: 'keep_mine' },
      { path: A, policy: null },
    ]);
    expect(calls('workspaces_list')).toHaveLength(3);
  });

  it('turns reloading on change off and on again, then reloads', async () => {
    engine([entry(A)], { workspaces_set_reload: (a) => ({ ...info(a.path), reload_on_change: a.reload }) });
    await workspaces.load();
    expect(await workspaces.setReload(A, false)).toBe(true);
    expect(await workspaces.setReload(A, true)).toBe(true);
    expect(calls('workspaces_set_reload')).toEqual([
      { path: A, reload: false },
      { path: A, reload: true },
    ]);
    expect(calls('workspaces_list')).toHaveLength(3);
  });

  it('reloads after every command', async () => {
    engine([entry(A)], { workspaces_reveal: () => null, workspaces_set_default_env: (a) => info(a.path) });
    await workspaces.load();
    await workspaces.reveal(A);
    await workspaces.setDefaultEnv(A, null);
    expect(calls('workspaces_list')).toHaveLength(3);
    expect(calls('workspaces_set_default_env')).toEqual([{ path: A, env: null }]);
  });

  it('selects the workspace named by workspaces://select sent to this window', async () => {
    engine([entry(A), entry(B)]);
    mockWindows('workspaces');
    await workspaces.load();
    const stop = await workspaces.listen();
    await emitEvent('workspaces://select', { path: B }, 'workspaces');
    await expect.poll(() => get(workspaces).info?.path).toBe(B);
    expect(selected()).toBe(B);
    stop();
  });
});
