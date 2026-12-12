import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { RunReport } from '../../bindings';
import { setLang, tCode } from '../../i18n';
import { notify } from '../../stores/notify';
import { calls, emitEvent, mockCommands } from '../../../test/ipc-mock';
import RunnerWindow from '../../../RunnerWindow.svelte';
import * as fx from './runner-fixtures';

const dialog = vi.hoisted(() => ({ open: vi.fn(), save: vi.fn() }));
vi.mock('@tauri-apps/plugin-dialog', () => dialog);

const { LIST, GET, byId, all, text } = fx;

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

async function ranWith(report: RunReport) {
  const before = calls('run_start').length;
  await fireEvent.click(byId('runner-run')!);
  await waitFor(() => expect(calls('run_start')).toHaveLength(before + 1));
  await emitEvent(`run://${fx.lastRunId(calls)}`, { Completed: report });
  await waitFor(() => expect(byId('runner-summary')).not.toBeNull());
}

/** Runs the mockup's run and picks `GET Get order` of iteration 2; returns the detail card. */
async function failedGetDetail(extra: Record<string, (a: any) => unknown> = {}): Promise<HTMLElement> {
  await open(extra);
  await ranWith(fx.TEAM_API_REPORT);
  await fireEvent.click(all('runner-item-row').find((r) => r.dataset.state === 'failed')!);
  return waitFor(() => byId('runner-detail')!);
}

const inCard = (card: HTMLElement, id: string) => Array.from(card.querySelectorAll<HTMLElement>(`[data-testid="${id}"]`));

beforeEach(() => {
  notify.clear();
  setLang('en');
});

afterEach(() => {
  cleanup();
  window.history.replaceState(null, '', '/');
});

describe('runner detail', () => {
  it('ac24_a_detail_card_title_wire_line_failed_tests_and_console', async () => {
    const card = await failedGetDetail();
    expect(text(card)).toContain('Get order · iteration 2');
    expect(text(card)).toContain('GET https://staging.cv.local/orders/{{orderId}} → 404 Not Found');
    const tests = inCard(card, 'runner-detail-test');
    expect(tests).toHaveLength(2);
    expect(text(tests[0])).toContain('Status == 200');
    expect(text(tests[0])).toContain(tCode('assert.mismatch', fx.MISMATCH.args));
    expect(text(tests[1])).toContain('$.order.id matches {{orderId}}');
    expect(text(tests[1])).toContain(tCode('assert.no_match', fx.NO_MATCH.args));
    const console = text(inCard(card, 'runner-detail-console')[0] ?? null);
    expect(console).toContain('console:');
    expect(console).toContain(fx.CONSOLE_LINE);
  });

  it('ac24_a_failed_test_without_reason_shows_its_error', async () => {
    await open();
    const failed = fx.testResult('pm.test order', null);
    const item = fx.runItem(LIST, 120, {
      outcome: 'failed',
      tests: [
        {
          ...failed,
          passed: false,
          error: 'boom from script',
          source: 'script',
        },
      ],
    });
    await ranWith(fx.runReport([fx.runIteration(0, [item])]));
    await fireEvent.click(all('runner-item-row').find((r) => r.dataset.state === 'failed')!);
    const card = await waitFor(() => byId('runner-detail')!);
    const tests = inCard(card, 'runner-detail-test');
    expect(tests).toHaveLength(1);
    expect(text(tests[0])).toContain('pm.test order');
    expect(text(tests[0])).toContain('boom from script');
  });

  it('ac24_b_open_request_reveals_it_in_the_main_window', async () => {
    const card = await failedGetDetail();
    await fireEvent.click(inCard(card, 'runner-open-request')[0]!);
    await waitFor(() => expect(calls('window_reveal_request')).toEqual([{ requestId: GET }]));
    await new Promise((r) => setTimeout(r, 30));
    expect(calls('window_open')).toHaveLength(0);
  });

  it('ac24_c_without_a_main_window_open_request_opens_one', async () => {
    const card = await failedGetDetail({ window_reveal_request: () => false });
    await fireEvent.click(inCard(card, 'runner-open-request')[0]!);
    await waitFor(() => expect(calls('window_open')).toHaveLength(1));
    expect(calls('window_open')[0]).toEqual({
      target: { type: 'request', request_id: GET },
    });
  });

  it('ac24_d_show_sent_request_sheet_masked_and_disabled_without_sent', async () => {
    const card = await failedGetDetail();
    await fireEvent.click(inCard(card, 'runner-show-sent')[0]!);
    const sheet = await waitFor(() => byId('runner-sent-sheet')!);
    expect(text(sheet)).toContain('https://staging.cv.local/orders');
    expect(text(sheet)).toContain('Authorization');
    expect(text(sheet)).toContain('Bearer ***');
    cleanup();

    await open();
    const error = { code: 'http.timeout', args: { ms: '1' }, message: 'x' };
    await ranWith(
      fx.runReport([
        fx.runIteration(0, [
          fx.runItem(LIST, 1, {
            sent: null,
            status: null,
            outcome: 'error',
            tests: [],
            error,
          }),
        ]),
      ]),
    );
    await fireEvent.click(all('runner-item-row')[0]!);
    const button = await waitFor(() => byId('runner-show-sent')!);
    expect((button as HTMLButtonElement).disabled || button.getAttribute('aria-disabled') === 'true').toBe(true);
  });
});
