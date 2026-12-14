// The gRPC and MCP request kinds in the UI: their badge and its tooltip, creating one (sidebar `+`,
// right-click New Request, palette), switching a request to one (Request Kind pop-ups) and the editor
// the request pane loads for each.
//
// Clause → test:
//   AC-03.f create gRPC / MCP       ac03_f_*
//   AC-03.g kind look, Request Kind ac03_g_*
//   AC-22.d badge tooltip           ac22_d_*

import { cleanup, fireEvent, waitFor } from '@testing-library/svelte';
import { get } from 'svelte/store';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import {
  bootWorkspace,
  calls,
  menus,
  openMenu,
  openRequest,
  request,
  row,
  tabRequestId,
  tabs as tabEls,
  type Json,
} from '../../../../tests/acceptance/harness';
import { COMMAND_IDS, executeCommand } from '../../commands';
import { setLang, t } from '../../i18n';
import type { MenuEntry } from '../../native-menu';
import { tabs } from '../../stores/tabs';
import { kindLook } from '../../ui/method';
import * as protocols from './index';

const id = (s: string) => `01HXRPCK${s}`.padEnd(26, '0');
const PROTOCOLS = id('C1');
const SAY_HELLO = id('R1');
const LOCAL_TOOLS = id('R2');
const PING = id('R3');
const COUNTRIES = id('R4');
const RPC_KINDS = ['grpc', 'mcp'] as const;
/** The id `item_create` returns for a new request of each kind, so a test can tell them apart. */
const CREATED: Record<(typeof RPC_KINDS)[number], string> = { grpc: id('R8'), mcp: id('R9') };

function requests(): Record<string, Json> {
  return {
    [SAY_HELLO]: request(SAY_HELLO, 'Say hello', 'POST', 'grpc://localhost:50051', {
      kind: 'grpc',
      grpc: { source: { type: 'reflection' }, method: 'helloworld.Greeter/SayHello', message: '{}' },
    }),
    [LOCAL_TOOLS]: request(LOCAL_TOOLS, 'Local tools', 'POST', '', {
      kind: 'mcp',
      mcp: { transport: { type: 'stdio', command: 'node server.js' } },
    }),
    [PING]: request(PING, 'Ping', 'GET', 'https://api.test/ping'),
    [COUNTRIES]: request(COUNTRIES, 'Countries', 'POST', '{{countriesApi}}/graphql', {
      kind: 'graphql',
      body: { type: 'graphql', query: 'query Countries { continent { name } }' },
    }),
    [CREATED.grpc]: request(CREATED.grpc, 'New gRPC request', 'POST', '', { kind: 'grpc', grpc: { source: { type: 'reflection' } } }),
    [CREATED.mcp]: request(CREATED.mcp, 'New MCP request', 'POST', '', {
      kind: 'mcp',
      mcp: { transport: { type: 'stdio', command: '' } },
    }),
  };
}

function leaf(r: Json): Json {
  return { id: r.id, kind: 'Request', name: r.name, method: r.method, url: r.url, request_kind: r.kind ?? 'http', children: [] };
}

function treeWith(extra: Json[] = []): Json {
  const reqs = requests();
  return {
    root: '/w',
    name: 'proto-api',
    read_only: false,
    nodes: [
      {
        id: PROTOCOLS,
        kind: 'Collection',
        name: 'Protocols',
        method: null,
        url: null,
        request_kind: null,
        children: [SAY_HELLO, LOCAL_TOOLS, PING, COUNTRIES].map((k) => leaf(reqs[k])).concat(extra),
      },
    ],
  };
}

async function boot() {
  let tree = treeWith();
  const created: Json[] = [];
  await bootWorkspace({
    requests: requests(),
    handlers: {
      workspace_open: () => ({ tree, warnings: [] }),
      workspace_tree: () => tree,
      item_create: (a: Json) => {
        const kind = a.requestKind as (typeof RPC_KINDS)[number];
        created.push(leaf(requests()[CREATED[kind]]));
        tree = treeWith(created);
        return [CREATED[kind], tree];
      },
    },
  });
  await executeCommand('expand-all');
  await row(SAY_HELLO);
}

/** Every entry of `items`, submenus included, depth first. */
function flat(items: MenuEntry[]): MenuEntry[] {
  return items.flatMap((e) => ('items' in e ? [e, ...flat(e.items)] : [e]));
}

/** The entry of `items` (submenus included) that `match` picks; fails when there is none. */
function entry(items: MenuEntry[], match: (e: Extract<MenuEntry, { id: string }>) => boolean) {
  const found = flat(items).find((e) => 'id' in e && match(e));
  if (!found || !('action' in found)) throw new Error('no such menu entry');
  return found;
}

const opened = () => get(tabs).items.map((tab) => tab.requestId);

/** The request of the active tab. */
const activeRequest = () => {
  const state = get(tabs);
  return state.items.find((tab) => tab.id === state.active)?.requestId;
};

/** Buttons under `root` with no text: icon-only. */
const iconOnlyButtons = (root: ParentNode) =>
  Array.from(root.querySelectorAll<HTMLElement>('button')).filter((b) => (b.textContent ?? '').trim() === '');

const createdKinds = () => (calls('item_create') as Json[]).map((a) => a.requestKind);

function kindEdits(): Json[] {
  return (calls('request_edit') as Json[]).filter((a) => a.edit && 'Kind' in a.edit);
}

const optionLabels = (select: HTMLSelectElement) => Array.from(select.options).map((o) => o.textContent?.trim() ?? '');

/** The pop-up in the request pane that offers the gRPC kind (by its `request-kind-grpc` label). */
function kindPopup(): Promise<HTMLSelectElement> {
  return waitFor(
    () => {
      const selects = Array.from(document.querySelectorAll<HTMLSelectElement>('[data-testid="request-pane"] select'));
      return selects.find((s) => optionLabels(s).includes(t('request-kind-grpc'))) ?? Promise.reject(new Error('no kind pop-up offers gRPC'));
    },
    { timeout: 3000 },
  );
}

async function chooseLabel(select: HTMLSelectElement, label: string) {
  const option = Array.from(select.options).find((o) => o.textContent?.trim() === label);
  if (!option) throw new Error(`no option ${label}`);
  select.value = option.value;
  await fireEvent.change(select, { target: { value: option.value } });
}

beforeEach(() => setLang('en'));
afterEach(() => {
  cleanup();
  setLang('en');
});

describe('kind look and badge', () => {
  it('ac03_g_kind_look_draws_grpc_and_mcp_as_m_other', () => {
    expect(kindLook('grpc', 'POST')).toEqual({ cls: 'm-other', short: 'GRPC' });
    expect(kindLook('mcp', 'GET')).toEqual({ cls: 'm-other', short: 'MCP' });
  });

  // Spec: "Badge loại ở sidebar: tooltip là thuộc tính `title` = chuỗi `request-kind-*`."
  it('ac22_d_sidebar_badges_carry_the_kind_tooltip', async () => {
    await boot();
    const grpc = (await row(SAY_HELLO)).querySelector<HTMLElement>('.m-other');
    const mcp = (await row(LOCAL_TOOLS)).querySelector<HTMLElement>('.m-other');
    expect(grpc?.textContent?.trim()).toBe('GRPC');
    expect(mcp?.textContent?.trim()).toBe('MCP');
    expect(grpc?.title).toBe(t('request-kind-grpc'));
    expect(mcp?.title).toBe(t('request-kind-mcp'));
    expect(t('request-kind-grpc')).toBe('gRPC');
    expect(t('request-kind-mcp')).toBe('MCP');
  });
});

describe('creating a gRPC or MCP request', () => {
  it('ac03_f_plus_menu_offers_grpc_and_mcp_and_creates_and_opens_them', async () => {
    await boot();
    await fireEvent.click(await row(PROTOCOLS));
    for (const kind of RPC_KINDS) {
      const before = menus.length;
      await fireEvent.click(document.querySelector<HTMLElement>('[data-testid="sidebar-new-request"]')!);
      await waitFor(() => expect(menus.length).toBe(before + 1));
      const item = entry(menus[menus.length - 1].items, (e) => e.id === `new-menu-request-${kind}`);
      expect(item.label).toBe(t(`new-menu-request-${kind}`));
      await item.action();
      await waitFor(() => expect(createdKinds().at(-1)).toBe(kind));
      expect(calls('item_create').at(-1)).toEqual(expect.objectContaining({ parent: { Collection: PROTOCOLS }, kind: 'Request' }));
      await waitFor(() => expect(opened()).toContain(CREATED[kind]));
    }
  });

  it('ac03_f_right_click_new_request_offers_grpc_and_mcp', async () => {
    await boot();
    for (const kind of RPC_KINDS) {
      const { menu } = await openMenu(await row(PROTOCOLS));
      await entry(menu.items, (e) => e.label === t(`new-menu-request-${kind}`)).action();
      await waitFor(() => expect(createdKinds().at(-1)).toBe(kind));
      expect(calls('item_create').at(-1)).toEqual(expect.objectContaining({ parent: { Collection: PROTOCOLS }, kind: 'Request' }));
    }
  });

  // Spec: "Palette: lệnh `new-request-grpc` / `new-request-mcp`, nhãn từ khoá `palette-cmd-new-request-grpc|mcp`;
  // DOM palette dùng các testid sẵn có (`palette-input`, `palette-row` với `data-id`)."
  it('ac03_f_palette_lists_and_runs_new_request_grpc_and_mcp', async () => {
    expect(COMMAND_IDS).toEqual(expect.arrayContaining(['new-request-grpc', 'new-request-mcp']));
    await boot();
    await executeCommand('palette');
    const input = await waitFor(
      () => document.querySelector<HTMLInputElement>('[data-testid="palette-input"]') ?? Promise.reject(new Error('no palette')),
    );
    await fireEvent.input(input, { target: { value: 'new' } });
    for (const kind of RPC_KINDS) {
      const option = await waitFor(
        () =>
          document.querySelector<HTMLElement>(`[data-testid="palette-row"][data-id="new-request-${kind}"]`) ??
          Promise.reject(new Error(`no new-request-${kind}`)),
      );
      expect(option.textContent).toContain(t(`palette-cmd-new-request-${kind}`));
    }
    await fireEvent.keyDown(input, { key: 'Escape' });
    for (const kind of RPC_KINDS) {
      const before = calls('item_create').length;
      await executeCommand(`new-request-${kind}` as (typeof COMMAND_IDS)[number]);
      await waitFor(() => expect(calls('item_create')).toHaveLength(before + 1));
      expect(calls('item_create').at(-1)).toEqual(expect.objectContaining({ kind: 'Request', requestKind: kind }));
      // The command opened the request it created: its own id, with its kind's badge on the tab.
      await waitFor(() => expect(activeRequest()).toBe(CREATED[kind]));
      const tab = await waitFor(
        () => tabEls().find((el) => tabRequestId(el) === CREATED[kind]) ?? Promise.reject(new Error(`no tab for ${kind}`)),
      );
      expect(tab.querySelector('.m-other')?.textContent?.trim()).toBe(kindLook(kind, '').short);
    }
    expect(opened()).toEqual(expect.arrayContaining([CREATED.grpc, CREATED.mcp]));
  });
});

describe('Request Kind', () => {
  // Spec: "submenu `Request Kind ▸` hiển thị đúng chuỗi Fluent `request-kind-grpc` / `request-kind-mcp`."
  it('ac03_g_sidebar_request_kind_offers_grpc_and_mcp_and_edits_the_kind', async () => {
    await boot();
    const first = await openMenu(await row(PING));
    const grpc = entry(first.menu.items, (e) => e.id === 'ctx-request-kind-grpc');
    expect(grpc.label).toBe(t('request-kind-grpc'));
    await grpc.action();
    await waitFor(() => expect(kindEdits()).toEqual([expect.objectContaining({ id: PING, edit: { Kind: 'grpc' } })]));

    const second = await openMenu(await row(SAY_HELLO));
    const mcp = entry(second.menu.items, (e) => e.id === 'ctx-request-kind-mcp');
    expect(mcp.label).toBe(t('request-kind-mcp'));
    await mcp.action();
    await waitFor(() => expect(kindEdits()).toHaveLength(2));
    expect(kindEdits()[1]).toEqual(expect.objectContaining({ id: SAY_HELLO, edit: { Kind: 'mcp' } }));
  });

  // Spec: "Lựa chọn loại trong pop-up method (HTTP/GQL) ... hiển thị đúng chuỗi Fluent `request-kind-grpc` /
  // `request-kind-mcp`"; "pane request có `data-testid="request-pane"`".
  it('ac03_g_http_method_popup_offers_grpc_and_mcp_and_edits_the_kind', async () => {
    await boot();
    await openRequest(PING, true);
    const select = await kindPopup();
    for (const kind of RPC_KINDS) expect(optionLabels(select)).toContain(t(`request-kind-${kind}`));
    await chooseLabel(select, t('request-kind-mcp'));
    await waitFor(() => expect(kindEdits()).toEqual([expect.objectContaining({ id: PING, edit: { Kind: 'mcp' } })]));
  });

  // Spec: "Lựa chọn loại trong pop-up method (HTTP/GQL) ... hiển thị đúng chuỗi Fluent `request-kind-grpc` /
  // `request-kind-mcp`"; "pane request có `data-testid="request-pane"`".
  it('ac03_g_graphql_kind_popup_offers_grpc_and_mcp_and_edits_the_kind', async () => {
    await boot();
    await openRequest(COUNTRIES, true);
    const select = await kindPopup();
    for (const kind of RPC_KINDS) expect(optionLabels(select)).toContain(t(`request-kind-${kind}`));
    await chooseLabel(select, t('request-kind-grpc'));
    await waitFor(() => expect(kindEdits()).toEqual([expect.objectContaining({ id: COUNTRIES, edit: { Kind: 'grpc' } })]));
  });
});

describe('editor by kind', () => {
  it('ac03_g_loaders_give_the_grpc_and_mcp_editors', async () => {
    expect(await protocols.loadGrpcEditor()).toBeTypeOf('function');
    expect(await protocols.loadMcpEditor()).toBeTypeOf('function');
  });

  // Spec: "Gốc editor theo loại: `data-testid="grpc-editor"` và `"mcp-editor"`; pane request có
  // `data-testid="request-pane"`; ô method HTTP là `data-testid="method-select"` (... request gRPC/MCP không hiện ô method)."
  it('ac03_g_request_pane_shows_the_editor_of_the_kind', async () => {
    await boot();
    for (const [rid, testid, other] of [
      [SAY_HELLO, 'grpc-editor', 'mcp-editor'],
      [LOCAL_TOOLS, 'mcp-editor', 'grpc-editor'],
    ] as const) {
      await openRequest(rid, true);
      const editor = await waitFor(
        () => document.querySelector<HTMLElement>(`[data-testid="${testid}"]`) ?? Promise.reject(new Error(`no ${testid}`)),
      );
      expect(editor.closest('[data-testid="request-pane"]')).not.toBeNull();
      expect(document.querySelector(`[data-testid="${other}"]`)).toBeNull();
      expect(document.querySelector('[data-testid="method-select"]')).toBeNull();
    }
  });

  // Spec: "AC-22.d: mọi nút chỉ-icon mới của T16 có `aria-label` không rỗng." Scoped to everything T16 touches
  // as rendered: the whole sidebar (its `+` and rows with GRPC/MCP badges) and the request pane with a gRPC
  // and an MCP request open in turn.
  it('ac22_d_every_icon_only_button_in_sidebar_and_rpc_request_pane_has_an_aria_label', async () => {
    await boot();
    for (const [rid, testid] of [
      [SAY_HELLO, 'grpc-editor'],
      [LOCAL_TOOLS, 'mcp-editor'],
    ] as const) {
      await openRequest(rid, true);
      await waitFor(
        () => document.querySelector<HTMLElement>(`[data-testid="${testid}"]`) ?? Promise.reject(new Error(`no ${testid}`)),
      );
      const roots = Array.from(document.querySelectorAll<HTMLElement>('[data-testid="sidebar"], [data-testid="request-pane"]'));
      const iconOnly = roots.flatMap((r) => iconOnlyButtons(r));
      expect(iconOnly.length).toBeGreaterThanOrEqual(1);
      const unlabelled = iconOnly.filter((b) => (b.getAttribute('aria-label') ?? '').trim() === '').map((b) => b.outerHTML.slice(0, 120));
      expect(unlabelled).toEqual([]);
    }
  });
});
