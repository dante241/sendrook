import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { RunReport } from '../../bindings';
import { setLang, t, tCode } from '../../i18n';
import { notify } from '../../stores/notify';
import { userSettings } from '../../../test/app-backend';
import { calls, emitEvent, mockCommands } from '../../../test/ipc-mock';
import RunnerWindow from '../../../RunnerWindow.svelte';
import * as fx from './runner-fixtures';

const dialog = vi.hoisted(() => ({ open: vi.fn(), save: vi.fn() }));
vi.mock('@tauri-apps/plugin-dialog', () => dialog);

const { LIST, GET, byId, all, text } = fx;
const itemRows = () => all('runner-item-row');
const states = () => itemRows().map((r) => r.dataset.state);

async function open(extra: Record<string, (a: any) => unknown> = {}) {
  mockCommands(
    fx.runnerHandlers(
      {
        plan: structuredClone(fx.TEAM_API_PLAN),
        dirty: [],
        env: fx.envSnapshot(),
      },
      extra,
    ) as never,
  );
  window.history.replaceState(null, '', '/?view=runner&target=workspace');
  render(RunnerWindow);
  await waitFor(() => expect(all('runner-order-row')).toHaveLength(5));
}

/** Clicks Run and delivers `Completed(report)` on the run's channel. */
async function ranWith(report: RunReport) {
  const before = calls('run_start').length;
  await fireEvent.click(byId('runner-run')!);
  await waitFor(() => expect(calls('run_start')).toHaveLength(before + 1));
  await emitEvent(`run://${fx.lastRunId(calls)}`, { Completed: report });
  await waitFor(() => expect(byId('runner-summary')).not.toBeNull());
}

/** Entries of the open Export menu. */
const menuEntries = () => Array.from(document.querySelectorAll<HTMLElement>('[role="option"], [role="menuitem"]'));

const FIXTURE = Object.values(
  import.meta.glob<{ installFixture(screen: string, theme: 'light' | 'dark'): Promise<void> }>('../../../dev/fixture.ts', {
    eager: true,
  }),
)[0]!;

describe('runner fixture screen', () => {
  it('d60_fixture_runner_reads_failed_2_with_31_passed_2_failed', async () => {
    const html = document.documentElement;
    window.history.replaceState(null, '', '/?fixture=runner&theme=light&lang=en');
    try {
      void FIXTURE.installFixture('runner', 'light').catch(() => undefined);
      await waitFor(() => expect(html.hasAttribute('data-fixture-ready') || html.hasAttribute('data-fixture-error')).toBe(true), {
        timeout: 8000,
      });
      expect(html.getAttribute('data-fixture-error')).toBeNull();
      await waitFor(() => expect(byId('runner-summary')).not.toBeNull());
      expect(text(byId('runner-filter-failed'))).toMatch(/\b2\b/);
      expect(text(byId('runner-summary'))).toContain('31 passed');
      expect(text(byId('runner-summary'))).toContain('2 failed');
    } finally {
      for (const attr of [...html.getAttributeNames()]) {
        if (attr.startsWith('data-') || attr === 'lang' || attr === 'class' || attr === 'style') html.removeAttribute(attr);
      }
      document.body.innerHTML = '';
    }
  }, 60_000);
});

beforeEach(() => {
  dialog.save.mockReset();
  notify.clear();
  setLang('en');
});

afterEach(() => {
  cleanup();
  window.history.replaceState(null, '', '/');
});

describe('runner results', () => {
  it('ac23_a_toolbar_title_subtitle_and_failed_count', async () => {
    await open();
    await ranWith(fx.TEAM_API_REPORT);
    const body = text(document.body);
    expect(body).toContain('Run “Team API”');
    expect(body).toContain('Finished 23:12 · 4.8 s · 3 iterations');
    expect(byId('runner-filter-all')).not.toBeNull();
    expect(text(byId('runner-filter-failed'))).toMatch(/\b2\b/);
  });

  it('ac23_b_summary_counts_avg_and_ratio_bar', async () => {
    await open();
    await ranWith(fx.TEAM_API_REPORT);
    const s = byId('runner-summary')!;
    expect(text(s)).toContain('31 passed');
    expect(text(s)).toContain('2 failed');
    expect(text(s)).toMatch(/avg 198\s?ms/);
    expect(s.querySelector('[role="img"]')?.getAttribute('aria-label')).toMatch(/^(94|93\.9) percent passed$/);
    // Edge: no test at all and no item error → fully passed.
    await ranWith(fx.runReport([fx.runIteration(0, [fx.runItem(LIST, 100, { tests: [] })])]));
    expect(byId('runner-summary')!.querySelector('[role="img"]')?.getAttribute('aria-label')).toBe('100 percent passed');
  });

  it('ac23_c_iteration_rows_open_close_data_and_tests', async () => {
    await open();
    await ranWith(fx.TEAM_API_REPORT);
    const its = all('runner-iteration-row');
    expect(its.map((r) => r.dataset.index)).toEqual(['0', '1', '2']);
    expect(text(its[0])).toContain('Iteration 1');
    expect(text(its[0])).toContain('customer = initech');
    expect(text(its[0])).toContain('11/11');
    expect(text(its[1])).toContain('Iteration 2');
    expect(text(its[1])).toContain('customer = acme');
    expect(text(its[1])).toContain('9/11');
    // As in the mockup only iteration 2 is open: its four requests.
    expect(itemRows()).toHaveLength(4);
    const get = itemRows().find((r) => r.dataset.state === 'failed')!;
    for (const part of ['GET', 'Get order', '404', '96 ms', '0/2']) expect(text(get)).toContain(part);
    expect(states()).toEqual(['passed', 'passed', 'passed', 'failed']);
    await fireEvent.click(its[0]);
    await waitFor(() => expect(itemRows()).toHaveLength(8));
    await fireEvent.click(all('runner-iteration-row')[1]);
    await waitFor(() => expect(itemRows()).toHaveLength(4));
  });

  it('ac23_d_item_error_shows_the_translated_diagnostic_instead_of_status', async () => {
    await open();
    const error = {
      code: 'http.timeout',
      args: { ms: '30000' },
      message: 'timed out',
    };
    const failed = fx.runItem(LIST, 30000, {
      status: null,
      reason: null,
      outcome: 'error',
      tests: [],
      sent: null,
      error,
    });
    await ranWith(fx.runReport([fx.runIteration(0, [failed])]));
    const row = itemRows().find((r) => r.dataset.state === 'error')!;
    expect(text(row)).toContain(tCode('http.timeout', { ms: '30000' }));
  });

  it('ac23_e_failed_filter_keeps_not_passed_items_and_their_iterations', async () => {
    await open();
    await ranWith(fx.TEAM_API_REPORT);
    await fireEvent.click(byId('runner-filter-failed')!);
    await waitFor(() => expect(all('runner-iteration-row').map((r) => r.dataset.index)).toEqual(['1', '2']));
    expect(states().length).toBeGreaterThan(0);
    expect(states()).not.toContain('passed');
    expect(states()).toContain('failed');
    await fireEvent.click(byId('runner-filter-all')!);
    await waitFor(() => expect(all('runner-iteration-row')).toHaveLength(3));
    // A run with nothing failed: the Failed view is empty.
    await ranWith(fx.runReport([fx.runIteration(0, [fx.runItem(GET, 90)])]));
    await fireEvent.click(byId('runner-filter-failed')!);
    await waitFor(() => expect(byId('runner-failed-empty')).not.toBeNull());
    expect(itemRows()).toHaveLength(0);
  });

  it('a request the run skipped by kind shows as skipped: no check, not failed, out of the Failed view', async () => {
    await open();
    const warning = { code: 'run.kind_skipped', args: { kind: 'WebSocket' }, message: 'skipped' };
    const skipped = fx.runItem(GET, 0, { status: null, reason: null, tests: [], sent: null, warnings: [warning] });
    await ranWith(fx.runReport([fx.runIteration(0, [fx.runItem(LIST, 90), skipped])]));
    expect(states()).toEqual(['passed', 'skipped']);
    const row = itemRows()[1];
    expect(row.querySelector('.mark')?.getAttribute('aria-label')).toBe(t('runner-item-skipped'));
    expect(row.querySelector('svg')).toBeNull();
    expect(text(row)).toContain(tCode('run.kind_skipped', { kind: 'WebSocket' }));
    expect(text(byId('runner-filter-failed'))).toMatch(/\b0\b/);
    await fireEvent.click(byId('runner-filter-failed')!);
    await waitFor(() => expect(byId('runner-failed-empty')).not.toBeNull());
  });

  it('ac23_f_empty_state_before_any_run', async () => {
    await open();
    expect(text(byId('runner-empty'))).toContain('Run to see results');
    expect(byId('runner-summary')).toBeNull();
  });
});

describe('runner export', () => {
  const HTML_NAME = 'team-api-20261212-161230.html';

  /** Runs once, opens `Export ▾` and picks its third entry (HTML report). */
  async function pickHtml() {
    await open({ run_report_name: () => HTML_NAME });
    await ranWith(fx.TEAM_API_REPORT);
    await fireEvent.click(byId('runner-export')!);
    await waitFor(() => expect(menuEntries()).toHaveLength(3));
    await fireEvent.click(menuEntries()[2]);
  }

  it('ac24_a_export_menu_lists_junit_json_and_html_report_in_order', async () => {
    await open();
    await ranWith(fx.TEAM_API_REPORT);
    await fireEvent.click(byId('runner-export')!);
    await waitFor(() =>
      expect(menuEntries().map((e) => text(e))).toEqual([
        t('runner-export-junit'),
        t('runner-export-json'),
        t('runner-export-html'),
      ]),
    );
  });

  it('ac24_b_html_pick_names_saves_with_html_filter_then_exports', async () => {
    dialog.save.mockResolvedValue('/tmp/out/run.html');
    await pickHtml();
    await waitFor(() => expect(calls('run_export')).toHaveLength(1));
    expect(calls('run_report_name')).toEqual([{ kind: 'html' }]);
    const opts = dialog.save.mock.calls[0][0];
    expect(opts.defaultPath).toBe(HTML_NAME);
    expect(opts.filters[0].extensions).toEqual(['html']);
    expect(calls('run_export')).toEqual([{ kind: 'html', path: '/tmp/out/run.html' }]);
  });

  it('ac24_c_cancelled_save_does_not_export', async () => {
    dialog.save.mockResolvedValue(null);
    await pickHtml();
    await waitFor(() => expect(dialog.save).toHaveBeenCalledTimes(1));
    await new Promise((r) => setTimeout(r, 20));
    expect(calls('run_export')).toHaveLength(0);
  });

  it('ac25_a_json_entry_saves_the_json_report', async () => {
    dialog.save.mockResolvedValue('/tmp/out/run.json');
    await open();
    await ranWith(fx.TEAM_API_REPORT);
    await fireEvent.click(byId('runner-export')!);
    await waitFor(() => expect(menuEntries()).toHaveLength(3));
    await fireEvent.click(menuEntries()[1]);
    await waitFor(() => expect(calls('run_export')).toHaveLength(1));
    expect(calls('run_report_name')).toEqual([{ kind: 'json' }]);
    expect(JSON.stringify(dialog.save.mock.calls[0])).toContain('team-api-20261212-161230.json');
    expect(calls('run_export')[0]).toEqual({
      kind: 'json',
      path: '/tmp/out/run.json',
    });
  });

  it('ac25_c_export_disabled_before_a_report', async () => {
    await open();
    const exp = byId('runner-export')!;
    expect((exp as HTMLButtonElement).disabled || exp.getAttribute('aria-disabled') === 'true').toBe(true);
  });
});

describe('runner strings', () => {
  it('ac28_c_runner_results_strings_follow_the_language', async () => {
    await open({
      settings_get: () => ({ settings: userSettings('vi'), revision: 0 }),
    });
    await waitFor(() => expect(text(byId('runner-empty'))).not.toContain('Run to see results'));
    const vi = [text(byId('runner-empty')), text(byId('runner-run'))];
    cleanup();
    await open();
    await waitFor(() => expect(text(byId('runner-empty'))).toContain('Run to see results'));
    const en = [text(byId('runner-empty')), text(byId('runner-run'))];
    expect(vi[0]).not.toBe(en[0]);
    expect(vi[1]).not.toBe(en[1]);
  });
});
