import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { get } from 'svelte/store';
import { afterEach, describe, expect, it } from 'vitest';
import TabBar from './TabBar.svelte';
import { calls, emitEvent, mockCommands } from '../../../test/ipc-mock';
import type { ConflictChoice, WorkspaceEvent_Serialize } from '../../bindings';
import type { CommandName } from '../../ipc';
import { tabs } from '../../stores/tabs';
import { workspace } from '../../stores/workspace';

// ---------------------------------------------------------------- mocked world: requests A, B

const COL = '01HXCONFC00000000000000C01';
const A = '01HXCONFRA0000000000000RA1';
const B = '01HXCONFRB0000000000000RB1';

type Handlers = Partial<Record<CommandName, (args: any) => unknown>>;

const node = (id: string, name: string) => ({ id, kind: 'Request', name, method: 'GET', url: `https://api.x/${name}`, children: [] });

const tree: any = {
  root: '/w',
  name: 'Conflict WS',
  read_only: false,
  nodes: [{ id: COL, kind: 'Collection', name: 'Users', method: null, url: null, children: [node(A, 'a'), node(B, 'b')] }],
};

function request(id: string) {
  return {
    id,
    name: id,
    method: 'GET',
    url: 'https://api.x/',
    params: [],
    path_params: [],
    headers: [],
    disabled_auto_headers: [],
    body: { type: 'none' },
    auth: { type: 'inherit' },
    settings: {},
  };
}

/** Requests with unsaved edits, as the engine sees them. */
const drafts = new Set<string>();

/** B's versions in conflict: the disk changed its URL and timeout, the tab its body and one header. */
function conflictVersions() {
  const base = { ...request(B), headers: [{ key: 'Accept', value: '*/*', enabled: true }] };
  return {
    file: 'b.req.yaml',
    base,
    disk: { ...base, url: 'https://api.x/v2', settings: { timeout_ms: 5000 } },
    mine: {
      ...base,
      headers: [...base.headers, { key: 'X-Api-Key', value: 'k-123', enabled: true }],
      body: { type: 'raw', lang: 'json', text: '{"a":1}' },
    },
  };
}

function world(): Handlers {
  const settings = {
    language: 'en',
    theme: 'Light',
    editor_font: null,
    editor_font_size: 13,
    ui_zoom_pct: 100,
    layout: { orientation: 'Vertical', sidebar_visible: true, sidebar_px: 260, split_ratio: 0.5 },
    defaults: {},
    ca_cert_path: null,
    display_limit_bytes: 2097152,
    allow_outside_workspace: false,
    recent_workspaces: ['/w'],
  };
  const draft = (a: any) => ({ request: request(a?.id ?? A), dirty: drafts.has(a?.id), conflict: null });
  const resolve = (a: any) => {
    if (a?.choice === 'TakeDisk') drafts.delete(a?.id);
    return draft(a);
  };
  const explain = {
    effective: { timeout_ms: 0, follow_redirects: true, max_redirects: 10, verify_tls: true, proxy: null, client_cert: null, spill_bytes: 10485760 },
    sources: { timeout_ms: 'Default', follow_redirects: 'Default', max_redirects: 'Default', verify_tls: 'Default', proxy: 'Default', client_cert: 'Default', spill_bytes: 'Default' },
    levels: [],
  };
  return {
    app_info: () => ({ version: '0.1.0', system_locale: 'en-US', settings_path: '/data/settings.json', data_dir: '/data', startup_ms: 1 }),
    app_reveal_data_dir: () => null,
    settings_get: () => ({ settings, revision: 0 }),
    settings_set: () => null,
    workspace_open: () => ({ tree, warnings: [] }),
    workspace_create: () => ({ tree, warnings: [] }),
    workspace_tree: () => tree,
    workspace_recent: () => settings.recent_workspaces,
    workspace_local_get: () => ({ tabs: [], focused_pane: 'primary' }),
    workspace_local_set: () => null,
    workspace_dirty: () => [...drafts],
    workspace_relative_path: (a) => a.path,
    item_create: () => [A, tree],
    item_rename: () => tree,
    item_delete: () => ({ undo: 1, tree }),
    item_restore: () => tree,
    item_duplicate: () => [A, tree],
    item_move: () => tree,
    item_path: () => '/w/users/b.req.yaml',
    item_reveal: () => null,
    settings_explain: () => explain,
    settings_set_level: () => explain,
    request_get: draft,
    request_edit: draft,
    request_save: draft,
    request_discard: draft,
    request_resolve_conflict: resolve,
    request_conflict_versions: conflictVersions,
    request_auto_headers: () => [],
    request_bulk_to_text: () => '',
    request_bulk_from_text: () => [],
    request_format_body: (a) => a.text,
    request_import_curl: () => [draft({ id: A }), []],
    request_export_snippet: () => ({ text: "curl 'https://api.x/'", warnings: [] }),
    request_send: () => null,
    request_cancel: () => true,
    response_text: () => ({ start: 0, lines: [], total_lines: 0 }),
    response_bytes: () => '',
    response_search: () => [],
    response_save: () => 0,
    response_close: () => null,
  };
}

// ---------------------------------------------------------------- helpers

function one(id: string): HTMLElement | null {
  return document.querySelector<HTMLElement>(`[data-testid="${id}"]`);
}

function tabEl(requestId: string): HTMLElement | null {
  return document.querySelector<HTMLElement>(`[data-testid="tab"][data-request-id="${requestId}"]`);
}

const has = (el: HTMLElement | null, attr: string) => Boolean(el?.hasAttribute(attr));

/** Opens the workspace and the tab bar with tabs A and B open, B (active) holding unsaved edits. */
async function bootWithDraftOnB() {
  cleanup();
  drafts.clear();
  mockCommands(world());
  tabs.restore([], null);
  await workspace.open('/w');
  render(TabBar);
  tabs.openPinned(A);
  tabs.openPinned(B);
  drafts.add(B);
  tabs.markDirty(B);
  await waitFor(() => expect(has(tabEl(B), 'data-dirty')).toBe(true));
}

/** The engine reports that B changed on disk while it has a draft. */
async function changedOnDisk() {
  const event: WorkspaceEvent_Serialize = {
    tree,
    changed: [B],
    removed: [],
    conflicts: [[B, 'ChangedOnDisk']],
    active_env: null,
    vars_revision: 0,
  };
  await emitEvent('workspace://changed', event);
  await waitFor(() => expect(one('conflict-alert')).not.toBeNull());
}

afterEach(() => cleanup());

describe('on-disk conflict of an open tab with a draft', () => {
  it('workspace://changed listing it in conflicts shows conflict-alert as an alertdialog and marks the tab', async () => {
    await bootWithDraftOnB();
    expect(one('conflict-alert')).toBeNull();
    expect(has(tabEl(B), 'data-conflict')).toBe(false);
    await changedOnDisk();
    expect(one('conflict-alert')!.getAttribute('role')).toBe('alertdialog');
    expect(has(tabEl(B), 'data-conflict')).toBe(true);
    expect(has(tabEl(A), 'data-conflict')).toBe(false);
  });

  const cases: [string, ConflictChoice][] = [
    ['conflict-keep-mine', 'KeepMine'],
    ['conflict-take-disk', 'TakeDisk'],
  ];
  for (const [button, choice] of cases) {
    it(`${button} calls request_resolve_conflict({ id, choice: "${choice}" })`, async () => {
      await bootWithDraftOnB();
      await changedOnDisk();
      expect(calls('request_resolve_conflict')).toHaveLength(0);
      const target = one('conflict-alert')!.querySelector<HTMLElement>(`[data-testid="${button}"]`);
      expect(target).not.toBeNull();
      await fireEvent.click(target!);
      await waitFor(() => expect(calls('request_resolve_conflict')).toEqual([{ id: B, choice }]));
      await waitFor(() => expect(one('conflict-alert')).toBeNull());
    });
  }

  it('Esc closes the alert without a command; the tab keeps its draft and stays in conflict', async () => {
    await bootWithDraftOnB();
    await changedOnDisk();
    fireEvent.keyDown(document.activeElement ?? document.body, { key: 'Escape', code: 'Escape', bubbles: true });
    await waitFor(() => expect(one('conflict-alert')).toBeNull());
    await new Promise((r) => setTimeout(r, 20));
    expect(calls('request_resolve_conflict')).toHaveLength(0);
    expect(calls('request_discard')).toHaveLength(0);
    expect(tabEl(B)).not.toBeNull();
    expect(has(tabEl(B), 'data-dirty')).toBe(true);
    expect(get(workspace).conflicts[B]).toBe('ChangedOnDisk');
    expect(has(tabEl(B), 'data-conflict')).toBe(true);
  });
});

describe('what each side changed', () => {
  it('names the file and lists the parts the disk and the tab each changed', async () => {
    await bootWithDraftOnB();
    await changedOnDisk();
    expect(calls('request_conflict_versions')).toEqual([{ id: B }]);
    const alert = one('conflict-alert')!;
    await waitFor(() => expect(alert.querySelector('h2')!.textContent).toBe('“b.req.yaml” changed on disk'));
    await waitFor(() => expect(one('conflict-disk-fields')).not.toBeNull());
    const row = (id: string) => [one(id)!.querySelector('.l')!.textContent, one(id)!.querySelector('.mono')!.textContent];
    expect(row('conflict-disk-fields')).toEqual(['On disk', 'url, timeout']);
    expect(row('conflict-mine-fields')).toEqual(['Your tab', 'body, X-Api-Key']);
  });

  it('Compare… shows both versions of every differing part side by side and can settle from there', async () => {
    await bootWithDraftOnB();
    await changedOnDisk();
    await fireEvent.click(await waitFor(() => one('conflict-compare')!));
    const sheet = await waitFor(() => one('conflict-compare') as HTMLElement & { role: string });
    expect(sheet.getAttribute('role')).toBe('dialog');
    expect(one('conflict-alert')).toBeNull();
    const rows = [...sheet.querySelectorAll<HTMLElement>('[data-testid="conflict-compare-row"]')];
    const cell = (row: HTMLElement, id: string) => row.querySelector(`[data-testid="${id}"]`)!.textContent;
    const byField = Object.fromEntries(rows.map((r) => [r.dataset.field, [cell(r, 'conflict-compare-disk'), cell(r, 'conflict-compare-mine')]]));
    expect(Object.keys(byField)).toEqual(['url', 'body', 'timeout', 'X-Api-Key']);
    expect(byField.url).toEqual(['https://api.x/v2', 'https://api.x/']);
    expect(byField.timeout).toEqual(['5000', 'Not set']);
    expect(byField['X-Api-Key']).toEqual(['Not set', 'k-123']);
    expect(JSON.parse(byField.body[1]!)).toEqual({ type: 'raw', lang: 'json', text: '{"a":1}' });

    await fireEvent.click(one('conflict-compare-back')!);
    await waitFor(() => expect(one('conflict-alert')).not.toBeNull());
    expect(calls('request_resolve_conflict')).toHaveLength(0);

    await fireEvent.click(one('conflict-compare')!);
    await fireEvent.click(await waitFor(() => one('conflict-compare-keep-mine')!));
    await waitFor(() => expect(calls('request_resolve_conflict')).toEqual([{ id: B, choice: 'KeepMine' }]));
  });
});
