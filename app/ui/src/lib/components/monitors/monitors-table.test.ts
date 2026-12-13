// The Monitors section of the load test window: sidebar rows with the last run's dot and a short
// schedule, the six-column table, its caption and New Monitor…, the empty state, and the runs of the
// chosen monitor with the recorded run they open.

import { cleanup, fireEvent, screen, waitFor, within } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { setLang } from '../../i18n';
import { formatDuration } from '../../i18n/format';
import { notify } from '../../stores/notify';
import { calls } from '../../../test/ipc-mock';
import * as fx from './monitors-fixtures';

const { byId, text, rowOf } = fx;
const sidebar = () => byId('loadtest-sidebar-monitors')!;
const sideRow = (name: string) => within(sidebar()).getByText(name).closest('button')!;
/** `HH:MM` of `ms` through Intl, as the Last run and Next columns show it. */
const hhmm = (ms: number) => new Intl.DateTimeFormat('en', { hour: '2-digit', minute: '2-digit', hourCycle: 'h23' }).format(ms);

beforeEach(() => {
  notify.clear();
  setLang('en');
});

afterEach(() => {
  cleanup();
  window.history.replaceState(null, '', '/');
});

describe('monitors table', () => {
  it('ac17_a_sidebar_rows_show_the_last_run_dot_and_a_short_schedule', async () => {
    await fx.openMonitors(fx.monitorBackend({ monitors: [fx.NIGHTLY_STATUS, fx.HEALTH_STATUS, fx.PROBE_STATUS] }));
    await waitFor(() => expect(text(sidebar())).toContain('Login probe'));
    const nightly = sideRow('Nightly smoke');
    const health = sideRow('Health check');
    expect(nightly.querySelector('.dotc')!.classList).toContain('env-green');
    expect(text(nightly)).toContain('02:00');
    expect(health.querySelector('.dotc')!.classList).toContain('env-red');
    expect(text(health)).toContain('15 min');
    expect(sideRow('Login probe').querySelector('.dotc')!.classList).toContain('env-gray');
  });

  it('ac17_b_the_table_has_six_columns_in_order_and_the_artboard_rows', async () => {
    await fx.openMonitors();
    await waitFor(() => expect(byId('monitor-table')).not.toBeNull());
    const table = fx.monitorTable();
    expect(table.classList).toContain('tbl');
    expect(Array.from(table.querySelectorAll('thead th')).map(text)).toEqual([
      'Monitor',
      'Runs',
      'Schedule',
      'Last run',
      'Next',
      'Notify',
    ]);
    await waitFor(() => expect(rowOf('Health check')).toBeDefined());
    const health = rowOf('Health check');
    expect(Array.from(health.cells).map(text)).toEqual([
      'Health check',
      'Auth › Me · Production',
      'Every 15 min',
      'Failed 23:00',
      '23:30',
      'Notification',
    ]);
    expect(health.cells[3].querySelector('.st.err')).not.toBeNull();
    const nightly = rowOf('Nightly smoke');
    expect(text(nightly.cells[1])).toBe('Team API · Staging');
    const cron = nightly.cells[2].classList.contains('mono') ? nightly.cells[2] : nightly.cells[2].querySelector('.mono');
    expect(text(cron)).toBe('0 2 * * *');
    expect(text(nightly.cells[3].querySelector('.st.ok'))).toBe('Passed');
    expect(text(nightly.cells[4])).toBe('02:00');
  });

  it('ac17_b_a_monitor_that_never_ran_has_no_last_run_status', async () => {
    await fx.openMonitors(fx.monitorBackend({ monitors: [fx.PROBE_STATUS] }));
    await waitFor(() => expect(rowOf('Login probe')).toBeDefined());
    const cell = rowOf('Login probe').cells[3];
    expect(cell.querySelector('.st')).toBeNull();
    expect(text(cell)).not.toMatch(/Passed|Failed/);
  });

  it('ac17_c_caption_and_new_monitor_button', async () => {
    await fx.openMonitors();
    // The caption is one of the monitors.ftl messages, whichever key the component uses.
    const messages = Object.values(fx.ftlMessages('en', 'monitors'));
    const caption = Array.from(document.querySelectorAll('.cap')).find((el) => text(el) !== '' && messages.includes(text(el)));
    expect(caption).toBeDefined();
    expect(messages).toContain(text(byId('monitor-new')));
  });

  it('ac17_c_no_monitor_shows_empty_with_new_monitor', async () => {
    await fx.openMonitors(fx.monitorBackend({ monitors: [] }));
    await waitFor(() => expect(calls('monitor_list').length).toBeGreaterThan(0));
    await waitFor(() =>
      expect(Array.from(document.querySelectorAll('.empty')).filter((el) => !el.matches('[data-testid="loadtest-empty"]'))).not.toHaveLength(0),
    );
    expect(byId('monitor-new')).not.toBeNull();
    expect(byId('monitor-table')?.querySelector('tbody tr') ?? null).toBeNull();
  });

  it('ac20_d_vi_shows_the_table_headers_in_vietnamese', async () => {
    const col = (lang: 'en' | 'vi') =>
      Object.entries(fx.ftlMessages(lang, 'monitors'))
        .filter(([id]) => id.startsWith('monitor-col-'))
        .map(([, value]) => value)
        .sort();
    expect(col('vi')).toHaveLength(6);
    expect(col('vi')).not.toEqual(col('en'));
    await fx.openMonitors(fx.monitorBackend(), {}, 'vi');
    await waitFor(() => expect(byId('monitor-table')).not.toBeNull());
    await waitFor(() => expect(Array.from(fx.monitorTable().querySelectorAll('thead th')).map(text).sort()).toEqual(col('vi')));
  });

  it('ac20_d_vi_shows_the_load_test_setup_labels_in_vietnamese', async () => {
    const vus = (lang: 'en' | 'vi') => fx.ftlFormat(lang, 'loadtest', 'loadtest-setup-vus');
    expect(vus('vi')).not.toBe(vus('en'));
    await fx.openMonitors(fx.monitorBackend(), {}, 'vi', 'load');
    await waitFor(() => expect(screen.getByLabelText(vus('vi'))).toBe(byId('loadtest-field-vus')));
  });

  it('ac17_e_choosing_a_row_lists_its_runs_and_a_run_opens_the_record', async () => {
    await fx.openMonitors();
    await waitFor(() => expect(rowOf('Health check')).toBeDefined());
    await fireEvent.click(rowOf('Health check'));
    await waitFor(() => expect(byId('monitor-runs')).not.toBeNull());
    const runs = byId('monitor-runs')!;
    expect(calls('run_history_list').some((c: any) => c.query?.monitor_id === fx.HEALTH)).toBe(true);
    const headers = Array.from(runs.querySelectorAll('thead th')).map(text);
    expect(headers).toEqual(['Started', 'Outcome', 'Duration', 'Passed', 'Failed']);
    await waitFor(() => expect(runs.querySelectorAll('tbody tr')).toHaveLength(2));
    const [failed, passed] = Array.from(runs.querySelectorAll<HTMLTableRowElement>('tbody tr'));
    const values = (row: HTMLTableRowElement) => [0, 2, 3, 4].map((i) => text(row.cells[i]));
    // Started in Intl `HH:MM`, Duration through the shared formatter (1.2 s, 850 ms), then the counts.
    expect(values(failed)).toEqual([hhmm(fx.at(23, 0)), formatDuration(1200), '0', '1']);
    expect(failed.cells[1].querySelector('.st.err')).not.toBeNull();
    expect(values(passed)).toEqual([hhmm(fx.at(22, 45)), formatDuration(850), '1', '0']);
    expect(passed.cells[1].querySelector('.st.ok')).not.toBeNull();

    await fireEvent.click(failed);
    await waitFor(() => expect(byId('run-record-view')).not.toBeNull());
    expect(calls('run_history_get')).toContainEqual({ id: fx.RUN_FAILED });
  });
});
