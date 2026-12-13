// M6B Monitors section of the LoadTest window: sidebar rows and table (AC-17), the monitor sheet
// (AC-18), `loadtest://open` onto a run and `RunRecordView` (AC-19.d, e), booted through
// `?view=loadtest&section=monitors` over the mocked IPC of `./helpers.ts`.
//
// | Clause       | Tests |
// | AC-17.a–e    | ac17_* |
// | AC-18.a–d    | ac18_* |
// | AC-19.d, e   | ac19_* |

import { fireEvent, waitFor } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import {
  HEALTH,
  L,
  at,
  bootLoadTest,
  byTestId,
  callsOf,
  contextAction,
  emit,
  errorInfo,
  find,
  hhmm,
  loadReport,
  one,
  settle,
  statuses,
  summary,
  text,
  tr,
  type Json,
  type LoadWorld,
} from './helpers';

const MONITORS = '?view=loadtest&section=monitors&target=workspace';

async function bootMonitors(patch: Partial<LoadWorld> = {}, search = MONITORS): Promise<LoadWorld> {
  const w = await bootLoadTest(patch, search);
  await find('monitor-new');
  await waitFor(() => {
    if (!one('monitor-table') && !document.querySelector('.monitors .empty')) throw new Error('monitors not listed');
  });
  return w;
}

/** The sidebar row of the monitor named `name`. */
function sideRow(name: string): HTMLElement {
  const side = one('loadtest-sidebar-monitors')!;
  const label = Array.from(side.querySelectorAll<HTMLElement>('*')).find((e) => text(e) === name);
  if (!label) throw new Error(`no sidebar row ${name}: ${text(side)}`);
  let row: HTMLElement = label;
  while (row.parentElement && row.parentElement !== side && !row.querySelector('.dotc')) row = row.parentElement;
  return row;
}

function tableRows(): HTMLTableRowElement[] {
  return Array.from(one('monitor-table')!.querySelectorAll<HTMLTableRowElement>('tbody tr'));
}

function tableRow(name: string): HTMLTableRowElement {
  const row = tableRows().find((r) => text(r.cells[0]) === name);
  if (!row) throw new Error(`no table row ${name}`);
  return row;
}

/** The input of the sheet row labelled `label` (its `FormRow`). */
function sheetField(label: string): HTMLElement {
  const sheet = one('monitor-sheet')!;
  const caption = Array.from(sheet.querySelectorAll<HTMLElement>('label, span, div, legend')).find((e) => text(e) === label);
  if (!caption) throw new Error(`monitor sheet has no ${label}`);
  let row: HTMLElement = caption;
  while (row !== sheet && !row.querySelector('input, select, textarea, [role="group"], button.popup, [aria-haspopup]'))
    row = row.parentElement!;
  return row;
}

function inputIn(row: HTMLElement): HTMLInputElement {
  return row.querySelector('input:not([type="checkbox"])') as HTMLInputElement;
}

const isErr = (row: HTMLElement): boolean => row.classList.contains('err') || !!row.querySelector('.err');

async function openNew(): Promise<HTMLElement> {
  await fireEvent.click(await find('monitor-new'));
  return find('monitor-sheet');
}

async function typeIn(input: HTMLInputElement, value: string): Promise<void> {
  await fireEvent.input(input, { target: { value } });
}

function segment(label: string): HTMLElement {
  const sheet = one('monitor-sheet')!;
  const btn = Array.from(sheet.querySelectorAll<HTMLElement>('[role="group"] button')).find((b) => text(b).startsWith(label));
  if (!btn) throw new Error(`no schedule option ${label}`);
  return btn;
}

async function saveSheet(): Promise<void> {
  await fireEvent.click(one('monitor-sheet')!.querySelector<HTMLElement>('.btn.def')!);
}

describe('sidebar and table', () => {
  it('ac17_a_sidebar_rows_with_dots_and_short_schedule', async () => {
    const never = {
      ...statuses()[1],
      monitor: {
        ...HEALTH,
        id: '01HXACCEPTLT000000000NEVER',
        name: 'Never run',
      },
      last: null,
    };
    await bootMonitors({ monitors: [...statuses(), never] });
    const nightly = sideRow('Nightly smoke');
    expect(nightly.querySelector('.dotc')!.classList.contains('env-green')).toBe(true);
    expect(text(nightly)).toContain(hhmm(statuses()[0].next_unix_ms));
    const health = sideRow('Health check');
    expect(health.querySelector('.dotc')!.classList.contains('env-red')).toBe(true);
    expect(text(health)).toContain('15 min');
    const grey = sideRow('Never run').querySelector('.dotc')!;
    expect(grey.classList.contains('env-gray')).toBe(true);
  });

  it('ac17_b_table_columns_and_health_row', async () => {
    await bootMonitors();
    const table = one('monitor-table')!;
    expect(table.matches('table.tbl') || !!table.querySelector('table.tbl')).toBe(true);
    const heads = Array.from(table.querySelectorAll('thead th')).map((h) => text(h));
    expect(heads).toEqual(['Monitor', 'Runs', 'Schedule', 'Last run', 'Next', 'Notify']);
    const cells = Array.from(tableRow('Health check').cells).map((c) => text(c));
    expect(cells[1]).toBe('Auth › Me · Production');
    expect(cells[2]).toBe('Every 15 min');
    const last = tableRow('Health check').cells[3];
    expect(last.querySelector('.st.err')).toBeTruthy();
    expect(text(last)).toBe(`Failed ${hhmm(at(23, 0))}`);
    expect(cells[4]).toBe(hhmm(at(23, 30)));
    expect(cells[5]).toBe('Notification');
    const cron = tableRow('Nightly smoke').cells[2];
    expect(text(cron)).toBe('0 2 * * *');
    expect(cron.querySelector('.mono') ?? (cron.classList.contains('mono') ? cron : null)).toBeTruthy();
    expect(tableRow('Nightly smoke').cells[3].querySelector('.st.ok')).toBeTruthy();
  });

  it('ac17_c_caption_new_button_and_empty', async () => {
    await bootMonitors();
    const cap = (await find('monitor-new')).parentElement!.querySelector('.cap');
    expect(text(cap)).toBe('Run while Sendrook is open, or with cron + sendrook run');
    expect(text(await find('monitor-new'))).toBe('New Monitor…');
  });

  it('ac17_c_no_monitor_shows_empty_and_new_button', async () => {
    await bootMonitors({ monitors: [] });
    expect(one('monitor-table')).toBeNull();
    expect(document.querySelector('.empty, [data-testid="loadtest-empty"]')).toBeTruthy();
    expect(text(await find('monitor-new'))).toBe('New Monitor…');
  });

  it('ac17_d_monitor_ran_reloads_the_list', async () => {
    const w = await bootMonitors();
    const before = (await callsOf('monitor_list')).length;
    const passed = summary({
      id: '01HXACCEPTLT0000000000RUN3',
      outcome: 'passed',
      passed: 1,
      failed: 0,
      started_unix_ms: at(23, 30),
    });
    w.monitors = [statuses()[0], { ...statuses()[1], last: passed }];
    await emit('monitor://ran', { monitor_id: L.health, run: passed });
    await waitFor(async () => expect((await callsOf('monitor_list')).length).toBeGreaterThan(before));
    await waitFor(() => expect(tableRow('Health check').cells[3].querySelector('.st.ok')).toBeTruthy());
    expect(text(tableRow('Health check').cells[3])).toBe('Passed');
  });

  it('ac17_e_selecting_a_row_lists_its_runs_and_opens_one', async () => {
    const runs = [
      summary(),
      summary({
        id: L.run2,
        outcome: 'passed',
        passed: 1,
        failed: 0,
        started_unix_ms: at(22, 45),
        duration_us: 800_000,
      }),
    ];
    await bootMonitors({ runs });
    await fireEvent.click(tableRow('Health check'));
    const table = await find('monitor-runs');
    await waitFor(async () => expect((await callsOf('run_history_list')).some((c: Json) => c.query?.monitor_id === L.health)).toBe(true));
    const rows = Array.from(table.querySelectorAll<HTMLTableRowElement>('tbody tr'));
    expect(rows).toHaveLength(2);
    expect(rows[0].querySelector('.st.err')).toBeTruthy();
    expect(rows[1].querySelector('.st.ok')).toBeTruthy();
    expect(text(rows[0])).toContain(hhmm(at(23, 0)));
    await fireEvent.click(rows[0]);
    await find('run-record-view');
    expect((await callsOf('run_history_get')).map((c: Json) => c.id)).toEqual([L.run1]);
  });
});

describe('monitor sheet', () => {
  it('ac18_a_sheet_fields_and_drafts_note', async () => {
    await bootMonitors();
    const sheet = await openNew();
    for (const label of ['Name', 'Target', 'Environment', 'Schedule', 'Notify', 'Enabled']) expect(sheetField(label)).toBeTruthy();
    const seg = sheet.querySelectorAll('[role="group"] button');
    expect(seg).toHaveLength(2);
    expect(sheet.querySelectorAll('[role="switch"]').length).toBeGreaterThanOrEqual(2);
    expect(text(one('monitor-sheet-drafts-note', sheet) ?? sheet)).toContain('Runs use unsaved changes in open windows');
  });

  it('ac18_b_save_sends_cron_or_interval_schedule', async () => {
    await bootMonitors();
    await openNew();
    await typeIn(inputIn(sheetField('Name')), 'Nightly');
    await fireEvent.click(segment('Cron'));
    await typeIn(inputIn(sheetField('Schedule')), '0 2 * * *');
    await saveSheet();
    await waitFor(async () => expect(await callsOf('monitor_save')).toHaveLength(1));
    expect((await callsOf('monitor_save'))[0].monitor.schedule).toEqual({
      kind: 'cron',
      expr: '0 2 * * *',
    });

    await openNew();
    await typeIn(inputIn(sheetField('Name')), 'Every');
    await fireEvent.click(segment('Every'));
    await typeIn(inputIn(sheetField('Schedule')), '15');
    await saveSheet();
    await waitFor(async () => expect(await callsOf('monitor_save')).toHaveLength(2));
    expect((await callsOf('monitor_save'))[1].monitor.schedule).toEqual({
      kind: 'interval',
      minutes: 15,
    });
  });

  it('ac18_c_save_errors_mark_the_field_and_keep_the_sheet', async () => {
    let fail = errorInfo('monitor.schedule_invalid', { value: '0 2 * *' });
    await bootMonitors({
      handlers: {
        monitor_save: () => {
          throw fail;
        },
      },
    });
    await openNew();
    await typeIn(inputIn(sheetField('Name')), 'Bad');
    await fireEvent.click(segment('Cron'));
    await typeIn(inputIn(sheetField('Schedule')), '0 2 * *');
    await saveSheet();
    await waitFor(() => expect(isErr(sheetField('Schedule'))).toBe(true));
    expect(isErr(sheetField('Name'))).toBe(false);
    expect(one('monitor-sheet')).toBeTruthy();

    fail = errorInfo('saved.name_required');
    await typeIn(inputIn(sheetField('Name')), '');
    await saveSheet();
    await waitFor(() => expect(isErr(sheetField('Name'))).toBe(true));
    expect(one('monitor-sheet')).toBeTruthy();
  });

  it('ac18_d_delete_asks_first', async () => {
    await bootMonitors();
    await contextAction(tableRow('Health check'), 'Edit');
    const sheet = await find('monitor-sheet');
    const del = Array.from(sheet.querySelectorAll<HTMLElement>('button')).find((b) => text(b) === 'Delete')!;
    expect(del).toBeTruthy();

    await fireEvent.click(del);
    const cancel = await waitFor(() => {
      const alert = document.querySelector<HTMLElement>('[role="alertdialog"]');
      if (!alert) throw new Error('no confirm alert');
      return alert.querySelector<HTMLElement>('[data-cancel]')!;
    });
    await fireEvent.click(cancel);
    await settle(50);
    expect(await callsOf('monitor_delete')).toHaveLength(0);

    await fireEvent.click(del);
    const alert = await waitFor(() => {
      const a = document.querySelector<HTMLElement>('[role="alertdialog"]');
      if (!a) throw new Error('no confirm alert');
      return a;
    });
    const confirm = Array.from(alert.querySelectorAll<HTMLElement>('button')).find((b) => !b.hasAttribute('data-cancel'))!;
    await fireEvent.click(confirm);
    await waitFor(async () => expect((await callsOf('monitor_delete')).map((c: Json) => c.id)).toEqual([L.health]));
  });
});

describe('open a run', () => {
  it('ac19_d_loadtest_open_selects_monitor_and_run', async () => {
    await bootLoadTest();
    await emit('loadtest://open', {
      target: null,
      section: 'monitors',
      monitor_id: L.health,
      run_id: L.run1,
    });
    const view = await find('run-record-view', document, 3000);
    expect((await callsOf('run_history_get')).map((c: Json) => c.id)).toEqual([L.run1]);
    expect(one('monitor-table')).toBeTruthy();
    const selected = tableRows().find((r) => r.getAttribute('aria-current') === 'true');
    expect(selected && text(selected.cells[0])).toBe('Health check');
    expect(text(view)).toContain('Auth › Me');
  });

  it('ac19_e_run_record_view_collection_error_and_load', async () => {
    const failedItem = {
      request_id: L.me,
      name: 'Me',
      path: 'Auth / Me',
      method: 'GET',
      url: 'http://127.0.0.1/status/500',
      status: 500,
      reason: 'Internal Server Error',
      elapsed_us: 3000,
      outcome: 'failed',
      response_headers: [],
      timing: null,
      tests: [],
      warnings: [],
      script_logs: [],
      sent: null,
      error: null,
    };
    const okItem = {
      ...failedItem,
      request_id: L.list,
      name: 'Ping',
      status: 200,
      reason: 'OK',
      outcome: 'passed',
    };
    const collection = {
      summary: summary(),
      report: {
        kind: 'collection',
        report: {
          target: { kind: 'request', id: L.me, name: 'Me' },
          environment: 'Production',
          iteration_count: 1,
          data_file: null,
          data_rows: 0,
          delay_ms: 0,
          stop_on_failure: false,
          request_ids: [L.me, L.list],
          started_unix_ms: at(23, 0),
          finished_unix_ms: at(23, 0),
          duration_us: 1_200_000,
          iterations: [
            {
              index: 0,
              data: [],
              duration_us: 1_200_000,
              items: [failedItem, okItem],
            },
          ],
          totals: {
            requests: 2,
            passed: 1,
            failed: 1,
            errors: 0,
            skipped: 0,
            tests: 0,
            tests_passed: 0,
            tests_failed: 0,
          },
          cancelled: false,
          stopped: false,
          error: null,
        },
      },
      error: null,
    };
    const gone = {
      code: 'workspace.not_found',
      args: { path: '/w/ops-api' },
      message: 'gone',
    };
    const errored = {
      summary: summary({ id: L.run2, outcome: 'error' }),
      report: null,
      error: gone,
    };
    const loadRun = '01HXACCEPTLT0000000000RUN3';
    const load = {
      summary: summary({
        id: loadRun,
        kind: 'load',
        source: 'load',
        monitor_id: null,
        outcome: 'passed',
      }),
      report: { kind: 'load', report: loadReport() },
      error: null,
    };
    const records = {
      [L.run1]: collection,
      [L.run2]: errored,
      [loadRun]: load,
    };
    await bootLoadTest({ records });

    const open = async (run: string) => {
      await emit('loadtest://open', {
        target: null,
        section: 'monitors',
        monitor_id: L.health,
        run_id: run,
      });
      await waitFor(async () => expect((await callsOf('run_history_get')).at(-1)?.id).toBe(run));
      await settle(50);
      return find('run-record-view');
    };

    const view = await open(L.run1);
    expect(text(view)).toContain('Auth › Me');
    expect(text(view)).toContain('Production');
    expect(text(view)).toContain('Me');
    expect(text(view)).toContain('500');
    expect(text(view)).not.toContain('Ping');

    const err = await open(L.run2);
    expect(text(err)).toContain(tr('en', 'workspace-not_found', { path: '/w/ops-api' }));
    expect(err.querySelector('table')).toBeNull();

    const loadView = await open(loadRun);
    for (const want of ['120 ms', '410 ms', '880 ms', '196 /s', '0.4%']) expect(text(loadView)).toContain(want);
    expect(byTestId('loadtest-chart', loadView).length + loadView.querySelectorAll('[role="img"]').length).toBeGreaterThan(0);
  });
});
