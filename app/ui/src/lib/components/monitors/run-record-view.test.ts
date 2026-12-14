// A recorded run in the load test window: `loadtest://open` with a run selects Monitors, the monitor
// and shows the run from `run_history_get`; a collection run lists its header, totals and the items
// that did not pass, a run that could not start shows its translated error, a load run its five
// figures and chart.

import { cleanup, waitFor, within } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { setLang } from '../../i18n';
import { notify } from '../../stores/notify';
import { calls, emitEvent } from '../../../test/ipc-mock';
import * as fx from './monitors-fixtures';

const { byId, text } = fx;
const view = () => byId('run-record-view')!;

/** Opens the window on the load section, then asks it to show run `RUN_FAILED` of `Health check`. */
async function showRun(record = fx.collectionRecord()) {
  await fx.openMonitors(fx.monitorBackend({ record }), {}, 'en', 'load');
  await emitEvent('loadtest://open', { target: null, section: 'monitors', monitor_id: fx.HEALTH, run_id: fx.RUN_FAILED });
  await waitFor(() => expect(byId('run-record-view')).not.toBeNull());
}

beforeEach(() => {
  notify.clear();
  setLang('en');
});

afterEach(() => {
  cleanup();
  window.history.replaceState(null, '', '/');
});

describe('run record view', () => {
  it('ac19_d_loadtest_open_with_a_run_selects_the_monitor_and_shows_the_run', async () => {
    await showRun();
    expect(calls('run_history_get')).toContainEqual({ id: fx.RUN_FAILED });
    expect(byId('monitor-runs')).not.toBeNull();
    expect(calls('run_history_list').some((c: any) => c.query?.monitor_id === fx.HEALTH)).toBe(true);
  });

  it('ac19_d_loadtest_open_shows_monitors_and_the_monitor_row_selected', async () => {
    await showRun();
    // Sidebar: the Monitors section is the current one, its `Health check` row marked `on` like a chosen load test.
    const side = (name: string) => within(byId('loadtest-sidebar-monitors')!).getByText(name).closest('button')!;
    await waitFor(() => expect(side('Health check').classList).toContain('on'));
    expect(side('Nightly smoke').classList).not.toContain('on');
    // Table: the chosen monitor's row carries `aria-current="true"`, the other rows none.
    await waitFor(() => expect(fx.rowOf('Health check').getAttribute('aria-current')).toBe('true'));
    expect(fx.rowOf('Nightly smoke').hasAttribute('aria-current')).toBe(false);
  });

  it('ac19_e_collection_run_shows_header_totals_and_items_that_did_not_pass', async () => {
    await showRun();
    await waitFor(() => expect(text(view())).toContain('Me'));
    const body = text(view());
    expect(body).toContain('Auth › Me');
    expect(body).toContain('Production');
    expect(body).toContain('500');
    expect(body).toContain(fx.ftlFormat('en', 'errors', 'assert-mismatch', { op: 'eq', expected: '200', actual: '500' }));
    expect(body).not.toContain('engine text');
    expect(body).not.toContain('Whoami');
  });

  it('ac19_e_collection_run_shows_its_passed_and_failed_totals', async () => {
    await showRun();
    await waitFor(() => expect(text(view())).toMatch(/\b7\b/));
    expect(text(view())).toMatch(/\b4\b/);
    // The header (target and environment) is its own element: the totals are not inside it.
    const both = (el: Element) => text(el).includes('Auth › Me') && text(el).includes('Production');
    const header = Array.from(view().querySelectorAll('*')).filter((el) => both(el) && !Array.from(el.children).some(both));
    expect(header).toHaveLength(1);
    expect(text(header[0])).not.toMatch(/\b[47]\b/);
  });

  it('ac19_e_collection_run_shows_its_errors_total', async () => {
    await showRun(fx.erroredCollectionRecord());
    const totals = fx.ftlFormat('en', 'monitors', 'monitor-record-totals', { passed: 7, failed: 4, errors: 3 });
    await waitFor(() => expect(text(view())).toContain(totals));
  });

  it('ac19_e_a_run_that_could_not_start_shows_its_translated_error_and_no_table', async () => {
    await showRun(fx.errorRecord());
    const error = fx.ftlFormat('en', 'errors', 'workspace-trust_required', { name: 'ops-api', total: 1, commands: 0 });
    await waitFor(() => expect(text(view())).toContain(error));
    expect(text(view())).not.toContain('engine text');
    expect(view().querySelector('table, [role="table"]')).toBeNull();
  });

  it('ac19_e_load_run_shows_five_figures_and_the_chart', async () => {
    await showRun(fx.loadRecord());
    await waitFor(() => expect(byId('loadtest-stats', view())).not.toBeNull());
    const stats = text(byId('loadtest-stats', view()));
    for (const figure of ['120 ms', '410 ms', '880 ms', '196', '0.4%']) expect(stats).toContain(figure);
    expect(byId('loadtest-chart', view())).not.toBeNull();
    // The three series (p50, p95, p99) come from the shared LineChart's `loadtest-chart-series` hook.
    expect(view().querySelectorAll('[data-testid="loadtest-chart-series"]')).toHaveLength(3);
  });
});
