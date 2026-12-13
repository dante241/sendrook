// M6B LoadTest window: setup bar and `load_check` (AC-11), run states (AC-12), stat tiles and chart
// (AC-13), `Export ▾` (AC-10.f) and the vi window (AC-20.d), booted through `?view=loadtest` over the
// mocked IPC of `./helpers.ts`.
//
// | Clause       | Tests |
// | AC-10.f      | ac10_f_* |
// | AC-11.a–e    | ac11_* |
// | AC-12.a–d    | ac12_* |
// | AC-13.a–e    | ac13_* |
// | AC-20.c, d   | ac20_* |

import { fireEvent, waitFor } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import {
  AXIS,
  L,
  bootLoadTest,
  byTestId,
  callsOf,
  contextAction,
  emit,
  errorInfo,
  fieldInput,
  find,
  hasErr,
  hhmm,
  load,
  loadReport,
  menuEntries,
  one,
  plan,
  ranWith,
  remoteWarning,
  listenedAtStart,
  settle,
  start,
  started,
  startedRuns,
  text,
  tick,
  totals,
  tr,
  typeField,
  type Json,
} from './helpers';
import { mustRead, uiSources } from '../m4r/helpers';

const dialog = vi.hoisted(() => ({
  open: vi.fn(),
  save: vi.fn(),
  ask: vi.fn(),
  message: vi.fn(),
  confirm: vi.fn(),
}));
vi.mock('@tauri-apps/plugin-dialog', () => dialog);

beforeEach(() => {
  for (const f of Object.values(dialog)) f.mockReset();
});

const FIELDS = ['vus', 'rps', 'duration', 'ramp_up'];
const values = () => FIELDS.map((f) => fieldInput(f).value);
const subtitle = () => document.body.textContent ?? '';

describe('setup bar', () => {
  it('ac11_a_defaults_then_saved_test_fills_the_setup', async () => {
    await bootLoadTest();
    expect(values()).toEqual(['10', '', '30s', '0s']);
    expect(document.body.textContent).toContain('Staging');
    const tests = await find('loadtest-sidebar-tests');
    const row = Array.from(tests.querySelectorAll<HTMLElement>('*')).find((e) => text(e) === 'Checkout spike')!;
    expect(row).toBeTruthy();
    await fireEvent.click(row);
    await waitFor(() => expect(values()).toEqual(['50', '200', '2m', '30s']));
    expect(byTestId('loadtest-sidebar-tests').length).toBe(1);
    expect(document.body.textContent).toContain('Checkout spike');
  });

  it('ac11_b_field_error_marks_only_that_field', async () => {
    const err = errorInfo('load.cap_exceeded', { field: 'vus', max: '100' });
    await bootLoadTest({
      check: () => {
        throw err;
      },
    });
    await typeField('vus', '101');
    await waitFor(() => expect(hasErr('vus')).toBe(true), { timeout: 2000 });
    let help: Element | null = null;
    for (let el: Element | null = one('loadtest-field-vus'); el && !help; el = el.parentElement) help = el.querySelector('.help');
    expect(text(help)).toBe(tr('en', 'load-cap_exceeded', { field: 'vus', max: '100' }));
    for (const f of ['rps', 'duration', 'ramp_up']) expect(hasErr(f), f).toBe(false);
  });

  it('ac11_c_remote_badge_follows_the_check_warnings', async () => {
    let warnings: Json[] = [remoteWarning()];
    await bootLoadTest({ check: () => plan(warnings) });
    const badge = await find('loadtest-remote', document, 2000);
    expect(badge.matches('.st.warn')).toBe(true);
    expect(text(badge)).toBe('Target is not localhost');
    warnings = [];
    await typeField('duration', '1m');
    await waitFor(() => expect(one('loadtest-remote')).toBeNull(), {
      timeout: 2000,
    });
  });

  it('ac11_d_typing_quickly_checks_once', async () => {
    await bootLoadTest();
    await settle(400);
    const before = (await callsOf('load_check')).length;
    for (const v of ['1', '12', '123']) {
      await typeField('vus', v);
      await settle(50);
    }
    await settle(450);
    expect((await callsOf('load_check')).length).toBe(before + 1);
  });

  it('ac11_e_save_and_delete_saved_tests', async () => {
    await bootLoadTest();
    const save = Array.from(document.querySelectorAll<HTMLElement>('button')).find((b) => b.getAttribute('aria-label') === 'Save…');
    expect(save, 'Save… button').toBeTruthy();
    await fireEvent.click(save!);
    const sheet = await waitFor(() => {
      const d = document.querySelector<HTMLElement>('[role="dialog"]');
      if (!d) throw new Error('no name sheet');
      return d;
    });
    const name = sheet.querySelector('input') as HTMLInputElement;
    await fireEvent.input(name, { target: { value: 'Orders smoke' } });
    await fireEvent.click(sheet.querySelector<HTMLElement>('.btn.def')!);
    await waitFor(async () => expect(await callsOf('load_test_save')).toHaveLength(1));
    const saved = (await callsOf('load_test_save'))[0].test;
    expect(saved.name).toBe('Orders smoke');
    expect(saved.target).toEqual({ kind: 'item', id: L.orders });
    expect(saved.spec).toMatchObject({
      vus: '10',
      rps: '',
      duration: '30s',
      ramp_up: '0s',
    });

    const tests = await find('loadtest-sidebar-tests');
    const row = Array.from(tests.querySelectorAll<HTMLElement>('*')).find((e) => text(e) === 'Login soak')!;
    await contextAction(row, 'Delete');
    await waitFor(async () => expect((await callsOf('load_test_delete')).map((c: Json) => c.id)).toEqual([L.soak]));
    await emit('settings://changed', {
      settings: { load_tests: [] },
      revision: 2,
    });
    await waitFor(async () => expect((await callsOf('load_test_list')).length).toBeGreaterThan(1));
  });
});

describe('run states', () => {
  it('ac12_a_empty_before_the_first_run', async () => {
    await bootLoadTest();
    expect(await find('loadtest-empty')).toBeTruthy();
    expect(one('loadtest-stats')).toBeNull();
    expect(one('loadtest-chart')).toBeNull();
  });

  it('ac12_b_listens_first_then_shows_stop_and_progress', async () => {
    await bootLoadTest();
    const ipc = await load<Json>('test/ipc-mock.ts');
    const id = await start();
    expect(listenedAtStart).toEqual([true]);
    expect(ipc.listenerTargets(`load://${id}`).length).toBeGreaterThan(0);
    await find('loadtest-stop');
    expect(one('loadtest-start')).toBeNull();
    for (const f of FIELDS) expect(fieldInput(f).disabled, f).toBe(true);
    await emit(`load://${id}`, started());
    await emit(`load://${id}`, tick(41_000));
    await waitFor(() => expect(subtitle()).toContain('running 0:42 / 2:00'));
  });

  it('ac12_c_stop_cancels_and_completion_shows_finished_or_stopped', async () => {
    await bootLoadTest();
    const id = await start();
    await fireEvent.click(await find('loadtest-stop'));
    await waitFor(async () => expect(await callsOf('load_cancel')).toHaveLength(1));
    await emit(`load://${id}`, { Completed: loadReport() });
    await find('loadtest-start');
    expect(subtitle()).toContain(`finished ${hhmm(loadReport().finished_unix_ms)}`);

    const again = await start();
    await emit(`load://${again}`, {
      Completed: loadReport({ cancelled: true }),
    });
    await find('loadtest-start');
    expect(subtitle()).toContain(`stopped ${hhmm(loadReport().finished_unix_ms)}`);
  });

  it('ac12_d_start_error_shows_a_card_and_keeps_the_last_result', async () => {
    let fail = false;
    await bootLoadTest({
      handlers: {
        load_start: (a: Json) => {
          if (fail) throw errorInfo('env.not_found', { name: 'Nope' });
          startedRuns.push(a.runId ?? a.run_id);
          return null;
        },
      },
    });
    await ranWith();
    fail = true;
    await fireEvent.click(await find('loadtest-start'));
    await waitFor(() => expect(byTestId('error-card').some((c) => c.dataset.code === 'env.not_found')).toBe(true));
    expect(await find('loadtest-start')).toBeTruthy();
    expect(one('loadtest-stop')).toBeNull();
    expect(one('loadtest-empty')).toBeNull();
    expect(one('loadtest-stats')).toBeTruthy();
    for (const f of FIELDS) expect(fieldInput(f).disabled, f).toBe(false);
  });
});

/** Whether `el` or an ancestor below `stats` carries the `--err` tint (class `err` or an inline `--err`). */
function colored(stats: Element, el: Element | null): boolean {
  if (!el || el === stats) return false;
  return /--err/.test(el.getAttribute('style') ?? '') || el.classList.contains('err') || colored(stats, el.parentElement);
}

describe('stats and chart', () => {
  it('ac13_a_tiles_round_and_color_errors', async () => {
    await bootLoadTest();
    await ranWith();
    const stats = await find('loadtest-stats');
    for (const want of ['120 ms', '410 ms', '880 ms', '196 /s', '0.4%']) expect(text(stats)).toContain(want);
    const errTile = Array.from(stats.querySelectorAll<HTMLElement>('*'))
      .filter((e) => text(e).includes('0.4%'))
      .at(-1)!;
    expect(colored(stats, errTile)).toBe(true);
  });

  it('ac13_a_zero_error_rate_is_not_colored', async () => {
    await bootLoadTest();
    await ranWith(loadReport({ totals: totals({ error_rate: 0, errors: 0 }) }));
    const stats = await find('loadtest-stats');
    const clean = Array.from(stats.querySelectorAll<HTMLElement>('*'))
      .filter((e) => /(^|\s)0(\.0)?%/.test(text(e)))
      .at(-1)!;
    expect(clean).toBeTruthy();
    expect(colored(stats, clean)).toBe(false);
  });

  it('ac13_b_chart_scale_maps_values_and_times', async () => {
    const { chartY, chartX } = await load<Json>('lib/ui/chart-scale.ts');
    expect(chartY(750, AXIS)).toBe(70);
    expect(chartY(0, AXIS)).toBe(220);
    expect(chartY(1000, AXIS)).toBe(20);
    const left = chartX(0, 120_000);
    const right = chartX(120_000, 120_000);
    expect(right).toBeGreaterThan(left);
    expect(chartX(60_000, 120_000)).toBeCloseTo((left + right) / 2, 5);
    expect(chartX(0, 30_000)).toBe(left);
    expect(chartX(30_000, 30_000)).toBe(right);
  });

  it('ac13_c_three_series_grid_and_labels', async () => {
    await bootLoadTest();
    await ranWith();
    const chart = await find('loadtest-chart');
    const paths = byTestId('loadtest-chart-series', chart).filter((e) => e.tagName.toLowerCase() === 'path');
    expect(paths).toHaveLength(3);
    const styles = paths.map((p) => p.getAttribute('style') ?? '').join(' ');
    for (const token of ['var(--accent)', 'var(--post)', 'var(--err)']) expect(styles).toContain(token);
    expect(byTestId('loadtest-chart-gridline', chart)).toHaveLength(4);
    const labels = Array.from(chart.querySelectorAll('text')).map((t) => text(t));
    for (const l of ['1 s', '750', '500', '250', '0:00', '2:00']) expect(labels).toContain(l);
  });

  it('ac13_d_accessible_name_and_no_series_without_buckets', async () => {
    await bootLoadTest();
    await ranWith();
    const chart = await find('loadtest-chart');
    expect(chart.getAttribute('role')).toBe('img');
    const label = chart.getAttribute('aria-label') ?? '';
    for (const ms of ['120', '410', '880']) expect(label).toContain(ms);
    expect(label).not.toContain('loadtest-chart-label');
  });

  it('ac13_d_no_buckets_draws_only_the_grid', async () => {
    await bootLoadTest();
    await ranWith(loadReport({ buckets: [] }));
    const empty = await find('loadtest-chart');
    expect(byTestId('loadtest-chart-series', empty).flatMap((s) => Array.from(s.querySelectorAll('path')))).toHaveLength(0);
    expect(byTestId('loadtest-chart-gridline', empty)).toHaveLength(4);
  });

  it('ac13_e_only_app_icon_and_line_chart_draw_svg', () => {
    const scanned = [
      ...uiSources('src/lib/components', /\.svelte$/),
      ...uiSources('src/lib/ui', /\.svelte$/),
      ...uiSources('src', /^src\/[^/]+\.svelte$/),
    ];
    expect(scanned.some(([p]) => p === 'src/LoadTestWindow.svelte')).toBe(true);
    const drawing = scanned
      .filter(([, s]) => /<svg\b/.test(s))
      .map(([p]) => p)
      .sort();
    expect(drawing).toEqual(['src/lib/ui/AppIcon.svelte', 'src/lib/ui/LineChart.svelte']);
    const guard = mustRead('app/ui/src/lib/styles/no-inline-svg.test.ts');
    for (const glob of ['/src/lib/components/**/*.svelte', '/src/lib/ui/**/*.svelte', '/src/*.svelte']) expect(guard).toContain(glob);
  });
});

describe('export', () => {
  it('ac10_f_export_menu_two_kinds_name_dialog_and_cancel', async () => {
    dialog.save.mockResolvedValueOnce('/tmp/out/r.html').mockResolvedValueOnce(null);
    await bootLoadTest();
    await ranWith();
    await fireEvent.click(await find('loadtest-export'));
    await waitFor(() => expect(one('loadtest-export-html')).toBeTruthy());
    expect(one('loadtest-export-json')).toBeTruthy();
    expect(menuEntries().length).toBe(2);
    await fireEvent.click(one('loadtest-export-html')!);
    await waitFor(async () => expect(await callsOf('load_export')).toHaveLength(1));
    expect((await callsOf('load_report_name')).map((c: Json) => c.kind)).toEqual(['html']);
    const options = dialog.save.mock.calls[0][0] as Json;
    expect(options.defaultPath).toContain('orders-load-20261213-231500.html');
    expect(options.filters[0].extensions).toEqual(['html']);
    const call = (await callsOf('load_export'))[0];
    expect([call.kind, call.path]).toEqual(['html', '/tmp/out/r.html']);

    await fireEvent.click(await find('loadtest-export'));
    await waitFor(() => expect(one('loadtest-export-json')).toBeTruthy());
    await fireEvent.click(one('loadtest-export-json')!);
    await waitFor(() => expect(dialog.save).toHaveBeenCalledTimes(2));
    expect((dialog.save.mock.calls[1][0] as Json).filters[0].extensions).toEqual(['json']);
    await settle(50);
    expect(await callsOf('load_export')).toHaveLength(1);
  });
});

describe('i18n', () => {
  it('ac20_c_no_hardcoded_guard_scans_the_new_components', () => {
    // The guard globs `/src/**/*.svelte`; the new files must exist under it to be scanned.
    const guard = mustRead('app/ui/src/lib/i18n/no-hardcoded.test.ts');
    expect(guard).toContain("'/src/**/*.svelte'");
    expect(uiSources('src/lib/components/loadtest', /\.svelte$/).length).toBeGreaterThan(0);
    expect(uiSources('src/lib/components/monitors', /\.svelte$/).length).toBeGreaterThan(0);
    mustRead('app/ui/src/LoadTestWindow.svelte');
    mustRead('app/ui/src/lib/ui/LineChart.svelte');
  });

  it('ac20_d_loadtest_window_in_vi', async () => {
    await bootLoadTest({ lang: 'vi' });
    const vus = tr('vi', 'loadtest-setup-vus');
    expect(vus).not.toBe(tr('en', 'loadtest-setup-vus'));
    expect(document.body.textContent).toContain(vus);
  });
});
