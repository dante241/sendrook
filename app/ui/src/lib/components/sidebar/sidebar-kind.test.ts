// Creating a request of a kind (sidebar `+`, right-click New Request, palette) and switching a
// request's kind from its right-click menu.
//
// Clause → test:
//   AC-20.a New Request submenu   ac20_a_*
//   AC-20.b palette commands      ac20_b_*
//   AC-20.c Request Kind submenu  ac20_c_*

import { fireEvent, waitFor } from '@testing-library/svelte';
import { get } from 'svelte/store';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { bootWorkspace, calls, menus, openMenu, request, row, type Json } from '../../../../tests/acceptance/harness';
import type { MenuEntry } from '../../native-menu';
import { executeCommand } from '../../commands';
import { setLang, t } from '../../i18n';
import { tabs } from '../../stores/tabs';

const id = (s: string) => `01HXSKND${s}`.padEnd(26, '0');
const PROTOCOLS = id('C1');
const COUNTRIES = id('R1');
const JSON_REQ = id('R2');
const CREATED = id('R9');

const KINDS = ['http', 'graphql', 'websocket', 'sse', 'grpc', 'mcp', 'socketio', 'mqtt', 'soap'] as const;

function requests(): Record<string, Json> {
  return {
    [COUNTRIES]: request(COUNTRIES, 'Countries', 'POST', '{{countriesApi}}/graphql', {
      kind: 'graphql',
      body: { type: 'graphql', query: 'query Countries { continent { name } }' },
    }),
    [JSON_REQ]: request(JSON_REQ, 'Get JSON', 'GET', '{{countriesApi}}/graphql-html'),
    [CREATED]: request(CREATED, 'New request', 'POST', ''),
  };
}

function leaf(r: Json, kind: string): Json {
  return { id: r.id, kind: 'Request', name: r.name, method: r.method, url: r.url, request_kind: kind, children: [] };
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
        children: [leaf(reqs[COUNTRIES], 'graphql'), leaf(reqs[JSON_REQ], 'http'), ...extra],
      },
    ],
  };
}

const TREE = treeWith();

async function boot() {
  await bootWorkspace({
    requests: requests(),
    handlers: {
      workspace_open: () => ({ tree: TREE, warnings: [] }),
      workspace_tree: () => TREE,
      item_create: (a: Json) => [CREATED, treeWith([leaf(requests()[CREATED], a.requestKind ?? 'http')])],
    },
  });
  await executeCommand('expand-all');
  await row(COUNTRIES);
}

/** Every entry of `items`, submenus included, depth first. */
function flat(items: MenuEntry[]): MenuEntry[] {
  return items.flatMap((e) => ('items' in e ? [e, ...flat(e.items)] : [e]));
}

/** The submenu of `items` whose entries are exactly `ids` (separators skipped). */
function submenuWith(items: MenuEntry[], ids: string[]): MenuEntry[] {
  const sub = flat(items).find(
    (e) => 'items' in e && JSON.stringify(e.items.flatMap((i) => ('id' in i ? [i.id] : []))) === JSON.stringify(ids),
  );
  if (!sub || !('items' in sub)) throw new Error(`no submenu with ${ids.join(', ')}`);
  return sub.items;
}

async function run(items: MenuEntry[], entryId: string) {
  const entry = items.find((e) => 'id' in e && e.id === entryId);
  if (!entry || !('action' in entry)) throw new Error(`no menu entry ${entryId}`);
  await entry.action();
}

const opened = () => get(tabs).items.map((tab) => tab.requestId);

function kindEdits(): Json[] {
  return (calls('request_edit') as Json[])
    .map((a) => a.edit)
    .filter((e) => e && 'Kind' in e)
    .map((e) => e.Kind);
}

beforeEach(() => setLang('en'));
afterEach(() => setLang('en'));

describe('New Request submenu', () => {
  it('ac20_a_plus_button_offers_the_six_kinds_and_graphql_creates_and_opens_it', async () => {
    await boot();
    await fireEvent.click(await row(PROTOCOLS));
    const before = menus.length;
    await fireEvent.click(document.querySelector<HTMLElement>('[data-testid="sidebar-new-request"]')!);
    await waitFor(() => expect(menus.length).toBe(before + 1));
    const sub = submenuWith(
      menus[menus.length - 1].items,
      KINDS.map((k) => `new-menu-request-${k}`),
    );
    // HTTP carries ⌘N: the native accelerator of the New request shortcut (mod+N by default).
    const http = sub.find((e) => 'id' in e && e.id === 'new-menu-request-http') as { accelerator?: string | null };
    expect(http.accelerator).toBe('CmdOrCtrl+N');
    await run(sub, 'new-menu-request-graphql');
    await waitFor(() =>
      expect(calls('item_create')).toContainEqual(
        expect.objectContaining({ parent: { Collection: PROTOCOLS }, kind: 'Request', requestKind: 'graphql' }),
      ),
    );
    await waitFor(() => expect(opened()).toContain(CREATED));
  });

  it('ac20_a_right_click_new_request_offers_the_six_kinds', async () => {
    await boot();
    const { menu } = await openMenu(await row(PROTOCOLS));
    const sub = submenuWith(
      menu.items,
      KINDS.map((k) => `ctx-new-request-${k}`),
    );
    await run(sub, 'ctx-new-request-websocket');
    await waitFor(() =>
      expect(calls('item_create')).toContainEqual(
        expect.objectContaining({ parent: { Collection: PROTOCOLS }, kind: 'Request', requestKind: 'websocket' }),
      ),
    );
  });
});

describe('palette New Request commands', () => {
  const COMMANDS = [
    ['new-request-graphql', 'graphql'],
    ['new-request-websocket', 'websocket'],
    ['new-request-sse', 'sse'],
  ] as const;

  it('ac20_b_palette_lists_the_new_request_kind_commands', async () => {
    await boot();
    await executeCommand('palette');
    const input = await waitFor(
      () => document.querySelector<HTMLInputElement>('[data-testid="palette-input"]') ?? Promise.reject(new Error('no palette')),
    );
    await fireEvent.input(input, { target: { value: 'new' } });
    for (const [command] of COMMANDS) {
      const option = await waitFor(
        () =>
          document.querySelector<HTMLElement>(`[data-testid="palette-row"][data-kind="command"][data-id="${command}"]`) ??
          Promise.reject(new Error(`no ${command}`)),
      );
      expect(option.textContent).toContain(t(`palette-cmd-${command}`));
    }
  });

  it('ac20_b_each_command_creates_a_request_of_its_kind_and_opens_it', async () => {
    await boot();
    for (const [command, kind] of COMMANDS) {
      const before = calls('item_create').length;
      await executeCommand(command);
      await waitFor(() => expect(calls('item_create')).toHaveLength(before + 1));
      expect(calls('item_create').at(-1)).toEqual(expect.objectContaining({ kind: 'Request', index: null, requestKind: kind }));
    }
    await waitFor(() => expect(opened()).toContain(CREATED));
  });
});

describe('Request Kind submenu', () => {
  const ids = KINDS.map((k) => `ctx-request-kind-${k}`);

  it('ac20_c_request_row_offers_the_six_kinds_with_the_current_one_checked', async () => {
    await boot();
    const { menu } = await openMenu(await row(COUNTRIES));
    const sub = submenuWith(menu.items, ids);
    const checked = sub.flatMap((e) => ('id' in e && 'action' in e && e.checked === true ? [e.id] : []));
    expect(checked).toEqual(['ctx-request-kind-graphql']);
  });

  it('ac20_c_choosing_another_kind_edits_the_kind', async () => {
    await boot();
    const { menu } = await openMenu(await row(COUNTRIES));
    await run(submenuWith(menu.items, ids), 'ctx-request-kind-sse');
    await waitFor(() => expect(kindEdits()).toEqual(['sse']));
    expect(calls('request_edit')).toContainEqual(expect.objectContaining({ id: COUNTRIES, edit: { Kind: 'sse' } }));
  });

  it('ac20_c_choosing_the_current_kind_edits_nothing', async () => {
    await boot();
    const { menu } = await openMenu(await row(COUNTRIES));
    await run(submenuWith(menu.items, ids), 'ctx-request-kind-graphql');
    await new Promise((r) => setTimeout(r, 50));
    expect(kindEdits()).toEqual([]);
  });
});
