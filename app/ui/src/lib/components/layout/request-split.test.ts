// Two request panes side by side in the mounted App: opening beside from the tab menu, the sidebar
// and the command; shortcuts routed to the focused pane; the request splitter and its saved ratio;
// closing a pane and turning the split off on a workspace switch.

import { fireEvent, waitFor } from '@testing-library/svelte';
import { get } from 'svelte/store';
import { describe, expect, it } from 'vitest';
import {
  ID,
  bootWorkspace,
  byTestId,
  callCount,
  contextMenu,
  defaultRequests,
  emitEvent,
  lastCall,
  one,
  openRequest,
  press,
  reveal,
  row,
  tabRequestId,
  tabs,
  treeOf,
  typeInto,
  userSettings,
  type Json,
} from '../../../../tests/acceptance/harness';
import { drag, fakeRect, find, settle } from '../../../../tests/acceptance/m2/helpers';
import { executeCommand } from '../../commands';
import { layout } from '../../stores/layout';

function panes(): HTMLElement[] {
  return byTestId('request-pane');
}

function pane(which: 'primary' | 'secondary'): HTMLElement {
  const el = panes().find((p) => p.dataset.pane === which);
  if (!el) throw new Error(`no ${which} pane`);
  return el;
}

function tabOf(requestId: string): HTMLElement {
  const el = tabs().find((t) => tabRequestId(t) === requestId);
  if (!el) throw new Error(`no tab for ${requestId}`);
  return el;
}

function focused(el: HTMLElement): boolean {
  const v = el.getAttribute('data-focused');
  return v !== null && v !== 'false';
}

async function focusIn(el: HTMLElement) {
  el.focus();
  await fireEvent.focusIn(el);
}

/** List users in the primary pane, Đăng nhập beside it (through the tab menu). */
async function splitLoginBesideList(patch: Json = {}) {
  const booted = await bootWorkspace(patch);
  await openRequest(ID.login, true);
  await openRequest(ID.list, true);
  await contextMenu(tabOf(ID.login), 'tab-open-beside');
  await waitFor(() => expect(panes()).toHaveLength(2));
  return booted;
}

describe('opening beside', () => {
  it('ac10_a the tab menu gives a primary and a secondary pane labelled with their request names and ids', async () => {
    await splitLoginBesideList();
    expect(pane('primary').getAttribute('aria-label')).toContain('List users');
    expect(pane('secondary').getAttribute('aria-label')).toContain('Đăng nhập');
    expect(pane('primary').dataset.requestId).toBe(ID.list);
    expect(pane('secondary').dataset.requestId).toBe(ID.login);
  });

  it('ac10_a the sidebar menu opens a request beside the shown one', async () => {
    await bootWorkspace();
    await openRequest(ID.list, true);
    await contextMenu(await row(ID.stats), 'ctx-open-beside');
    await waitFor(() => expect(panes()).toHaveLength(2));
    expect(pane('secondary').getAttribute('aria-label')).toContain('Stats');
    expect(pane('secondary').dataset.requestId).toBe(ID.stats);
  });

  it('ac10_a the open-beside command gives exactly two labelled panes', async () => {
    await bootWorkspace();
    await openRequest(ID.stats, true);
    await openRequest(ID.list, true);
    await executeCommand('open-beside');
    await waitFor(() => expect(panes()).toHaveLength(2));
    expect(panes().map((p) => p.dataset.pane).sort()).toEqual(['primary', 'secondary']);
    for (const p of panes()) expect(p.getAttribute('aria-label')).toMatch(/Stats|List users/);
  });

  it('ac10_c opening beside a request already shown focuses its pane, keeping one editor for it', async () => {
    await splitLoginBesideList();
    await focusIn(one('url-input', pane('primary'))!);
    await contextMenu(await row(ID.login), 'ctx-open-beside');
    await settle();
    expect(panes()).toHaveLength(2);
    const login = panes().filter((p) => p.dataset.requestId === ID.login);
    expect(login).toHaveLength(1);
    await waitFor(() => expect(focused(login[0])).toBe(true));
    expect(focused(pane('primary'))).toBe(false);
  });
});

describe('the focused pane routes shortcuts', () => {
  it('ac10_b focus in the secondary pane moves data-focused there and Mod+Enter / Mod+L / Mod+S act on it', async () => {
    await splitLoginBesideList();
    const url = (await find('url-input', pane('secondary'))) as HTMLInputElement;
    await focusIn(url);
    await waitFor(() => expect(focused(pane('secondary'))).toBe(true));
    expect(focused(pane('primary'))).toBe(false);

    press('Enter', { mod: true, code: 'Enter' }, url);
    await waitFor(() => expect(callCount('request_send')).toBe(1));
    expect(lastCall('request_send').id).toBe(ID.login);

    await focusIn(one('method-select', pane('secondary'))!);
    press('l', { mod: true, code: 'KeyL' });
    await waitFor(() => expect(document.activeElement).toBe(one('url-input', pane('secondary'))));

    await typeInto(one('url-input', pane('secondary'))!, 'https://api.x/login2');
    press('s', { mod: true, code: 'KeyS' });
    await waitFor(() => expect(callCount('request_save')).toBe(1));
    expect(lastCall('request_save').id).toBe(ID.login);
  });

  it('ac10_b focus back in the primary pane routes Mod+S to the primary request', async () => {
    await splitLoginBesideList();
    await focusIn(one('url-input', pane('secondary'))!);
    await waitFor(() => expect(focused(pane('secondary'))).toBe(true));
    const url = one('url-input', pane('primary'))!;
    await focusIn(url);
    await waitFor(() => expect(focused(pane('primary'))).toBe(true));
    await typeInto(url, 'https://api.x/users2');
    press('s', { mod: true, code: 'KeyS' }, url);
    await waitFor(() => expect(callCount('request_save')).toBe(1));
    expect(lastCall('request_save').id).toBe(ID.list);
  });
});

describe('the request splitter', () => {
  it('ac10_d is a separator; arrows, Home and End change aria-valuenow and the release saves once', async () => {
    await splitLoginBesideList();
    const split = await find('request-split');
    expect(split.getAttribute('role')).toBe('separator');
    const start = Number(split.getAttribute('aria-valuenow'));
    const saves = callCount('settings_set');

    split.focus();
    for (let i = 0; i < 3; i++) await fireEvent.keyDown(split, { key: 'ArrowRight' });
    const right = Number(split.getAttribute('aria-valuenow'));
    expect(right).toBeGreaterThan(start);
    await fireEvent.keyDown(split, { key: 'ArrowLeft' });
    expect(Number(split.getAttribute('aria-valuenow'))).toBeLessThan(right);
    await fireEvent.keyDown(split, { key: 'Home' });
    const home = Number(split.getAttribute('aria-valuenow'));
    await fireEvent.keyDown(split, { key: 'End' });
    const end = Number(split.getAttribute('aria-valuenow'));
    expect(end).toBeGreaterThan(home);
    await fireEvent.keyUp(split, { key: 'End' });
    await waitFor(() => expect(callCount('settings_set')).toBe(saves + 1));
    await settle();
    expect(callCount('settings_set')).toBe(saves + 1);
    expect(lastCall('settings_set').settings.layout.request_split_ratio).not.toBeNull();
    expect(lastCall('settings_set').settings.layout.request_split_ratio).not.toBe(0.5);
  });

  it('ac10_d a pointer drag saves the ratio once on release, not on every move', async () => {
    await splitLoginBesideList();
    const split = await find('request-split');
    const saves = callCount('settings_set');
    for (const p of panes()) fakeRect(p);
    fakeRect(split.parentElement!);
    await drag(split, [400, 350, 300]);
    await waitFor(() => expect(callCount('settings_set')).toBe(saves + 1));
    await settle();
    expect(callCount('settings_set')).toBe(saves + 1);
    const ratio = lastCall('settings_set').settings.layout.request_split_ratio;
    expect(typeof ratio).toBe('number');
    expect(ratio).not.toBe(0.5);
  });

  it('ac10_f moving the request splitter leaves layout.split_ratio alone', async () => {
    await splitLoginBesideList();
    const split = await find('request-split');
    split.focus();
    await fireEvent.keyDown(split, { key: 'ArrowRight' });
    await fireEvent.keyUp(split, { key: 'ArrowRight' });
    for (const p of panes()) fakeRect(p);
    fakeRect(split.parentElement!);
    await drag(split, [300]);
    await waitFor(() => expect(lastCall('settings_set')?.settings.layout.request_split_ratio).toBeTypeOf('number'));
    expect(lastCall('settings_set').settings.layout.split_ratio).toBe(0.5);
  });

  it('ac10_d the layout store exposes the request split ratio and saves it once per setRequestSplit', async () => {
    await bootWorkspace();
    const saves = callCount('settings_set');
    await layout.setRequestSplit(0.3);
    await settle();
    expect(callCount('settings_set')).toBe(saves + 1);
    expect(lastCall('settings_set').settings.layout.request_split_ratio).toBe(0.3);
    expect(lastCall('settings_set').settings.layout.split_ratio).toBe(0.5);
    await waitFor(() => expect(get(layout.requestSplitRatio)).toBe(0.3));
  });
});

describe('closing panes and the split', () => {
  it('ac10_e closing the secondary tab leaves one pane holding the focus', async () => {
    await splitLoginBesideList();
    await focusIn(one('url-input', pane('secondary'))!);
    press('w', { mod: true, code: 'KeyW' });
    await waitFor(() => expect(panes()).toHaveLength(1));
    expect(panes()[0].dataset.requestId).toBe(ID.list);
    await waitFor(() => expect(panes()[0].contains(document.activeElement)).toBe(true));
  });

  it('ac10_e a request deleted on disk closes its pane', async () => {
    const booted = await splitLoginBesideList();
    const requests = defaultRequests();
    delete requests[ID.login];
    booted.world.requests = requests;
    await emitEvent('workspace://changed', { tree: treeOf(requests), changed: [], removed: [ID.login], conflicts: [] });
    await waitFor(() => expect(panes()).toHaveLength(1));
    expect(panes()[0].dataset.requestId).toBe(ID.list);
  });

  it('ac10_g switching workspace turns the split off', async () => {
    await splitLoginBesideList({ settings: userSettings({ recent_workspaces: ['/w', '/other'] }) });
    const opens = callCount('workspace_open');
    await fireEvent.click(await reveal('ws-button'));
    await reveal('ws-recent-item');
    const other = byTestId('ws-recent-item').find((e) => e.dataset.path === '/other')!;
    await fireEvent.click(other);
    await waitFor(() => expect(callCount('workspace_open')).toBeGreaterThan(opens));
    await waitFor(() => expect(panes().length).toBeLessThanOrEqual(1));
    expect(one('request-split')).toBeNull();
  });
});
