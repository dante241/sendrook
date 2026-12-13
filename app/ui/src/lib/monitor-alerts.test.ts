// A failed monitor in the app: `monitor://failed` leaves one error card titled "Monitor failed:
// <name>" with the translated `monitor.failed` body, Show Run (`monitor_show_run`) and Mute 1 Hour
// (`monitor_mute`), each closing the card; the main window and the load test window both listen.

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import App from '../App.svelte';
import { setLang } from './i18n';
import { startMonitorAlerts } from './monitor-alerts';
import { notify } from './stores/notify';
import ErrorCard from './ui/ErrorCard.svelte';
import { appBackend } from '../test/app-backend';
import { calls, emitEvent, listenerTargets, mockCommands } from '../test/ipc-mock';
import * as fx from './components/monitors/monitors-fixtures';

const FAILED = {
  monitor_id: fx.HEALTH,
  run_id: fx.RUN_FAILED,
  name: 'Health check',
  error: {
    code: 'monitor.failed',
    message: 'engine text',
    detail: { target: 'Auth › Me', environment: 'Production', cause: '500', streak: '3', has_environment: 'yes', failed_tests: '0' },
  },
};

const { text } = fx;
const title = (lang: 'en' | 'vi') => fx.ftlFormat(lang, 'monitors', 'monitor-card-title', { name: 'Health check' });
const q = (id: string, root: ParentNode = document) => root.querySelector<HTMLElement>(`[data-testid="${id}"]`);
const cards = () => Array.from(document.querySelectorAll<HTMLElement>('[data-testid="error-card"][data-code="monitor.failed"]'));
const listening = () => waitFor(() => expect(listenerTargets('monitor://failed').length).toBeGreaterThan(0));

let stop: (() => void) | undefined;

/** Error cards over a mocked backend, alerts started. */
async function start() {
  mockCommands({ monitor_show_run: () => 'loadtest-1', monitor_mute: () => null });
  render(ErrorCard);
  stop = await startMonitorAlerts();
}

/** Delivers the failure of `Health check` and returns its card. */
async function fail(): Promise<HTMLElement> {
  await emitEvent('monitor://failed', FAILED);
  await waitFor(() => expect(cards()).toHaveLength(1));
  return cards()[0];
}

beforeEach(() => {
  notify.clear();
  setLang('en');
});

afterEach(() => {
  stop?.();
  stop = undefined;
  cleanup();
  window.history.replaceState(null, '', '/');
});

describe('monitors strings', () => {
  it('ac20_b_monitors_and_loadtest_keys_exist_in_en_and_vi_without_em_dash', () => {
    for (const file of ['monitors', 'loadtest']) {
      const en = fx.ftlMessages('en', file);
      const vi = fx.ftlMessages('vi', file);
      expect(Object.keys(vi).sort(), file).toEqual(Object.keys(en).sort());
      for (const value of [...Object.values(en), ...Object.values(vi)]) expect(value).not.toContain('\u2014');
    }
    const en = fx.ftlMessages('en', 'monitors');
    for (const id of ['monitor-schedule-every', 'monitor-schedule-short', 'monitor-sheet-drafts-note', 'monitor-card-title']) {
      expect(en[id], id).toBeDefined();
    }
    expect(Object.keys(en).filter((id) => id.startsWith('monitor-col-'))).toHaveLength(6);
  });

  it('ac20_b_m6b_keys_in_other_files_exist_in_en_and_vi_without_em_dash', () => {
    const keys: Record<string, string[]> = {
      palette: ['palette-cmd-load-test', 'palette-cmd-monitors'],
      sidebar: ['sidebar-load-test'],
      menu: ['menu-request-load-test'],
      errors: [
        'load-busy',
        'load-no_report',
        'monitor-schedule_invalid',
        'monitor-failed',
        'saved-name_required',
        'saved-not_found',
        'run_history-not_found',
      ],
    };
    for (const [file, ids] of Object.entries(keys)) {
      for (const lang of ['en', 'vi'] as const) {
        const messages = fx.ftlMessages(lang, file);
        for (const id of ids) {
          expect(messages[id], `${lang}/${file}.ftl ${id}`).toBeDefined();
          expect(messages[id], `${lang}/${file}.ftl ${id}`).not.toContain('\u2014');
        }
      }
    }
  });
});

describe('monitor alerts', () => {
  it('ac19_a_monitor_failed_shows_one_card_titled_with_the_name_and_the_translated_body', async () => {
    await start();
    const card = await fail();
    expect(text(card)).toContain(title('en'));
    for (const part of ['Auth › Me', 'Production', '500', '3']) expect(text(card)).toContain(part);
    expect(text(card)).toContain(fx.ftlFormat('en', 'errors', 'monitor-failed', FAILED.error.detail));
    expect(text(card)).not.toContain('engine text');
    expect(text(q('error-card-code', card))).toBe('monitor.failed');
  });

  it('ac19_b_show_run_calls_monitor_show_run_and_closes_the_card', async () => {
    await start();
    const card = await fail();
    const action = q('error-card-action', card)!;
    expect(text(action)).toBe(fx.ftlFormat('en', 'monitors', 'monitor-card-show-run'));
    await fireEvent.click(action);
    await waitFor(() => expect(calls('monitor_show_run')).toEqual([{ monitorId: fx.HEALTH, runId: fx.RUN_FAILED }]));
    await waitFor(() => expect(cards()).toHaveLength(0));
  });

  it('ac19_b_mute_calls_monitor_mute_and_closes_the_card', async () => {
    await start();
    const card = await fail();
    const mute = q('error-card-secondary', card)!;
    expect(text(mute)).toBe(fx.ftlFormat('en', 'monitors', 'monitor-card-mute'));
    await fireEvent.click(mute);
    await waitFor(() => expect(calls('monitor_mute')).toEqual([{ id: fx.HEALTH }]));
    await waitFor(() => expect(cards()).toHaveLength(0));
    expect(calls('monitor_show_run')).toHaveLength(0);
  });

  it('ac19_a_the_returned_stop_ends_listening', async () => {
    await start();
    stop!();
    stop = undefined;
    await emitEvent('monitor://failed', FAILED);
    await new Promise((r) => setTimeout(r, 30));
    expect(cards()).toHaveLength(0);
  });

  it('ac20_d_the_card_title_follows_the_language', async () => {
    setLang('vi');
    await start();
    const card = await fail();
    expect(title('vi')).not.toBe(title('en'));
    expect(text(card)).toContain(title('vi'));
  });

  it('ac19_a_the_load_test_window_shows_the_card', async () => {
    await fx.openMonitors();
    await listening();
    await fail();
  });

  it('ac19_a_the_main_window_shows_the_card', async () => {
    mockCommands(appBackend({ tree: fx.TREE }) as never);
    render(App);
    await listening();
    const card = await fail();
    expect(text(card)).toContain(title('en'));
  });
});
