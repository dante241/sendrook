import { get } from 'svelte/store';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { calls, emitEvent, mockCommands } from '../../test/ipc-mock';
import type { TreeNode_Serialize, WorkspaceTree_Serialize } from '../bindings';
import type { CommandName } from '../ipc';
import { tabs } from './tabs';
import { requestKindOf, workspace } from './workspace';

const A = '01HXWSSTORE00000000000RQA';
const B = '01HXWSSTORE00000000000RQB';
const C = '01HXWSSTORE00000000000RQC';
const COL = '01HXWSSTORE00000000000COL';

function request(id: string, url = 'https://api.x'): TreeNode_Serialize {
  return { id, kind: 'Request', name: id, method: 'GET', url, request_kind: 'http', children: [] };
}

function tree(name: string, url = 'https://api.x'): WorkspaceTree_Serialize {
  return {
    root: `/ws/${name}`,
    name,
    read_only: false,
    nodes: [{ id: COL, kind: 'Collection', name: 'c', method: null, url: null, request_kind: null, children: [A, B, C].map((id) => request(id, url)) }],
  };
}

type Handlers = Partial<Record<CommandName, (args: any) => unknown>>;

function engine(extra: Handlers = {}): Handlers {
  return {
    workspace_open: () => ({ tree: tree('one'), warnings: [] }),
    workspace_local_get: () => ({ tabs: [], focused_pane: 'primary' }),
    workspace_local_set: () => null,
    workspace_dirty: () => [],
    ...extra,
  };
}

const revisions = () => Object.fromEntries(get(tabs).items.map((t) => [t.requestId, t.revision]));
/** Requests of the open tabs, in bar order. */
const open = () => get(tabs).items.map((t) => t.requestId);

afterEach(() => {
  tabs.restore([], null);
});

describe('workspace store', () => {
  it('reloads open, clean tabs that changed on disk and leaves dirty or conflicted ones to the conflict flow', async () => {
    mockCommands(engine());
    expect(await workspace.open('/ws/one')).toBe(true);
    tabs.openPinned(A);
    tabs.openPinned(B);
    tabs.openPinned(C);
    tabs.markDirty(B);

    await emitEvent('workspace://changed', {
      tree: tree('one', 'https://pulled.x'),
      changed: [A, B, C],
      removed: [],
      conflicts: [[C, 'ChangedOnDisk']],
    });

    await vi.waitFor(() => expect(get(workspace).tree?.nodes[0].children[0].url).toBe('https://pulled.x'));
    expect(revisions()).toEqual({ [A]: 1, [B]: 0, [C]: 0 });
    expect(get(workspace).conflicts).toEqual({ [C]: 'ChangedOnDisk' });
  });

  it('keeps listening and saving tabs of the current workspace when switching fails', async () => {
    let fail = false;
    mockCommands(
      engine({
        workspace_open: () => {
          if (fail) throw { code: 'workspace.not_found', message: 'nope', detail: {} };
          return { tree: tree('one'), warnings: [] };
        },
      }),
    );
    expect(await workspace.open('/ws/one')).toBe(true);
    tabs.openPinned(A);

    fail = true;
    expect(await workspace.open('/ws/missing')).toBe(false);

    expect(open()).toEqual([A]);
    expect(get(workspace).tree?.name).toBe('one');

    const saved = calls('workspace_local_set').length;
    tabs.openPinned(B);
    expect(calls('workspace_local_set').length).toBe(saved + 1);

    await emitEvent('workspace://changed', { tree: tree('one'), changed: [A], removed: [B], conflicts: [] });
    await vi.waitFor(() => expect(open()).toEqual([A]));
    expect(revisions()).toEqual({ [A]: 1 });
  });

  it('drops the previous workspace tabs on a switch but keeps tabs opened while it was in flight', async () => {
    let opened!: (snapshot: unknown) => void;
    mockCommands(engine());
    expect(await workspace.open('/ws/one')).toBe(true);
    tabs.openPinned(A);
    mockCommands(engine({ workspace_open: () => new Promise((resolve) => (opened = resolve)) }));

    const switching = workspace.open('/ws/two');
    await vi.waitFor(() => expect(calls('workspace_open').length).toBe(1));
    const b = tabs.openPreview(B);
    opened({ tree: tree('two'), warnings: [] });

    expect(await switching).toBe(true);
    expect(open()).toEqual([B]);
    expect(get(tabs).active).toBe(b);
  });

  it('saves no tab change made while a switch is in flight into the workspace being opened', async () => {
    let opened!: (snapshot: unknown) => void;
    mockCommands(engine());
    expect(await workspace.open('/ws/one')).toBe(true);
    tabs.openPinned(A);
    mockCommands(engine({ workspace_open: () => new Promise((resolve) => (opened = resolve)) }));

    const switching = workspace.open('/ws/two');
    await vi.waitFor(() => expect(calls('workspace_open').length).toBe(1));
    tabs.openPreview(B);
    expect(calls('workspace_local_set')).toEqual([]);
    opened({ tree: tree('two'), warnings: [] });

    expect(await switching).toBe(true);
    expect(calls('workspace_local_set')).toEqual([]);
    tabs.openPinned(C);
    expect(calls('workspace_local_set').length).toBe(1);
  });

  it('saves tab changes made during a failed switch to the workspace that stays open', async () => {
    let failed!: (error: unknown) => void;
    mockCommands(engine());
    expect(await workspace.open('/ws/one')).toBe(true);
    const a = tabs.openPinned(A);
    mockCommands(engine({ workspace_open: () => new Promise((_, reject) => (failed = reject)) }));

    const switching = workspace.open('/ws/missing');
    await vi.waitFor(() => expect(calls('workspace_open').length).toBe(1));
    const b = tabs.openPinned(B);
    expect(calls('workspace_local_set')).toEqual([]);
    failed({ code: 'workspace.not_found', message: 'nope', detail: {} });

    expect(await switching).toBe(false);
    expect(calls('workspace_local_set')).toEqual([
      {
        state: {
          tabs: [
            { tab_id: a, request_id: A, pinned: false },
            { tab_id: b, request_id: B, pinned: false },
          ],
          active_tab: b,
          secondary_tab: null,
          focused_pane: 'primary',
        },
      },
    ]);
  });

  it('reset returns to no workspace: no tree, no tabs, and later changes of the old one are ignored', async () => {
    mockCommands(engine());
    expect(await workspace.open('/ws/one')).toBe(true);
    tabs.openPinned(A);
    tabs.openPinned(B);

    workspace.reset();
    const saves = calls('workspace_local_set').length;
    expect(get(workspace).tree).toBeNull();
    expect(get(tabs).items).toEqual([]);
    expect(get(tabs).active).toBeNull();

    await emitEvent('workspace://changed', { tree: tree('one'), changed: [A], removed: [], conflicts: [] });
    await new Promise((r) => setTimeout(r, 0));
    expect(get(workspace).tree).toBeNull();
    tabs.openPinned(C);
    expect(calls('workspace_local_set')).toHaveLength(saves);
  });

  it("shows the draft's kind over tree refreshes, and the saved kind again once the draft is discarded", async () => {
    const draft = (kind: string, dirty: boolean) => ({ request: { id: A, name: A, method: 'GET', url: '', kind }, dirty, conflict: null });
    mockCommands(
      engine({
        request_edit: (a) => draft(a.edit.Kind, true),
        item_rename: () => tree('one'),
        request_discard: () => draft('http', false),
      }),
    );
    expect(await workspace.open('/ws/one')).toBe(true);
    const tab = tabs.openPinned(A);
    const kind = () => requestKindOf(get(workspace).tree, A);

    await workspace.setRequestKind(A, 'websocket');
    expect(kind()).toBe('websocket');
    // The engine's tree carries the saved kind.
    expect(await workspace.rename(B, 'b')).toBe(true);
    expect(kind()).toBe('websocket');

    const closing = tabs.ask(tab);
    await tabs.resolveClose('discard');
    expect(await closing).toBe('discard');
    expect(kind()).toBe('http');
  });
});
