import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { calls, mockCommands } from '../../../test/ipc-mock';
import type { WorkspaceTree_Serialize } from '../../bindings';
import type { CommandName } from '../../ipc';
import WorkspaceMenu from './WorkspaceMenu.svelte';

/** What the native folder picker returns next. */
const picker = vi.hoisted(() => ({ path: null as string | null }));

vi.mock('@tauri-apps/plugin-dialog', () => ({
  open: vi.fn(async () => picker.path),
}));

const REQ = '01HXWSMENR00000000000000R1';

type Handlers = Partial<Record<CommandName, (args: any) => unknown>>;

/** `readOnly` is how the engine reports a workspace with a newer `format_version`. */
function tree(root: string, readOnly = false): WorkspaceTree_Serialize {
  return { root, name: 'WS', read_only: readOnly, nodes: [] };
}

function world(opts: { dirty?: string[]; readOnly?: boolean } = {}): Handlers {
  return {
    workspace_open: (a) => ({ tree: tree(a.path, opts.readOnly), warnings: [] }),
    workspace_create: (a) => ({ tree: tree(a.path), warnings: [] }),
    workspace_tree: () => tree('/w'),
    workspace_recent: () => ['/a', '/b'],
    workspace_dirty: () => opts.dirty ?? [],
    workspace_local_get: () => ({ tabs: [], focused_pane: 'primary' }),
    workspace_local_set: () => null,
    response_close: () => null,
  };
}

afterEach(() => {
  cleanup();
  picker.path = null;
});

function byTestId(id: string): HTMLElement {
  const el = document.querySelector<HTMLElement>(`[data-testid="${id}"]`);
  if (!el) throw new Error(`no ${id}`);
  return el;
}

function recent(path: string): HTMLElement {
  const el = document.querySelector<HTMLElement>(`[data-testid="ws-recent-item"][data-path="${path}"]`);
  if (!el) throw new Error(`no recent item ${path}`);
  return el;
}

describe('recent workspaces', () => {
  it('lists workspace_recent and opens a clean switch right away', async () => {
    mockCommands(world());
    render(WorkspaceMenu);
    await waitFor(() => recent('/b'));
    expect(recent('/a')).toBeTruthy();
    await fireEvent.click(recent('/b'));
    await waitFor(() => expect(calls('workspace_open')).toContainEqual({ path: '/b' }));
  });

  it('asks before switching while workspace_dirty is not empty', async () => {
    mockCommands(world({ dirty: [REQ] }));
    render(WorkspaceMenu);
    await waitFor(() => recent('/b'));
    await fireEvent.click(recent('/b'));
    await waitFor(() => expect(document.querySelector('[role="dialog"]')).not.toBeNull());
    expect(calls('workspace_dirty').length).toBeGreaterThan(0);
    expect(calls('workspace_open')).toEqual([]);
  });

  it('opens a recent workspace in a new window without switching this one or asking', async () => {
    mockCommands({ ...world({ dirty: [REQ] }), window_open: () => ({ label: 'workspace-01HXWSMENW0000000000000W1', transfer_id: null }) });
    render(WorkspaceMenu);
    await waitFor(() => recent('/b'));
    const button = document.querySelector<HTMLElement>('[data-testid="ws-recent-new-window"][data-path="/b"]')!;
    expect(button.getAttribute('aria-label')).toBeTruthy();
    await fireEvent.click(button);
    await waitFor(() => expect(calls('window_open')).toEqual([{ target: { type: 'workspace', path: '/b' } }]));
    expect(calls('workspace_open')).toEqual([]);
    expect(document.querySelector('[role="dialog"]')).toBeNull();
  });
});

describe('open and create', () => {
  it('open picks a folder and opens it', async () => {
    mockCommands(world());
    picker.path = '/picked';
    render(WorkspaceMenu);
    await fireEvent.click(byTestId('ws-open'));
    await waitFor(() => expect(calls('workspace_open')).toContainEqual({ path: '/picked' }));
  });

  it('create with the Demo template', async () => {
    mockCommands(world());
    picker.path = '/new/demo';
    render(WorkspaceMenu);
    await fireEvent.click(byTestId('ws-create'));
    await waitFor(() => byTestId('ws-template-demo'));
    await fireEvent.click(byTestId('ws-template-demo'));
    await waitFor(() =>
      expect(calls('workspace_create')).toContainEqual(expect.objectContaining({ path: '/new/demo', template: 'Demo' })),
    );
  });

  it('create with the Empty template', async () => {
    mockCommands(world());
    picker.path = '/new/empty';
    render(WorkspaceMenu);
    await fireEvent.click(byTestId('ws-create'));
    await waitFor(() => byTestId('ws-template-empty'));
    await fireEvent.click(byTestId('ws-template-empty'));
    await waitFor(() =>
      expect(calls('workspace_create')).toContainEqual(expect.objectContaining({ path: '/new/empty', template: 'Empty' })),
    );
  });
});

describe('read-only banner', () => {
  it('shows only when the opened workspace is read-only', async () => {
    mockCommands(world({ readOnly: false }));
    render(WorkspaceMenu);
    await waitFor(() => recent('/a'));
    await fireEvent.click(recent('/a'));
    await waitFor(() => expect(calls('workspace_open')).toContainEqual({ path: '/a' }));
    await new Promise((r) => setTimeout(r, 20));
    expect(document.querySelector('[data-testid="ws-readonly"]')).toBeNull();

    mockCommands(world({ readOnly: true }));
    await waitFor(() => recent('/b'));
    await fireEvent.click(recent('/b'));
    await waitFor(() => expect(calls('workspace_open')).toContainEqual({ path: '/b' }));
    await waitFor(() => byTestId('ws-readonly'));
  });
});
