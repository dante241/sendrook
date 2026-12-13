// The runner: entries in the main window (palette, ⇧⌘R, sidebar `ctx-run`, menu command) and the
// runner window booted through `?view=runner` with label `runner-<ULID>`: setup (order, environment,
// iterations, delay, data file, drafts, CI hint, retarget), runs over `run://<run_id>`, results,
// detail, export, the trust / prompt gate and the menu bridge, plus the `runner-*` strings.
//
// | Clause  | Tests |
// | AC-17.a | ac17_a_shortcut_on_a_request_runs_its_container, ac17_a_palette_without_selection_runs_the_first_collection |
// | AC-17.b | ac17_b_ctx_run_on_collection_and_folder |
// | AC-17.c | ac17_c_empty_folder_entry_is_disabled_no_requests |
// | AC-17.d | ac17_d_menu_command_and_binding_of_run_collection |
// | AC-18.a | ac18_a_order_from_run_plan_all_checked_unchecked_not_sent |
// | AC-18.b | ac18_b_dragged_order_is_sent |
// | AC-18.c | ac18_c_environment_iterations_delay |
// | AC-18.d | ac18_d_data_file_choose_error_clear |
// | AC-18.e | ac18_e_workspace_change_keeps_order_and_choice |
// | AC-18.f | ac18_f_retarget_idle_and_while_running |
// | AC-19.a–c | ac19_a_drafts_notice_and_dots, ac19_b_save_all_saves_the_drafts, ac19_c_no_drafts_no_notice |
// | AC-20.a–d | ac20_a_ci_command_examples, ac20_b_default_and_quoting, ac20_c_bail_keeps_the_html_reporter, ac20_d_subset_note |
// | AC-21.a, d, e | ac21_a_listens_before_run_start, ac21_d_progress_and_run_again, ac21_e_nothing_chosen_run_disabled |
// | AC-22.a–c | ac22_a_stop_cancels_with_banner, ac22_b_stopped_and_error_banners, ac22_c_not_run_rows |
// | AC-23.a–f | ac23_a_toolbar_and_filter_count … ac23_f_empty_before_a_run |
// | AC-24.a–d | ac24_a_detail_card … ac24_d_show_sent_request_masked |
// | AC-25.a–c | ac25_a_export_three_kinds, ac25_b_export_suggests_the_report_name, ac25_c_export_disabled_without_report |
// | AC-26.a–d | ac26_a_trust_required_shows_the_alert … ac26_d_cancel_prompt_runs_nothing |
// | AC-27.a–b | ac27_a_request_commands_ignored, ac27_b_app_commands_forwarded_and_close |
// | AC-28.b–c | ac28_b_runner_keys_en_vi_parity, ac28_c_runner_strings_in_vi |

import { fireEvent, waitFor } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import {
  ID,
  byTestId,
  calls as mainCalls,
  emitEvent as mainEmit,
  errorInfo,
  lastCall,
  one,
  openRequest,
  press,
  row,
  tr,
  treeNode,
  type Json,
} from '../harness';
import { menuItem, openMenu } from '../harness';
import { bootShop, calledTimes, find, load, settle, shopRequests, text } from '../m4r/helpers';
import {
  PLAN_ITEMS,
  R,
  bootRunner,
  callsOf,
  checkOf,
  complete,
  disabled,
  drag,
  emit,
  hasFile,
  inputOf,
  item,
  iteration,
  keys,
  mixedReport,
  orderIds,
  plan,
  ranWith,
  report,
  result,
  rows,
  run,
  source,
  started,
  trustRequired,
  typeInto,
} from './helpers';

const dialog = vi.hoisted(() => ({ open: vi.fn(), save: vi.fn(), ask: vi.fn(), message: vi.fn(), confirm: vi.fn() }));
vi.mock('@tauri-apps/plugin-dialog', () => dialog);

beforeEach(() => {
  for (const f of Object.values(dialog)) f.mockReset();
});

const lastStart = async (): Promise<Json> => (await callsOf('run_start')).at(-1);
const optionsOf = (a: Json) => a.options;

function selectIn(testid: string): HTMLSelectElement {
  const el = one(testid)!;
  return (el instanceof HTMLSelectElement ? el : el.querySelector('select')) as HTMLSelectElement;
}

// ---------------------------------------------------------------- AC-17 entries (main window)

describe('runner entries in the main window', () => {
  it('ac17_a_shortcut_on_a_request_runs_its_container', async () => {
    await bootShop();
    await openRequest(ID.list, true);
    press('R', { mod: true, shift: true, code: 'KeyR' });
    await waitFor(() => expect(mainCalls('window_open_runner' as never)).toHaveLength(1));
    expect(lastCall('window_open_runner').target).toEqual({ kind: 'item', id: ID.users });
  });

  it('ac17_a_palette_without_selection_runs_the_first_collection', async () => {
    await bootShop();
    const { executeCommand } = await load<Json>('lib/commands.ts');
    await executeCommand('run-collection');
    await waitFor(() => expect(mainCalls('window_open_runner' as never)).toHaveLength(1));
    expect(lastCall('window_open_runner').target).toEqual({ kind: 'item', id: ID.users });
  });

  it('ac17_b_ctx_run_on_collection_and_folder', async () => {
    await bootShop();
    for (const [id, label] of [
      [ID.users, 'Run Collection…'],
      [ID.auth, 'Run Folder…'],
    ]) {
      const { menu } = await openMenu(await row(id));
      const entry = menuItem(menu, 'ctx-run');
      expect((entry as Json).label).toBe(label);
      await entry.action();
      await waitFor(() => expect(lastCall('window_open_runner')?.target).toEqual({ kind: 'item', id }));
    }
  });

  it('ac17_c_empty_folder_entry_is_disabled_no_requests', async () => {
    const EMPTY = '01HXACCEPTF00000000000EMPTY';
    const requests = shopRequests();
    const tree = {
      root: '/w',
      name: 'Demo WS',
      read_only: false,
      nodes: [treeNode(ID.users, 'Collection', 'Users', [treeNode(EMPTY, 'Folder', 'Empty', [])])],
    };
    await bootShop({ requests, handlers: { workspace_tree: () => tree } });
    const { menu } = await openMenu(await row(EMPTY));
    const entry = menuItem(menu, 'ctx-run') as Json;
    expect(entry.enabled).toBe(false);
    expect(entry.label).toContain('(no requests)');
    expect(mainCalls('window_open_runner' as never)).toHaveLength(0);
  });

  it('ac17_d_menu_command_and_binding_of_run_collection', async () => {
    await bootShop();
    await openRequest(ID.list, true);
    await mainEmit('menu://command', { command: 'run-collection' });
    await waitFor(() => expect(mainCalls('window_open_runner' as never)).toHaveLength(1));
    const bindings = (lastCall('menu_set_bindings')?.bindings ?? []) as Json[];
    const binding = bindings.find((b) => b.command === 'run-collection');
    expect(binding?.accelerator, JSON.stringify(bindings)).toMatch(/shift/i);
    expect(binding?.accelerator).toMatch(/R$/);
  });
});

// ---------------------------------------------------------------- AC-18 setup

describe('runner setup', () => {
  it('ac18_a_order_from_run_plan_all_checked_unchecked_not_sent', async () => {
    await bootRunner();
    await waitFor(() => expect(orderIds()).toEqual(PLAN_ITEMS.map((i) => i.id)));
    expect(rows('runner-order-row').map((r) => checkOf(r).checked)).toEqual([true, true, true, true]);
    expect(rows('runner-order-row').map((r) => checkOf(r).getAttribute('aria-label'))).toEqual(PLAN_ITEMS.map((i) => i.name));
    await fireEvent.click(checkOf(rows('runner-order-row')[1]));
    await run();
    expect(optionsOf(await lastStart()).requests).toEqual([R.list, R.create, R.remove]);
  });

  it('ac18_b_dragged_order_is_sent', async () => {
    await bootRunner();
    await waitFor(() => expect(orderIds()).toHaveLength(4));
    const r = rows('runner-order-row');
    await drag(r, 2, 0);
    await waitFor(() => expect(orderIds()).toEqual([R.create, R.list, R.get, R.remove]));
    await run();
    expect(optionsOf(await lastStart()).requests).toEqual([R.create, R.list, R.get, R.remove]);
  });

  it('ac18_c_environment_iterations_delay', async () => {
    await bootRunner();
    await find('runner-env');
    const env = selectIn('runner-env');
    const labels = Array.from(env.options).map((o) => text(o));
    expect(labels).toEqual(expect.arrayContaining(['Staging', 'Production', 'No environment']));
    expect(text(env.options[env.selectedIndex])).toBe('Staging');
    expect(inputOf('runner-iterations').value).toBe('1');
    expect(inputOf('runner-delay').value).toBe('0');

    await typeInto('runner-iterations', '0');
    expect(inputOf('runner-iterations').getAttribute('aria-invalid')).toBe('true');
    expect(disabled(one('runner-run'))).toBe(true);
    await typeInto('runner-iterations', '3');
    await typeInto('runner-delay', '-5');
    expect(inputOf('runner-delay').getAttribute('aria-invalid')).toBe('true');
    expect(disabled(one('runner-run'))).toBe(true);
    await typeInto('runner-delay', '200');
    expect(disabled(one('runner-run'))).toBe(false);
    await run();
    const opts = optionsOf(await lastStart());
    expect([opts.iterations, opts.delay_ms]).toEqual([3, 200]);
  });

  it('ac18_d_data_file_choose_error_clear', async () => {
    dialog.open.mockResolvedValue('/w/customers.csv');
    await bootRunner();
    await fireEvent.click(await find('runner-data-choose'));
    await waitFor(async () => expect(await callsOf('run_data_load')).toHaveLength(1));
    expect((await callsOf('run_data_load'))[0].path).toBe('/w/customers.csv');
    await waitFor(() => expect(text(one('runner-data-file'))).toMatch(/customers\.csv · 3 rows/));
    await fireEvent.click(await find('runner-data-clear'));
    await waitFor(() => expect(one('runner-data-file')).toBeNull());
    await run();
    expect(optionsOf(await lastStart()).data_path ?? null).toBeNull();
  });

  it('ac18_d_data_error_shows_a_card', async () => {
    dialog.open.mockResolvedValue('/w/empty.csv');
    await bootRunner({
      handlers: {
        run_data_load: () => {
          throw errorInfo('run.data_empty', { path: '/w/empty.csv' });
        },
      },
    });
    await fireEvent.click(await find('runner-data-choose'));
    const alert = await waitFor(() => {
      const a = document.querySelector<HTMLElement>('[role="alert"]');
      if (!a) throw new Error('no error card');
      return a;
    });
    expect(text(alert)).toContain(tr('en', 'run-data_empty', { path: '/w/empty.csv' }));
  });

  it('ac18_e_workspace_change_keeps_order_and_choice', async () => {
    const w = await bootRunner();
    await waitFor(() => expect(orderIds()).toHaveLength(4));
    const r = rows('runner-order-row');
    await drag(r, 2, 0);
    await fireEvent.click(checkOf(rows('runner-order-row').find((x) => x.dataset.id === R.get)!));
    w.plan = plan({
      items: [...PLAN_ITEMS.filter((i) => i.id !== R.remove), { id: R.added, name: 'Refund order', method: 'POST', path: 'Shop / Orders / Refund order' }],
    });
    await emit('workspace://changed', { tree: { root: '/w', name: 'shop-api', read_only: false, nodes: [] }, changed: [R.added], removed: [R.remove], conflicts: [], active_env: R.staging, vars_revision: 1 });
    await waitFor(() => expect(orderIds()).toEqual([R.create, R.list, R.get, R.added]));
    const checked = rows('runner-order-row').map((x) => checkOf(x).checked);
    expect(checked).toEqual([true, true, false, true]);
  });

  it('ac18_f_retarget_idle_and_while_running', async () => {
    await bootRunner();
    await waitFor(async () => expect(await callsOf('run_plan')).toHaveLength(1));
    await emit('runner://target', { kind: 'item', id: R.orders });
    await waitFor(async () => expect((await callsOf('run_plan')).at(-1).target).toEqual({ kind: 'item', id: R.orders }));

    const id = await run();
    const plans = (await callsOf('run_plan')).length;
    // Declined: nothing changes.
    await emit('runner://target', { kind: 'item', id: R.shop });
    let confirm = await find('runner-retarget-confirm');
    await fireEvent.click(await find('runner-retarget-cancel'));
    await settle(60);
    expect(await callsOf('run_cancel')).toHaveLength(0);
    expect(await callsOf('run_plan')).toHaveLength(plans);
    // Accepted: cancel, then the new target once the cancelled run has ended.
    await emit('runner://target', { kind: 'item', id: R.shop });
    confirm = await find('runner-retarget-confirm');
    await fireEvent.click(await find('runner-retarget-ok'));
    await waitFor(async () => expect(await callsOf('run_cancel')).toHaveLength(1));
    expect(disabled(one('runner-run'))).toBe(true);
    expect(await callsOf('run_plan')).toHaveLength(plans);
    await complete(id, report([iteration(0, [item(R.list)])], { cancelled: true }));
    await waitFor(async () => expect((await callsOf('run_plan')).at(-1).target).toEqual({ kind: 'item', id: R.shop }));
    await waitFor(() => expect(one('runner-run')!.dataset.state).toBe('idle'));
    expect(confirm).toBeTruthy();
  });
});

// ---------------------------------------------------------------- AC-19 drafts

describe('runner drafts', () => {
  it('ac19_a_drafts_notice_and_dots', async () => {
    await bootRunner({ dirty: [R.list, R.get] });
    const notice = await find('runner-unsaved-notice');
    expect(text(notice)).toMatch(/2 requests have unsaved changes/);
    await waitFor(() => expect(byTestId('runner-unsaved-dot')).toHaveLength(2));
    const dotted = rows('runner-order-row').filter((r) => one('runner-unsaved-dot', r)).map((r) => r.dataset.id);
    expect(dotted).toEqual([R.list, R.get]);
  });

  it('ac19_b_save_all_saves_the_drafts', async () => {
    await bootRunner({ dirty: [R.list, R.get] });
    await fireEvent.click(await find('runner-save-all'));
    await waitFor(async () => expect(await callsOf('request_save')).toHaveLength(2));
    const ids = (await callsOf('request_save')).map((a: Json) => a.id ?? a.requestId).sort();
    expect(ids).toEqual([R.list, R.get].sort());
    await waitFor(() => expect(one('runner-unsaved-notice')).toBeNull());
    expect(byTestId('runner-unsaved-dot')).toHaveLength(0);
  });

  it('ac19_c_no_drafts_no_notice', async () => {
    await bootRunner();
    await waitFor(() => expect(orderIds()).toHaveLength(4));
    await settle(60);
    expect(one('runner-unsaved-notice')).toBeNull();
  });
});

// ---------------------------------------------------------------- AC-20 CI hint

describe('runner CI hint', () => {
  async function ci(): Promise<(i: Json) => string> {
    return (await load<Json>('lib/components/runner/ci-hint.ts')).ciCommand;
  }
  const base = { target_path: '.', environment: null, iterations: 1, delay_ms: 0, data_file: null, data_rows: 0, stop_on_failure: false };

  it('ac20_a_ci_command_examples', async () => {
    const ciCommand = await ci();
    expect(ciCommand({ ...base, environment: 'Staging', iterations: 3, delay_ms: 200, data_file: 'customers.csv', data_rows: 3 })).toBe(
      'sendrook run . --env Staging --delay-request 200 --data customers.csv --reporter junit,json,html',
    );
    // `--iterations` is written whenever the CLI on its own would run another count.
    expect(ciCommand({ ...base, data_file: 'customers.csv', data_rows: 3 })).toBe(
      'sendrook run . --iterations 1 --data customers.csv --reporter junit,json,html',
    );
    expect(ciCommand({ ...base, iterations: 3 })).toBe('sendrook run . --iterations 3 --reporter junit,json,html');
    // The runner shows it for its own target (`RunPlan.target_path`).
    await bootRunner();
    await waitFor(() => expect(text(one('runner-ci'))).toContain('sendrook run collections/shop --env Staging'));
  });

  it('ac20_b_default_and_quoting', async () => {
    const ciCommand = await ci();
    expect(ciCommand({ ...base, target_path: 'collections/shop/orders' })).toBe(
      'sendrook run collections/shop/orders --reporter junit,json,html',
    );
    expect(ciCommand({ ...base, data_file: 'my data.csv', data_rows: 1 })).toBe(
      'sendrook run . --data "my data.csv" --reporter junit,json,html',
    );
  });

  it('ac20_c_bail_keeps_the_html_reporter', async () => {
    const ciCommand = await ci();
    const out = ciCommand({ ...base, stop_on_failure: true });
    expect(out).toBe('sendrook run . --bail --reporter junit,json,html');
    await bootRunner();
    await fireEvent.click(inputOf('runner-stop-on-failure') ?? (await find('runner-stop-on-failure')));
    await waitFor(() => expect(text(one('runner-ci'))).toContain('--bail'));
    expect(text(one('runner-ci'))).toContain('--reporter junit,json,html');
  });

  it('ac20_d_subset_note', async () => {
    await bootRunner();
    await waitFor(() => expect(orderIds()).toHaveLength(4));
    expect(one('runner-ci-subset-note')).toBeNull();
    await fireEvent.click(checkOf(rows('runner-order-row')[0]));
    await find('runner-ci-subset-note');
    await fireEvent.click(checkOf(rows('runner-order-row')[0]));
    await waitFor(() => expect(one('runner-ci-subset-note')).toBeNull());
  });
});

// ---------------------------------------------------------------- AC-21 / AC-22 runs

describe('runner runs', () => {
  it('ac21_a_listens_before_run_start', async () => {
    let heard = -1;
    await bootRunner({
      handlers: {
        run_start: (a: Json) => {
          started.push(a.runId);
          heard = ipcNow!.listenerTargets(`run://${a.runId}`).length;
          return null;
        },
      },
    });
    ipcNow = await load<Json>('test/ipc-mock.ts');
    const id = await run();
    expect(heard).toBeGreaterThan(0);
    const a = await lastStart();
    expect(a.target).toEqual({ kind: 'item', id: R.shop });
    expect(typeof id).toBe('string');
  });

  it('ac21_d_progress_and_run_again', async () => {
    await bootRunner();
    const id = await run();
    await waitFor(() => expect(one('runner-run')!.dataset.state).toBe('running'));
    await emit(`run://${id}`, { Event: { kind: 'started', total: 4 } });
    await emit(`run://${id}`, { Event: { kind: 'request_started', iteration: 0, index: 0, request_id: R.list, name: 'List orders' } });
    await waitFor(() => expect(rows('runner-item-row').some((r) => r.dataset.state === 'running')).toBe(true));
    await emit(`run://${id}`, { Event: { kind: 'request_done', iteration: 0, index: 0, item: item(R.list) } });
    await waitFor(() => expect(text(one('runner-progress'))).toContain('1/4'));
    const runLabel = text(one('runner-run'));
    await complete(id, report([iteration(0, PLAN_ITEMS.map((i) => item(i.id)))]));
    await waitFor(() => expect(one('runner-run')!.dataset.state).toBe('idle'));
    expect(text(one('runner-run'))).not.toBe(runLabel);
  });

  it('ac21_e_nothing_chosen_run_disabled', async () => {
    await bootRunner();
    await waitFor(() => expect(orderIds()).toHaveLength(4));
    for (const r of rows('runner-order-row')) await fireEvent.click(checkOf(r));
    await waitFor(() => expect(disabled(one('runner-run'))).toBe(true));
  });

  it('ac22_a_stop_cancels_with_banner', async () => {
    await bootRunner();
    const id = await run();
    await waitFor(() => expect(one('runner-run')!.dataset.state).toBe('running'));
    await fireEvent.click(one('runner-run')!);
    await waitFor(async () => expect(await callsOf('run_cancel')).toHaveLength(1));
    await complete(id, report([iteration(0, [item(R.list)])], { cancelled: true }));
    await waitFor(() => expect(one('runner-banner')?.dataset.kind).toBe('cancelled'));
  });

  it('ac22_b_stopped_and_error_banners', async () => {
    await bootRunner();
    await ranWith(report([iteration(0, [item(R.list)])], { stopped: true }));
    await waitFor(() => expect(one('runner-banner')?.dataset.kind).toBe('stopped'));
    await ranWith(report([], { error: { code: 'run.data_invalid', args: { path: '/w/x.csv', line: '3', column: 'none', message: 'bad' }, message: 'bad' } }));
    await waitFor(() => expect(one('runner-banner')?.dataset.kind).toBe('error'));
    expect(text(document.body)).toContain(tr('en', 'run-data_invalid', { path: '/w/x.csv', line: '3', column: 'none', message: 'bad' }));
  });

  it('ac22_c_not_run_rows', async () => {
    await bootRunner();
    await ranWith(report([iteration(0, [item(R.list)])], { cancelled: true }));
    await waitFor(() => expect(rows('runner-item-row').filter((r) => r.dataset.state === 'not-run')).toHaveLength(3));
  });
});

let ipcNow: Json | null = null;

// ---------------------------------------------------------------- AC-23 results

describe('runner results', () => {
  it('ac23_a_toolbar_and_filter_count', async () => {
    await bootRunner();
    await ranWith(mixedReport());
    expect(text(document.body)).toContain('Shop');
    expect(text(await find('runner-filter-failed'))).toContain('1');
    await find('runner-filter-all');
  });

  it('ac23_b_summary_counts_avg_and_ratio', async () => {
    await bootRunner();
    await ranWith(mixedReport());
    const s = one('runner-summary')!;
    expect(text(s)).toContain('7 passed');
    expect(text(s)).toContain('1 failed');
    expect(text(s)).toMatch(/avg 120\s?ms/);
    const bar = s.querySelector('[role="img"]');
    expect(bar?.getAttribute('aria-label')).toMatch(/88 percent passed|87\.5 percent passed/);
  });

  it('ac23_c_iteration_rows_toggle_data_and_tests', async () => {
    await bootRunner();
    await ranWith(mixedReport());
    const its = rows('runner-iteration-row');
    expect(its.map((r) => r.dataset.index)).toEqual(['0', '1']);
    expect(text(its[1])).toContain('order_id = 2');
    expect(text(its[1])).toContain('3/4');
    const before = rows('runner-item-row').length;
    await fireEvent.click(its[1]);
    await waitFor(() => expect(rows('runner-item-row').length).not.toBe(before));
  });

  it('ac23_d_item_error_shows_the_translated_diagnostic', async () => {
    await bootRunner();
    const err = item(R.list, { status: null, reason: null, outcome: 'error', tests: [], sent: null, error: { code: 'http.timeout', args: { ms: '30000' }, message: 'timed out' } });
    await ranWith(report([iteration(0, [err])]));
    const r = rows('runner-item-row').find((x) => x.dataset.state === 'error')!;
    expect(text(r)).toContain(tr('en', 'http-timeout', { ms: '30000' }));
  });

  it('ac23_e_failed_filter_and_failed_empty', async () => {
    await bootRunner();
    await ranWith(mixedReport());
    await fireEvent.click(one('runner-filter-failed')!);
    await waitFor(() => expect(rows('runner-item-row').map((r) => r.dataset.state)).toEqual(['failed']));
    await ranWith(report([iteration(0, [item(R.list)])]));
    await fireEvent.click(one('runner-filter-failed')!);
    await find('runner-failed-empty');
  });

  it('ac23_f_empty_before_a_run', async () => {
    await bootRunner();
    await find('runner-empty');
  });
});

// ---------------------------------------------------------------- AC-24 detail

describe('runner detail', () => {
  async function failedDetail(): Promise<HTMLElement> {
    await bootRunner();
    await ranWith(mixedReport());
    await fireEvent.click(rows('runner-item-row').find((r) => r.dataset.state === 'failed')!);
    return find('runner-detail');
  }

  it('ac24_a_detail_card', async () => {
    const d = await failedDetail();
    expect(text(d)).toContain('Get order · iteration 2');
    expect(text(d)).toContain('GET https://api.shop.test/orders/get → 404 Not Found');
    const t = one('runner-detail-test', d)!;
    expect(text(t)).toContain('Status == 200');
    expect(text(t)).toContain(tr('en', 'assert-mismatch', { op: '==', expected: '200', actual: '404' }));
    expect(text(one('runner-detail-console', d))).toContain('order missing');
  });

  it('ac24_b_open_request_reveals_it', async () => {
    const d = await failedDetail();
    await fireEvent.click(one('runner-open-request', d)!);
    await waitFor(async () => expect(await callsOf('window_reveal_request')).toHaveLength(1));
    expect((await callsOf('window_reveal_request'))[0].requestId).toBe(R.get);
    await settle(60);
    expect(await callsOf('window_open')).toHaveLength(0);
  });

  it('ac24_c_without_a_main_window_opens_one', async () => {
    await bootRunner({ handlers: { window_reveal_request: () => false } });
    await ranWith(mixedReport());
    await fireEvent.click(rows('runner-item-row').find((r) => r.dataset.state === 'failed')!);
    await fireEvent.click(await find('runner-open-request'));
    await waitFor(async () => expect(await callsOf('window_open')).toHaveLength(1));
    expect((await callsOf('window_open'))[0].target).toEqual({ type: 'request', request_id: R.get });
  });

  it('ac24_d_show_sent_request_masked', async () => {
    const d = await failedDetail();
    await fireEvent.click(one('runner-show-sent', d)!);
    const sheet = await find('runner-sent-sheet');
    expect(text(sheet)).toContain('***');
    expect(text(sheet)).toContain('Authorization');

    await bootRunner();
    await ranWith(report([iteration(0, [item(R.list, { sent: null, status: null, outcome: 'error', error: { code: 'http.timeout', args: { ms: '1' }, message: 'x' } })])]));
    await fireEvent.click(rows('runner-item-row')[0]);
    expect(disabled(await find('runner-show-sent'))).toBe(true);
  });
});

// ---------------------------------------------------------------- AC-25 export

describe('runner export', () => {
  function menuLabels(): string[] {
    return Array.from(document.querySelectorAll<HTMLElement>('[role="menuitem"], [role="option"]')).map((e) => text(e));
  }

  it('ac25_a_export_three_kinds', async () => {
    await bootRunner();
    await ranWith(mixedReport());
    await fireEvent.click(one('runner-export')!);
    await waitFor(() => expect(menuLabels().length).toBeGreaterThan(0));
    expect(menuLabels()).toEqual(['runner-export-junit', 'runner-export-json', 'runner-export-html'].map((id) => tr('en', id)));
  });

  it('ac25_b_export_suggests_the_report_name', async () => {
    dialog.save.mockResolvedValue('/tmp/out/r.xml');
    await bootRunner();
    await ranWith(mixedReport());
    await fireEvent.click(one('runner-export')!);
    const junit = await waitFor(() => {
      const el = Array.from(document.querySelectorAll<HTMLElement>('[role="menuitem"], [role="option"]')).find((e) => text(e) === 'JUnit XML');
      if (!el) throw new Error('no JUnit XML entry');
      return el;
    });
    await fireEvent.click(junit);
    await waitFor(async () => expect(await callsOf('run_export')).toHaveLength(1));
    expect((await callsOf('run_report_name'))[0].kind).toBe('junit');
    expect(JSON.stringify(dialog.save.mock.calls[0])).toContain('shop-20261213-094103.xml');
    const call = (await callsOf('run_export'))[0];
    expect([call.kind, call.path]).toEqual(['junit', '/tmp/out/r.xml']);
  });

  it('ac25_c_export_disabled_without_report', async () => {
    await bootRunner();
    expect(disabled(await find('runner-export'))).toBe(true);
  });
});

// ---------------------------------------------------------------- AC-26 gate

describe('runner gate', () => {
  it('ac26_a_trust_required_shows_the_alert', async () => {
    await bootRunner({
      handlers: {
        run_start: () => {
          throw trustRequired('folder');
        },
      },
    });
    await fireEvent.click(await find('runner-run'));
    await find('trust-alert');
  });

  it('ac26_b_trust_reruns_and_dont_run_reruns_without_scripts', async () => {
    for (const [button, decision] of [
      ['trust-alert-trust', 'trust'],
      ['trust-alert-deny', 'deny'],
    ]) {
      let first = true;
      await bootRunner({
        handlers: {
          run_start: (a: Json) => {
            started.push(a.runId);
            if (first) {
              first = false;
              throw trustRequired('folder');
            }
            return null;
          },
        },
      });
      await fireEvent.click(await find('runner-run'));
      await fireEvent.click(await find(button));
      await waitFor(async () => expect(await callsOf('workspace_trust_set')).toHaveLength(1));
      expect((await callsOf('workspace_trust_set'))[0].decision).toBe(decision);
      await waitFor(() => expect(started).toHaveLength(2));
    }
  });

  it('ac26_c_prompt_required_shows_every_field_then_runs_with_answers', async () => {
    let first = true;
    await bootRunner({
      handlers: {
        run_start: (a: Json) => {
          started.push(a.runId);
          if (first) {
            first = false;
            throw errorInfo('template.prompt_required', { keys: 'order_id\notp', 'default:order_id': '1', 'default:otp': '' });
          }
          return null;
        },
      },
    });
    await fireEvent.click(await find('runner-run'));
    const sheet = await find('prompt-dialog');
    const inputs = () => Array.from(sheet.querySelectorAll<HTMLInputElement>('[data-testid="prompt-input"] input, input[data-testid="prompt-input"]'));
    await waitFor(() => expect(inputs()).toHaveLength(2));
    for (const i of inputs()) await fireEvent.input(i, { target: { value: '42' } });
    await fireEvent.click(one('prompt-submit', sheet)!);
    await waitFor(() => expect(started).toHaveLength(2));
    expect(started[1]).not.toBe(started[0]);
    expect(optionsOf(await lastStart()).prompt_answers).toEqual({ order_id: '42', otp: '42' });
  });

  it('ac26_d_cancel_prompt_runs_nothing', async () => {
    await bootRunner({
      handlers: {
        run_start: (a: Json) => {
          started.push(a.runId);
          throw errorInfo('template.prompt_required', { keys: 'order_id', 'default:order_id': '1' });
        },
      },
    });
    await fireEvent.click(await find('runner-run'));
    await fireEvent.click(await find('prompt-cancel'));
    await settle(80);
    expect(started).toHaveLength(1);
    expect(document.querySelector('[role="alert"]')).toBeNull();
  });
});

// ---------------------------------------------------------------- AC-27 menu bridge

describe('runner menu bridge', () => {
  async function commandsSince(fn: () => Promise<void>): Promise<string[]> {
    const names = ['window_run_command', 'window_close', 'request_send', 'request_save', 'item_duplicate', 'window_open_runner', 'run_plan'];
    const before = await Promise.all(names.map(async (n) => (await callsOf(n)).length));
    await fn();
    await settle(60);
    const after = await Promise.all(names.map(async (n) => (await callsOf(n)).length));
    return names.filter((_, i) => after[i] !== before[i]);
  }

  it('ac27_a_request_commands_ignored', async () => {
    await bootRunner();
    await find('runner-run');
    for (const command of ['send', 'save', 'duplicate', 'run-collection']) {
      expect(await commandsSince(() => emit('menu://command', { command })), command).toEqual([]);
    }
  });

  it('ac27_b_app_commands_forwarded_and_close', async () => {
    await bootRunner();
    await find('runner-run');
    await emit('menu://command', { command: 'new-request' });
    await waitFor(async () => expect(await callsOf('window_run_command')).toHaveLength(1));
    expect((await callsOf('window_run_command'))[0].command).toBe('new-request');
    // The native menu's ⌘W accelerator reaches the Runner as `close-tab` (D59).
    await emit('menu://command', { command: 'close-tab' });
    await waitFor(async () => expect(await callsOf('window_close')).toHaveLength(1));
  });
});

// ---------------------------------------------------------------- AC-28 strings

describe('runner strings', () => {
  it('ac28_b_runner_keys_en_vi_parity', () => {
    expect(hasFile('en', 'runner.ftl') && hasFile('vi', 'runner.ftl')).toBe(true);
    const en = keys('en', 'runner.ftl');
    const vi = keys('vi', 'runner.ftl');
    expect(en.length).toBeGreaterThan(0);
    expect(new Set(vi)).toEqual(new Set(en));
    for (const k of en) {
      expect(k.startsWith('runner-'), k).toBe(true);
      expect(source('en', k)).not.toContain('\u2014');
      expect(source('vi', k)).not.toContain('\u2014');
    }
  });

  it('ac28_c_runner_strings_in_vi', async () => {
    await bootRunner({ lang: 'vi', dirty: [R.list] });
    const vi = text(await find('runner-unsaved-notice'));
    await bootRunner({ lang: 'en', dirty: [R.list] });
    const en = text(await find('runner-unsaved-notice'));
    expect(vi).not.toBe(en);
  });
});
