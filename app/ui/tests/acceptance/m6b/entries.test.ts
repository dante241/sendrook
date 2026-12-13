// M6B entry points of the main window: palette `load-test` / `monitors` and the sidebar `ctx-load-test`
// (AC-08.a-d), the monitor failure card from `monitor://failed` (AC-19.a-c) in the main window and in the
// LoadTest window, and the card in vi (AC-20.d). Default tree of the harness: Users → [Auth → [Đăng nhập,
// Logout, Refresh], List users, Delete]; Admin → [Stats].
//
// | Clause       | Tests |
// | AC-08.a–d    | ac08_* |
// | AC-19.a–c    | ac19_* |
// | AC-20.d      | ac20_d_* |

import { cleanup, fireEvent, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import {
  ID,
  boot,
  bootWorkspace,
  callCount,
  emitEvent,
  errorInfo,
  lastCall,
  menuItem,
  one,
  openMenu,
  row,
  tr,
  userSettings,
  type Json,
} from '../harness';
import { option, openPalette, query, runFromPalette, settle, waitOption } from '../m2/helpers';
import { L, bootLoadTest, callsOf, emit } from './helpers';
import { executeCommand } from '../../../src/lib/commands';
import { notify } from '../../../src/lib/stores/notify';

const LOADTEST = 'loadtest-01HXACCEPTLOADTEST000000001';
const RUN = '01HXACCEPTLT0000000000RUN1';

afterEach(async () => {
  cleanup();
  await settle(30);
});

async function bootMain(patch: Json = {}) {
  await bootWorkspace({
    handlers: {
      window_open_load_test: () => LOADTEST,
      monitor_show_run: () => LOADTEST,
      monitor_mute: () => null,
    },
    ...patch,
  });
  await executeCommand('expand-all');
}

/** `MonitorFailed` of the fixture: `Health check` failed with 500 for the 3rd time. */
function failed(): Json {
  return {
    monitor_id: L.health,
    run_id: RUN,
    name: 'Health check',
    error: errorInfo('monitor.failed', {
      target: 'Auth › Me',
      environment: 'Production',
      cause: '500',
      streak: '3',
      has_environment: 'yes',
      failed_tests: '1',
    }),
  };
}

const DETAIL = {
  target: 'Auth › Me',
  environment: 'Production',
  cause: '500',
  streak: '3',
  has_environment: 'yes',
  failed_tests: '1',
};

async function card(): Promise<HTMLElement> {
  return waitFor(() => {
    const c = Array.from(document.querySelectorAll<HTMLElement>('[data-testid="error-card"]')).find(
      (e) => e.dataset.code === 'monitor.failed',
    );
    if (!c) throw new Error('no monitor.failed card');
    return c;
  });
}

const open = (target: Json, section: 'load' | 'monitors') => ({
  open: { target, section, monitor_id: null, run_id: null },
});

describe('palette and sidebar entries', () => {
  it('ac08_a_palette_lists_both_commands_without_shortcut', async () => {
    await bootMain();
    await openPalette();
    await query('>');
    const loadTest = await waitOption('load-test');
    const monitors = await waitOption('monitors');
    expect(loadTest.textContent).toContain('Load Test…');
    expect(monitors.textContent).toContain('Monitors…');
    expect(loadTest.querySelector('.keys')).toBeNull();
    expect(monitors.querySelector('.keys')).toBeNull();
  });

  it('ac08_b_selected_request_then_load_test_or_monitors', async () => {
    await bootMain();
    await fireEvent.click(await row(ID.list));
    await runFromPalette('load-test');
    await waitFor(() => expect(callCount('window_open_load_test')).toBe(1));
    expect(lastCall('window_open_load_test')).toEqual(open({ kind: 'item', id: ID.list }, 'load'));
    await runFromPalette('monitors');
    await waitFor(() => expect(callCount('window_open_load_test')).toBe(2));
    expect(lastCall('window_open_load_test')).toEqual(open({ kind: 'item', id: ID.list }, 'monitors'));
  });

  it('ac08_c_nothing_selected_then_first_collection_and_empty_workspace_disabled', async () => {
    await bootMain();
    await runFromPalette('load-test');
    await waitFor(() => expect(callCount('window_open_load_test')).toBe(1));
    expect(lastCall('window_open_load_test').open.target).toEqual({
      kind: 'item',
      id: ID.users,
    });
    cleanup();

    await boot({
      handlers: {
        workspace_tree: () => ({
          root: '/w',
          name: 'Demo WS',
          read_only: false,
          nodes: [],
        }),
        window_open_load_test: () => LOADTEST,
      },
    });
    await waitFor(() => expect(callCount('workspace_tree')).toBeGreaterThan(0));
    await settle(100);
    await openPalette();
    await query('Load Test');
    const entry = await waitOption('load-test');
    expect(entry.getAttribute('aria-disabled')).toBe('true');
    expect(option('monitors') === undefined || option('monitors')!.getAttribute('aria-disabled') === 'true').toBe(true);
    await executeCommand('load-test');
    await executeCommand('monitors');
    await settle(50);
    expect(callCount('window_open_load_test')).toBe(0);
  });

  it('ac08_d_context_menu_on_request_folder_and_collection', async () => {
    await bootMain();
    for (const id of [ID.list, ID.auth, ID.users]) {
      const { menu } = await openMenu(await row(id));
      await menuItem(menu, 'ctx-load-test').action();
      await waitFor(() =>
        expect(lastCall('window_open_load_test')?.open?.target).toEqual({
          kind: 'item',
          id,
        }),
      );
    }
  });
});

describe('monitor failure card', () => {
  it('ac19_a_card_title_and_translated_body', async () => {
    await bootMain();
    await emitEvent('monitor://failed', failed());
    const c = await card();
    expect(c.textContent).toContain('Monitor failed: Health check');
    expect(c.textContent).toContain(tr('en', 'monitor-failed', DETAIL));
  });

  it('ac19_b_show_run_and_mute_buttons_call_ipc_and_close', async () => {
    await bootMain();
    await emitEvent('monitor://failed', failed());
    let c = await card();
    const show = one('error-card-action', c)!;
    expect(show.textContent?.trim()).toBe(tr('en', 'monitor-card-show-run'));
    await fireEvent.click(show);
    await waitFor(() => expect(callCount('monitor_show_run')).toBe(1));
    const args = lastCall('monitor_show_run');
    expect([args.monitorId ?? args.monitor_id, args.runId ?? args.run_id]).toEqual([L.health, RUN]);
    await waitFor(() => expect(document.querySelector('[data-code="monitor.failed"]')).toBeNull());

    await emitEvent('monitor://failed', failed());
    c = await card();
    const mute = one('error-card-secondary', c)!;
    expect(mute.textContent?.trim()).toBe(tr('en', 'monitor-card-mute'));
    await fireEvent.click(mute);
    await waitFor(() => expect(callCount('monitor_mute')).toBe(1));
    expect(lastCall('monitor_mute').id).toBe(L.health);
    await waitFor(() => expect(document.querySelector('[data-code="monitor.failed"]')).toBeNull());
  });

  it('ac19_c_cards_without_secondary_are_unchanged', async () => {
    await bootMain();
    notify.error(errorInfo('env.not_found', { name: 'Nope' }));
    const c = await waitFor(() => {
      const e = document.querySelector<HTMLElement>('[data-code="env.not_found"]');
      if (!e) throw new Error('no card');
      return e;
    });
    expect(one('error-card-secondary', c)).toBeNull();
    expect(one('error-card-action', c)).toBeNull();
    expect(one('error-card-details', c)).toBeTruthy();
    expect(one('error-card-close', c)).toBeTruthy();
  });

  it('ac19_a_loadtest_window_shows_the_card_too', async () => {
    await bootLoadTest();
    await emit('monitor://failed', failed());
    const c = await card();
    expect(c.textContent).toContain('Monitor failed: Health check');
    await fireEvent.click(one('error-card-action', c)!);
    await waitFor(async () => expect(await callsOf('monitor_show_run')).toHaveLength(1));
  });

  it('ac20_d_card_title_in_vi', async () => {
    await bootMain({ settings: userSettings({ language: 'vi' }) });
    await emitEvent('monitor://failed', failed());
    const c = await card();
    const vi = tr('vi', 'monitor-card-title', { name: 'Health check' });
    expect(vi).not.toBe(tr('en', 'monitor-card-title', { name: 'Health check' }));
    expect(c.textContent).toContain(vi);
  });
});
