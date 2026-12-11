import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { get } from 'svelte/store';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { calls, mockCommands } from '../../../test/ipc-mock';
import type { WindowLocalState_Serialize } from '../../bindings';
import { defineCommands } from '../../commands';
import type { CommandName } from '../../ipc';
import { tabs } from '../../stores/tabs';
import { workspace } from '../../stores/workspace';
import Icon from '../../ui/Icon.svelte';
import ConfirmDialog from '../common/ConfirmDialog.svelte';
import TabBar from './TabBar.svelte';

// ---------------------------------------------------------------- mocked world: requests A, B, C

const COL = '01HXTABSC00000000000000C01';
const A = '01HXTABSRA0000000000000RA1';
const B = '01HXTABSRB0000000000000RB1';
const C = '01HXTABSRC0000000000000RC1';

type Handlers = Partial<Record<CommandName, (args: any) => unknown>>;

const node = (id: string, name: string, method = 'GET') => ({ id, kind: 'Request', name, method, url: `https://api.x/${name}`, children: [] });

const tree = {
  root: '/w',
  name: 'Tabs WS',
  read_only: false,
  nodes: [{ id: COL, kind: 'Collection', name: 'Users', method: null, url: null, children: [node(A, 'a'), node(B, 'billing', 'POST'), node(C, 'c')] }],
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

/** Edits request `id`: the engine keeps a draft and the tab is marked dirty. */
function edit(id: string) {
  drafts.add(id);
  tabs.markDirty(id);
}

function world(local: WindowLocalState_Serialize): Handlers {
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
  const settle = (a: any) => {
    drafts.delete(a?.id);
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
    workspace_local_get: () => local,
    workspace_local_set: () => null,
    workspace_dirty: () => [...drafts],
    workspace_relative_path: (a) => a.path,
    item_create: () => [A, tree],
    item_rename: () => tree,
    item_delete: () => ({ undo: 1, tree }),
    item_restore: () => tree,
    item_duplicate: () => [A, tree],
    item_move: () => tree,
    item_path: () => '/w/users/a.req.yaml',
    item_reveal: () => null,
    settings_explain: () => explain,
    settings_set_level: () => explain,
    request_get: draft,
    request_edit: draft,
    request_save: settle,
    request_discard: settle,
    request_resolve_conflict: draft,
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

const NO_TABS: WindowLocalState_Serialize = { tabs: [], focused_pane: 'primary' };

/** Opens the workspace with `local` as this window's saved tabs and shows the tab bar and the close question. */
async function boot(local: WindowLocalState_Serialize = NO_TABS) {
  cleanup();
  drafts.clear();
  mockCommands(world(local));
  tabs.restore([], null);
  await workspace.open('/w');
  render(TabBar);
  render(ConfirmDialog);
}

/** Opens A, B, C as permanent tabs, in that order. */
async function openThree() {
  tabs.openPinned(A);
  tabs.openPinned(B);
  tabs.openPinned(C);
  await waitFor(() => expect(order()).toEqual([A, B, C]));
}

// ---------------------------------------------------------------- DOM helpers

function one(id: string): HTMLElement | null {
  return document.querySelector<HTMLElement>(`[data-testid="${id}"]`);
}

function tabEls(): HTMLElement[] {
  return Array.from(document.querySelectorAll<HTMLElement>('[data-testid="tab"][data-request-id]'));
}

function tabEl(requestId: string): HTMLElement | null {
  return tabEls().find((el) => el.dataset.requestId === requestId) ?? null;
}

/** Requests of the tabs in on-screen order. */
function order(): string[] {
  return tabEls().map((el) => el.dataset.requestId ?? '');
}

/** Asks to close the active tab, like Mod+W. */
function closeActive() {
  tabs.requestClose(get(tabs).active!);
}

const has = (el: HTMLElement | null, attr: string) => Boolean(el?.hasAttribute(attr));

function last(cmd: CommandName): any {
  const all = calls(cmd) as any[];
  return all[all.length - 1];
}

afterEach(() => cleanup());

/** The open close-question alert. */
function closeAlert(): HTMLElement | null {
  return document.querySelector<HTMLElement>('[role="alertdialog"]');
}

/** Path data of every icon drawn inside `el`, one string per icon. */
function glyphs(el: Element): string[] {
  return Array.from(el.querySelectorAll('svg')).map((svg) =>
    Array.from(svg.querySelectorAll('path'))
      .map((p) => p.getAttribute('d'))
      .join(' '),
  );
}

/** Path data of the `pin` icon as `Icon` draws it. */
function pinGlyph(): string {
  const drawn = render(Icon, { props: { name: 'pin' } });
  const [glyph] = glyphs(drawn.container);
  drawn.unmount();
  return glyph;
}

// ---------------------------------------------------------------- tab content

describe('tab content', () => {
  it('a tab shows the method badge and the request name', async () => {
    await boot();
    tabs.openPinned(B);
    await waitFor(() => expect(tabEl(B)).not.toBeNull());
    const badge = tabEl(B)!.querySelector<HTMLElement>('[data-testid="tab-method"]');
    expect(badge).not.toBeNull();
    expect(badge?.textContent?.trim()).toBe('POST');
    expect(tabEl(B)!.textContent).toContain('billing');
  });

  it('a preview tab has data-preview="true"; a permanent one does not', async () => {
    await boot();
    tabs.openPinned(A);
    tabs.openPreview(B);
    await waitFor(() => expect(tabEl(B)?.getAttribute('data-preview')).toBe('true'));
    expect(tabEl(A)?.getAttribute('data-preview')).not.toBe('true');
  });

  it('a dirty tab shows tab-dirty, a clean one does not', async () => {
    await boot();
    await openThree();
    expect(tabEl(B)!.querySelector('[data-testid="tab-dirty"]')).toBeNull();
    edit(B);
    await waitFor(() => expect(tabEl(B)!.querySelector('[data-testid="tab-dirty"]')).not.toBeNull());
    expect(tabEl(A)!.querySelector('[data-testid="tab-dirty"]')).toBeNull();
  });

  it('a pinned tab shows the pin icon, an unpinned one does not', async () => {
    await boot();
    await openThree();
    const pin = pinGlyph();
    const pinned = (id: string) => glyphs(tabEl(id)!).includes(pin);
    expect(pinned(C)).toBe(false);
    tabs.pin(tabEl(C)!.dataset.id!, true);
    await waitFor(() => expect(pinned(C)).toBe(true));
    expect(pinned(A)).toBe(false);
  });

  it('tab-add runs the new-request command', async () => {
    const run = vi.fn();
    defineCommands({ 'new-request': { run } });
    try {
      await boot();
      await fireEvent.click(one('tab-add')!);
      await waitFor(() => expect(run).toHaveBeenCalledTimes(1));
    } finally {
      defineCommands({});
    }
  });
});

// ---------------------------------------------------------------- closing a dirty tab

describe('closing a dirty tab asks first', () => {
  async function dirtyB() {
    await boot();
    await openThree();
    tabs.openPinned(B);
    edit(B);
    await waitFor(() => expect(has(tabEl(B), 'data-dirty')).toBe(true));
  }

  it('Mod+W on a clean tab closes it without asking', async () => {
    await boot();
    await openThree();
    tabs.openPinned(C);
    closeActive();
    await waitFor(() => expect(order()).toEqual([A, B]));
    expect(closeAlert()).toBeNull();
  });

  it("the question is an alertdialog with Save, Don't Save and Cancel; Save comes last", async () => {
    await dirtyB();
    closeActive();
    await waitFor(() => expect(closeAlert()).not.toBeNull());
    const ids = Array.from(closeAlert()!.querySelectorAll('button[data-testid]'))
      .map((b) => b.getAttribute('data-testid'))
      .filter((id) => id === 'confirm-save' || id === 'confirm-discard' || id === 'confirm-cancel');
    expect([...ids].sort()).toEqual(['confirm-cancel', 'confirm-discard', 'confirm-save']);
    expect(ids.at(-1)).toBe('confirm-save');
  });

  it('Mod+W on a dirty tab asks; Save calls request_save({id}) then closes', async () => {
    await dirtyB();
    closeActive();
    await waitFor(() => expect(closeAlert()).not.toBeNull());
    expect(tabEl(B)).not.toBeNull();
    await fireEvent.click(one('confirm-save')!);
    await waitFor(() => expect(tabEl(B)).toBeNull());
    expect(last('request_save')).toEqual({ id: B });
    expect(calls('request_discard')).toHaveLength(0);
    expect(closeAlert()).toBeNull();
  });

  it("Don't save calls request_discard({id}) then the tab disappears", async () => {
    await dirtyB();
    closeActive();
    await waitFor(() => expect(closeAlert()).not.toBeNull());
    await fireEvent.click(one('confirm-discard')!);
    await waitFor(() => expect(tabEl(B)).toBeNull());
    expect(last('request_discard')).toEqual({ id: B });
    expect(calls('request_save')).toHaveLength(0);
    expect(order()).toEqual([A, C]);
  });

  it('Cancel calls nothing and keeps the dirty tab', async () => {
    await dirtyB();
    closeActive();
    await waitFor(() => expect(closeAlert()).not.toBeNull());
    await fireEvent.click(one('confirm-cancel')!);
    await waitFor(() => expect(closeAlert()).toBeNull());
    expect(calls('request_save')).toHaveLength(0);
    expect(calls('request_discard')).toHaveLength(0);
    expect(order()).toEqual([A, B, C]);
    expect(has(tabEl(B), 'data-dirty')).toBe(true);
  });
});

describe('closing an edited unsaved request (reopened from history)', () => {
  const DRAFT = '01HXTABSDRAFT0000000000DR1';

  async function dirtyDraft(saved: boolean) {
    await boot();
    const asked: string[] = [];
    const stop = tabs.setDraftSaver(async (tab) => {
      asked.push(tab.requestId);
      return saved;
    });
    tabs.openUnsaved('tab-draft', DRAFT, 'Login', COL);
    edit(DRAFT);
    await waitFor(() => expect(has(tabEl(DRAFT), 'data-dirty')).toBe(true));
    closeActive();
    await waitFor(() => expect(closeAlert()).not.toBeNull());
    await fireEvent.click(one('confirm-save')!);
    return { asked, stop };
  }

  it('Save asks where to save it instead of request_save, then closes the tab', async () => {
    const { asked, stop } = await dirtyDraft(true);
    await waitFor(() => expect(tabEl(DRAFT)).toBeNull());
    expect(asked).toEqual([DRAFT]);
    expect(calls('request_save')).toHaveLength(0);
    stop();
  });

  it('Save then cancelling where to save keeps the tab open and edited', async () => {
    const { asked, stop } = await dirtyDraft(false);
    await waitFor(() => expect(asked).toEqual([DRAFT]));
    await waitFor(() => expect(closeAlert()).toBeNull());
    expect(tabEl(DRAFT)).not.toBeNull();
    expect(has(tabEl(DRAFT), 'data-dirty')).toBe(true);
    expect(calls('request_save')).toHaveLength(0);
    stop();
  });
});
