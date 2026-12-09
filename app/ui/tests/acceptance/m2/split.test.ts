// Two requests side by side: opening beside from the tab menu, the sidebar and
// the command; per-pane focus routing of shortcuts; the request splitter; and
// the split restored from the window's local state.

import { fireEvent, waitFor } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import { executeCommand } from '../../../src/lib/commands';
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
  tabs,
  tabRequestId,
  treeOf,
  typeInto,
  userSettings,
  type Json,
} from '../harness';
import { drag, fakeRect, find, settle } from './helpers';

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

/** List users in the primary pane, Đăng nhập beside it. */
async function splitLoginBesideList(patch: Json = {}) {
  const booted = await bootWorkspace(patch);
  await openRequest(ID.login, true);
  await openRequest(ID.list, true);
  await contextMenu(tabOf(ID.login), 'tab-open-beside');
  await waitFor(() => expect(panes()).toHaveLength(2));
  return booted;
}

describe('opening a request beside another', () => {
  it('the tab menu, the sidebar menu and the command each give a labelled second pane', async () => {
    await splitLoginBesideList();
    expect(pane('primary').getAttribute('aria-label')).toContain('List users');
    expect(pane('secondary').getAttribute('aria-label')).toContain('Đăng nhập');

    await bootWorkspace();
    await openRequest(ID.list, true);
    await contextMenu(await row(ID.stats), 'ctx-open-beside');
    await waitFor(() => expect(panes()).toHaveLength(2));
    expect(pane('secondary').getAttribute('aria-label')).toContain('Stats');

    await bootWorkspace();
    await openRequest(ID.stats, true);
    await openRequest(ID.list, true);
    await executeCommand('open-beside');
    await waitFor(() => expect(panes()).toHaveLength(2));
    expect(panes().map((p) => p.dataset.pane).sort()).toEqual(['primary', 'secondary']);
    for (const p of panes()) expect(p.getAttribute('aria-label')).toMatch(/Stats|List users/);
  });

  it('shortcuts act on the focused pane only', async () => {
    await splitLoginBesideList();
    const url = (await find('url-input', pane('secondary'))) as HTMLInputElement;
    url.focus();
    await fireEvent.focusIn(url);
    await waitFor(() => expect(pane('secondary').hasAttribute('data-focused')).toBe(true));
    expect(pane('primary').getAttribute('data-focused') ?? 'false').toBe('false');

    press('Enter', { mod: true, code: 'Enter' }, url);
    await waitFor(() => expect(callCount('request_send')).toBe(1));
    expect(lastCall('request_send').id).toBe(ID.login);

    const method = one('method-select', pane('secondary'))!;
    method.focus();
    await fireEvent.focusIn(method);
    press('l', { mod: true, code: 'KeyL' });
    await waitFor(() => expect(document.activeElement).toBe(one('url-input', pane('secondary'))));

    await typeInto(one('url-input', pane('secondary'))!, 'https://api.x/login2');
    press('s', { mod: true, code: 'KeyS' });
    await waitFor(() => expect(callCount('request_save')).toBe(1));
    expect(lastCall('request_save').id).toBe(ID.login);
  });

  it('opening beside a request already shown focuses its pane instead of a second editor', async () => {
    await splitLoginBesideList();
    await contextMenu(await row(ID.login), 'ctx-open-beside');
    await settle();
    expect(panes()).toHaveLength(2);
    expect(panes().filter((p) => p.dataset.requestId === ID.login)).toHaveLength(1);
    await waitFor(() => expect(panes().find((p) => p.dataset.requestId === ID.login)!.hasAttribute('data-focused')).toBe(true));
  });
});

describe('the request splitter', () => {
  it('is a separator whose keyboard and pointer changes are saved once on release', async () => {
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
    expect(Number(split.getAttribute('aria-valuenow'))).toBeGreaterThan(home);
    await fireEvent.keyUp(split, { key: 'End' });
    await waitFor(() => expect(callCount('settings_set')).toBe(saves + 1));
    const saved = lastCall('settings_set').settings.layout;
    expect(saved.request_split_ratio).not.toBe(0.5);
    expect(saved.split_ratio).toBe(0.5);

    for (const p of panes()) fakeRect(p);
    fakeRect(split.parentElement!);
    await drag(split, [400, 350, 300]);
    await waitFor(() => expect(callCount('settings_set')).toBe(saves + 2));
    expect(lastCall('settings_set').settings.layout.split_ratio).toBe(0.5);
  });

  it('the editor/response splitter keeps its separator semantics', async () => {
    await bootWorkspace();
    await openRequest(ID.list, true);
    const splitter = await find('splitter');
    expect(splitter.getAttribute('role')).toBe('separator');
    for (const attr of ['aria-valuenow', 'aria-valuemin', 'aria-valuemax']) expect(splitter.getAttribute(attr)).not.toBeNull();
    const before = Number(splitter.getAttribute('aria-valuenow'));
    splitter.focus();
    await fireEvent.keyDown(splitter, { key: 'ArrowRight' });
    await fireEvent.keyDown(splitter, { key: 'ArrowDown' });
    const moved = Number(splitter.getAttribute('aria-valuenow'));
    await fireEvent.keyDown(splitter, { key: 'Home' });
    const home = Number(splitter.getAttribute('aria-valuenow'));
    await fireEvent.keyDown(splitter, { key: 'End' });
    const end = Number(splitter.getAttribute('aria-valuenow'));
    expect(moved).not.toBe(before);
    expect(end).toBeGreaterThan(home);
  });
});

describe('closing and restoring the split', () => {
  it('closing the secondary tab leaves one focused pane; a request deleted on disk closes its pane', async () => {
    await splitLoginBesideList();
    const secondaryUrl = one('url-input', pane('secondary'))!;
    secondaryUrl.focus();
    await fireEvent.focusIn(secondaryUrl);
    press('w', { mod: true, code: 'KeyW' });
    await waitFor(() => expect(panes()).toHaveLength(1));
    await waitFor(() => expect(panes()[0].contains(document.activeElement)).toBe(true));

    const booted = await splitLoginBesideList();
    const requests = defaultRequests();
    delete requests[ID.login];
    booted.world.requests = requests;
    await emitEvent('workspace://changed', { tree: treeOf(requests), changed: [], removed: [ID.login], conflicts: [] });
    await waitFor(() => expect(panes()).toHaveLength(1));
    expect(panes()[0].dataset.requestId).toBe(ID.list);
  });

  it('switching workspace turns the split off', async () => {
    await splitLoginBesideList({ settings: userSettings({ recent_workspaces: ['/w', '/other'] }) });
    const opens = callCount('workspace_open');
    await fireEvent.click(await reveal('ws-button'));
    await reveal('ws-recent-item');
    const other = byTestId('ws-recent-item').find((e) => e.dataset.path === '/other')!;
    await fireEvent.click(other);
    await waitFor(() => expect(callCount('workspace_open')).toBeGreaterThan(opens));
    await waitFor(() => expect(panes().length).toBeLessThanOrEqual(1));
  });

  it('the secondary tab and focused pane are saved per window and restored on reopen', async () => {
    await splitLoginBesideList();
    one('url-input', pane('secondary'))!.focus();
    await fireEvent.focusIn(one('url-input', pane('secondary'))!);
    await waitFor(() => {
      const state = lastCall('workspace_local_set')?.state;
      expect(state?.secondary_tab).toBeTruthy();
      expect(state?.focused_pane).toBe('secondary');
    });
    const state = lastCall('workspace_local_set').state;
    const secondary = state.tabs.find((t: Json) => t.tab_id === state.secondary_tab);
    expect(secondary.request_id).toBe(ID.login);

    await bootWorkspace({ local: state });
    await waitFor(() => expect(panes()).toHaveLength(2));
    expect(pane('secondary').dataset.requestId).toBe(ID.login);
    expect(pane('secondary').hasAttribute('data-focused')).toBe(true);
  });
});
