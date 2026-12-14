// The Socket.IO request kind in the UI: its badge and tooltip, creating one (sidebar `+`, right-click
// New Request, palette), switching a request to it (Request Kind pop-ups) and the editor its pane loads.
//
// Clause → test:
//   AC-03.f create Socket.IO        ac03_f_*
//   AC-03.g kind look, Request Kind ac03_g_*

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

const id = (s: string) => `01HXSIOK${s}`.padEnd(26, '0');
const REALTIME = id('C1');
const CHAT = id('R1');
const PING = id('R2');
const COUNTRIES = id('R3');
/** The id `item_create` returns for a new Socket.IO request. */
const CREATED = id('R8');

function requests(): Record<string, Json> {
  return {
    [CHAT]: request(CHAT, 'Chat', 'GET', 'https://chat.test', { kind: 'socketio', socketio: { path: '/rt/' } }),
    [PING]: request(PING, 'Ping', 'GET', 'https://api.test/ping'),
    [COUNTRIES]: request(COUNTRIES, 'Countries', 'POST', '{{countriesApi}}/graphql', {
      kind: 'graphql',
      body: { type: 'graphql', query: 'query Countries { continent { name } }' },
    }),
    [CREATED]: request(CREATED, 'New Socket.IO Request', 'GET', '', { kind: 'socketio', socketio: {} }),
  };
}

function leaf(r: Json): Json {
  return { id: r.id, kind: 'Request', name: r.name, method: r.method, url: r.url, request_kind: r.kind ?? 'http', children: [] };
}

function treeWith(extra: Json[] = []): Json {
  const reqs = requests();
  return {
    root: '/w',
    name: 'sio-api',
    read_only: false,
    nodes: [
      {
        id: REALTIME,
        kind: 'Collection',
        name: 'Realtime',
        method: null,
        url: null,
        request_kind: null,
        children: [CHAT, PING, COUNTRIES].map((k) => leaf(reqs[k])).concat(extra),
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
      item_create: () => {
        created.push(leaf(requests()[CREATED]));
        tree = treeWith(created);
        return [CREATED, tree];
      },
    },
  });
  await executeCommand('expand-all');
  await row(CHAT);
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

const activeRequest = () => {
  const state = get(tabs);
  return state.items.find((tab) => tab.id === state.active)?.requestId;
};

const createdKinds = () => (calls('item_create') as Json[]).map((a) => a.requestKind);

function kindEdits(): Json[] {
  return (calls('request_edit') as Json[]).filter((a) => a.edit && 'Kind' in a.edit);
}

const optionLabels = (select: HTMLSelectElement) => Array.from(select.options).map((o) => o.textContent?.trim() ?? '');

/** The pop-up in the request pane that offers the Socket.IO kind (by its `request-kind-socketio` label). */
function kindPopup(): Promise<HTMLSelectElement> {
  return waitFor(
    () => {
      const selects = Array.from(document.querySelectorAll<HTMLSelectElement>('[data-testid="request-pane"] select'));
      return (
        selects.find((s) => optionLabels(s).includes(t('request-kind-socketio'))) ??
        Promise.reject(new Error('no kind pop-up offers Socket.IO'))
      );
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

/** Waits until the realtime editor shows inside the request pane. */
async function realtimeEditor(): Promise<HTMLElement> {
  const editor = await waitFor(
    () => document.querySelector<HTMLElement>('[data-testid="realtime-editor"]') ?? Promise.reject(new Error('no realtime-editor')),
    { timeout: 3000 },
  );
  expect(editor.closest('[data-testid="request-pane"]')).not.toBeNull();
  return editor;
}

beforeEach(() => setLang('en'));
afterEach(() => {
  cleanup();
  setLang('en');
});

describe('kind look and badge', () => {
  it('ac03_g_kind_look_draws_socketio_as_m_stream_sio', () => {
    expect(kindLook('socketio', 'GET')).toEqual({ cls: 'm-stream', short: 'SIO' });
  });

  it('ac03_g_sidebar_badge_carries_the_socketio_tooltip', async () => {
    await boot();
    const badge = (await row(CHAT)).querySelector<HTMLElement>('.m-stream');
    expect(badge?.textContent?.trim()).toBe('SIO');
    expect(badge?.title).toBe(t('request-kind-socketio'));
  });
});

describe('creating a Socket.IO request', () => {
  it('ac03_f_plus_menu_offers_socketio_and_creates_and_opens_it', async () => {
    await boot();
    await fireEvent.click(await row(REALTIME));
    const before = menus.length;
    await fireEvent.click(document.querySelector<HTMLElement>('[data-testid="sidebar-new-request"]')!);
    await waitFor(() => expect(menus.length).toBe(before + 1));
    const item = entry(menus[menus.length - 1].items, (e) => e.id === 'new-menu-request-socketio');
    expect(item.label).toBe(t('new-menu-request-socketio'));
    await item.action();
    await waitFor(() => expect(createdKinds().at(-1)).toBe('socketio'));
    expect(calls('item_create').at(-1)).toEqual(expect.objectContaining({ parent: { Collection: REALTIME }, kind: 'Request' }));
    await waitFor(() => expect(activeRequest()).toBe(CREATED));
    await realtimeEditor();
  });

  it('ac03_f_right_click_new_request_offers_socketio', async () => {
    await boot();
    const { menu } = await openMenu(await row(REALTIME));
    const item = entry(menu.items, (e) => e.id.endsWith('-socketio') && e.label === t('new-menu-request-socketio'));
    await item.action();
    await waitFor(() => expect(createdKinds().at(-1)).toBe('socketio'));
    expect(calls('item_create').at(-1)).toEqual(expect.objectContaining({ parent: { Collection: REALTIME }, kind: 'Request' }));
  });

  it('ac03_f_palette_lists_and_runs_new_request_socketio', async () => {
    expect(COMMAND_IDS).toContain('new-request-socketio');
    await boot();
    await executeCommand('palette');
    const input = await waitFor(
      () => document.querySelector<HTMLInputElement>('[data-testid="palette-input"]') ?? Promise.reject(new Error('no palette')),
    );
    await fireEvent.input(input, { target: { value: 'new' } });
    const option = await waitFor(
      () =>
        document.querySelector<HTMLElement>('[data-testid="palette-row"][data-id="new-request-socketio"]') ??
        Promise.reject(new Error('no new-request-socketio')),
    );
    expect(option.textContent).toContain(t('palette-cmd-new-request-socketio'));
    await fireEvent.keyDown(input, { key: 'Escape' });

    await executeCommand('new-request-socketio');
    await waitFor(() => expect(calls('item_create')).toHaveLength(1));
    expect(calls('item_create')[0]).toEqual(expect.objectContaining({ kind: 'Request', requestKind: 'socketio' }));
    await waitFor(() => expect(activeRequest()).toBe(CREATED));
    const tab = await waitFor(
      () => tabEls().find((el) => tabRequestId(el) === CREATED) ?? Promise.reject(new Error('no tab for the new request')),
    );
    expect(tab.querySelector('.m-stream')?.textContent?.trim()).toBe('SIO');
    await realtimeEditor();
  });
});

describe('Request Kind', () => {
  it('ac03_g_sidebar_request_kind_offers_socketio_and_edits_the_kind', async () => {
    await boot();
    const { menu } = await openMenu(await row(PING));
    const sio = entry(menu.items, (e) => e.id === 'ctx-request-kind-socketio');
    expect(sio.label).toBe(t('ctx-request-kind-socketio'));
    await sio.action();
    await waitFor(() => expect(kindEdits()).toEqual([expect.objectContaining({ id: PING, edit: { Kind: 'socketio' } })]));
  });

  it('ac03_g_http_method_popup_offers_socketio_and_edits_the_kind', async () => {
    await boot();
    await openRequest(PING, true);
    const select = await kindPopup();
    await chooseLabel(select, t('request-kind-socketio'));
    await waitFor(() => expect(kindEdits()).toEqual([expect.objectContaining({ id: PING, edit: { Kind: 'socketio' } })]));
  });

  it('ac03_g_graphql_kind_popup_offers_socketio_and_edits_the_kind', async () => {
    await boot();
    await openRequest(COUNTRIES, true);
    const select = await kindPopup();
    await chooseLabel(select, t('request-kind-socketio'));
    await waitFor(() => expect(kindEdits()).toEqual([expect.objectContaining({ id: COUNTRIES, edit: { Kind: 'socketio' } })]));
  });
});

describe('editor by kind', () => {
  it('ac03_f_socketio_request_opens_the_realtime_editor', async () => {
    await boot();
    await openRequest(CHAT, true);
    await realtimeEditor();
    expect(document.querySelector('[data-testid="method-select"]')).toBeNull();
  });
});
