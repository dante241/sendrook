// Dragging a tab out of the window detaches it (AC-28.f): the drag starts past the threshold,
// only a drop outside the window detaches, Escape cancels; a tab another window took leaves.

import { cleanup, createEvent, fireEvent, render, waitFor } from '@testing-library/svelte';
import { mockWindows } from '@tauri-apps/api/mocks';
import { get } from 'svelte/store';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { calls, emitEvent, mockCommands, setWindowLabel } from '../../../test/ipc-mock';
import { DETACH_THRESHOLD_PX, bootstrapWindow } from '../../ipc';
import { setMenuBackend } from '../../native-menu';
import { responses } from '../../stores/responses';
import { tabs, type Tab } from '../../stores/tabs';
import TabBar from './TabBar.svelte';

type Json = any;

const REQ = ['01HXDETACHR0000000000000R1', '01HXDETACHR0000000000000R2', '01HXDETACHR0000000000000R3'];
const TAB = ['tab-1', 'tab-2', 'tab-3'];

function arg(a: Json, snake: string): Json {
  const camel = snake.replace(/_([a-z])/g, (_, c: string) => c.toUpperCase());
  return a?.[snake] ?? a?.[camel];
}

function count(cmd: string): number {
  return calls(cmd as never).length;
}

function tab(i: number): Tab {
  return {
    id: TAB[i],
    requestId: REQ[i],
    preview: false,
    pinned: false,
    dirty: false,
    revision: 0,
  } as Tab;
}

function tabEl(i: number): HTMLElement {
  const el = document.querySelectorAll<HTMLElement>('[data-testid="tab"]')[i];
  expect(el, `tab ${i}`).toBeDefined();
  return el;
}

function ids(): string[] {
  return get(tabs).items.map((t) => t.id);
}

async function settle(ms = 30) {
  await new Promise((r) => setTimeout(r, ms));
}

/** A point beyond the right edge of the window. */
function outside() {
  return { clientX: window.innerWidth + 200, clientY: 10 };
}

function boot() {
  tabs.restore([tab(0), tab(1), tab(2)], TAB[0]);
  render(TabBar, { props: { onopenbeside: () => {} } });
}

beforeEach(() => {
  mockCommands({
    window_bootstrap: () => ({
      label: 'main',
      window_key: 'main',
      workspace: null,
      tabs: [],
      active_tab: null,
      secondary_tab: null,
      settings: { settings: {}, revision: 0 },
    }),
    window_detach: () => ({
      label: 'workspace-01HXDETACHW0000000000000W1',
      transfer_id: '01HXDETACHT0000000000000T1',
    }),
    window_ready: () => null,
    response_close: () => null,
    request_send: () => null,
  } as never);
  mockWindows('main');
  setWindowLabel('main');
  setMenuBackend(async () => {});
});

afterEach(() => {
  cleanup();
  setMenuBackend(null);
  tabs.restore([], null);
  responses.reset();
});

describe('dragging a tab out (AC-28.f)', () => {
  it('ac28_f_a_drag_past_the_threshold_dropped_outside_the_window_detaches_the_tab', async () => {
    boot();
    const el = tabEl(1);
    await fireEvent.pointerDown(el, {
      clientX: 10,
      clientY: 10,
      pointerId: 1,
      button: 0,
      buttons: 1,
    });
    await fireEvent.pointerMove(el, {
      clientX: 10 + DETACH_THRESHOLD_PX + 5,
      clientY: 10,
      pointerId: 1,
      buttons: 1,
    });
    await fireEvent.pointerMove(el, { ...outside(), pointerId: 1, buttons: 1 });
    await fireEvent.pointerUp(el, { ...outside(), pointerId: 1, button: 0 });

    await waitFor(() => expect(count('window_detach')).toBe(1));
    expect(arg(calls('window_detach')[0], 'tab_id')).toBe(TAB[1]);
  });

  it('ac28_f_a_drop_inside_the_window_does_not_detach', async () => {
    boot();
    const el = tabEl(1);
    await fireEvent.pointerDown(el, {
      clientX: 10,
      clientY: 10,
      pointerId: 1,
      button: 0,
      buttons: 1,
    });
    await fireEvent.pointerMove(el, {
      clientX: 300,
      clientY: 200,
      pointerId: 1,
      buttons: 1,
    });
    await fireEvent.pointerUp(el, {
      clientX: 300,
      clientY: 200,
      pointerId: 1,
      button: 0,
    });
    await settle();
    expect(count('window_detach')).toBe(0);
    expect(ids()).toEqual(TAB);
  });

  it('ac28_f_a_press_released_outside_without_passing_the_threshold_does_not_detach', async () => {
    boot();
    const el = tabEl(1);
    const near = window.innerWidth - 5;
    await fireEvent.pointerDown(el, {
      clientX: near,
      clientY: 10,
      pointerId: 1,
      button: 0,
      buttons: 1,
    });
    await fireEvent.pointerMove(el, {
      clientX: near + DETACH_THRESHOLD_PX - 10,
      clientY: 10,
      pointerId: 1,
      buttons: 1,
    });
    await fireEvent.pointerUp(el, {
      clientX: near + DETACH_THRESHOLD_PX - 10,
      clientY: 10,
      pointerId: 1,
      button: 0,
    });
    await settle();
    expect(count('window_detach')).toBe(0);
    expect(ids()).toEqual(TAB);
  });

  it('ac28_f_escape_while_dragging_sends_no_command_and_keeps_the_tab_in_place', async () => {
    boot();
    const el = tabEl(1);
    await fireEvent.pointerDown(el, {
      clientX: 10,
      clientY: 10,
      pointerId: 1,
      button: 0,
      buttons: 1,
    });
    await fireEvent.pointerMove(el, {
      clientX: 10 + DETACH_THRESHOLD_PX + 5,
      clientY: 10,
      pointerId: 1,
      buttons: 1,
    });
    await fireEvent.pointerMove(el, { ...outside(), pointerId: 1, buttons: 1 });
    await fireEvent.keyDown(document.activeElement ?? document.body, {
      key: 'Escape',
      bubbles: true,
    });
    await fireEvent.pointerUp(el, { ...outside(), pointerId: 1, button: 0 });
    await settle();
    expect(count('window_detach')).toBe(0);
    expect(ids()).toEqual(TAB);
    expect(get(tabs).items.map((t) => t.requestId)).toEqual(REQ);
  });

  /** The native drag of tab `i`: started, then ended at `end` with nothing taking the drop. */
  async function nativeDrag(i: number, end: { clientX: number; clientY: number }, beforeEnd?: () => Promise<unknown>) {
    const dataTransfer = { setData: () => {}, effectAllowed: 'all', dropEffect: 'none' };
    const el = tabEl(i);
    await fireEvent.dragStart(el, { dataTransfer });
    await beforeEnd?.();
    // jsdom has no DragEvent: the end point is set on the generic event by hand.
    const ended = createEvent.dragEnd(el, { dataTransfer });
    Object.defineProperties(ended, { clientX: { value: end.clientX }, clientY: { value: end.clientY } });
    await fireEvent(el, ended);
    await settle();
  }

  it('ac28_f_a_native_drag_ended_outside_the_window_detaches_the_tab', async () => {
    boot();
    await nativeDrag(1, outside());
    await waitFor(() => expect(count('window_detach')).toBe(1));
    expect(arg(calls('window_detach')[0], 'tab_id')).toBe(TAB[1]);
  });

  it('ac28_f_escape_during_a_native_drag_sends_no_command_and_keeps_the_tab_in_place', async () => {
    boot();
    await nativeDrag(1, outside(), () => fireEvent.keyDown(window, { key: 'Escape' }));
    expect(count('window_detach')).toBe(0);
    expect(ids()).toEqual(TAB);
  });
});

describe('a tab taken by another window', () => {
  it('leaves the bar on window://detached without closing its response', async () => {
    boot();
    await bootstrapWindow();
    await emitEvent('window://detached', { tab_id: TAB[1] }, 'main');
    await waitFor(() =>
      expect([...document.querySelectorAll<HTMLElement>('[data-testid="tab"]')].map((el) => el.dataset.id)).toEqual([
        TAB[0],
        TAB[2],
      ]),
    );
    expect(count('response_close')).toBe(0);
  });
});
