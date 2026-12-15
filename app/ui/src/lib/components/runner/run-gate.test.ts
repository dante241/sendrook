import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { RunReport } from '../../bindings';
import { setLang, tCode } from '../../i18n';
import { notify } from '../../stores/notify';
import { calls, emitEvent, listenerTargets, mockCommands } from '../../../test/ipc-mock';
import RunnerWindow from '../../../RunnerWindow.svelte';
import * as fx from './runner-fixtures';

const dialog = vi.hoisted(() => ({ open: vi.fn(), save: vi.fn() }));
vi.mock('@tauri-apps/plugin-dialog', () => dialog);

const { LOGIN, ORDERS, byId, all, text, check } = fx;
type Handler = (a: any) => unknown;
const runBtn = () => byId('runner-run')!;
/** The element `id`, throwing while it is not rendered yet so `waitFor` keeps waiting for it. */
const shown = (id: string): HTMLElement => {
  const el = byId(id);
  if (!el) throw new Error(`${id} not rendered`);
  return el;
};
const isDisabled = (el: HTMLElement | null) =>
  !!el && ((el as HTMLButtonElement).disabled || el.getAttribute('aria-disabled') === 'true');
const alertText = () => text(document.querySelector('[role="alert"]'));
const settle = () => new Promise((r) => setTimeout(r, 40));

async function open(extra: Record<string, Handler> = {}) {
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

/** Clicks Run; returns the `run_id` of the new `run_start` call. */
async function start(): Promise<string> {
  const before = calls('run_start').length;
  await fireEvent.click(runBtn());
  await waitFor(() => expect(calls('run_start')).toHaveLength(before + 1));
  return fx.lastRunId(calls);
}

const send = (id: string, progress: unknown) => emitEvent(`run://${id}`, progress);
const finish = (id: string, report: RunReport) => send(id, { Completed: report });
/** `run_start` failing with `error` the first `times` calls, then starting. */
const refuse = (error: unknown, times = 1): Handler => {
  let left = times;
  return () => {
    if (left-- > 0) throw error;
    return null;
  };
};
const trustRequired = {
  code: 'workspace.trust_required',
  message: 'trust',
  detail: {
    name: 'Team API',
    total: '2',
    collection: 'true',
    folders: '0',
    requests: '1',
    origin: 'folder',
  },
};

beforeEach(() => {
  notify.clear();
  setLang('en');
});

afterEach(() => {
  cleanup();
  window.history.replaceState(null, '', '/');
});

describe('runner runs', () => {
  it('ac21_a_listener_on_the_run_channel_exists_before_run_start_with_the_same_run_id', async () => {
    const heard: number[] = [];
    await open({ run_start: ({ runId }) => (heard.push(listenerTargets(`run://${runId}`).length), null) });
    const id = await start();
    expect(heard).toHaveLength(1);
    expect(heard[0]).toBeGreaterThan(0);
    expect(listenerTargets(`run://${id}`).length).toBeGreaterThan(0);
  });

  it('ac22_a_stop_calls_run_cancel_once_and_never_run_start_again', async () => {
    await open();
    await start();
    await waitFor(() => expect(runBtn().dataset.state).toBe('running'));
    await fireEvent.click(runBtn());
    await waitFor(() => expect(calls('run_cancel')).toHaveLength(1));
    await settle();
    expect(calls('run_cancel')).toHaveLength(1);
    expect(calls('run_start')).toHaveLength(1);
  });

  it('ac21_a_failed_progress_ends_the_run_with_an_error_card', async () => {
    await open();
    const id = await start();
    await waitFor(() => expect(runBtn().dataset.state).toBe('running'));
    const error = { code: 'run.data_empty', message: 'empty', detail: { path: '/w/customers.csv' } };
    await send(id, { Failed: error });
    await waitFor(() => expect(runBtn().dataset.state).toBe('idle'));
    expect(['Run', 'Run Again']).toContain(text(runBtn()));
    await waitFor(() => expect(alertText()).toContain(tCode('run.data_empty', error.detail)));
  });

  it('ac21_d_progress_running_row_stop_then_run_again', async () => {
    await open();
    expect(text(runBtn())).toBe('Run');
    const id = await start();
    await waitFor(() => expect(runBtn().dataset.state).toBe('running'));
    expect(text(runBtn())).toBe('Stop');
    await send(id, { Event: { kind: 'started', total: 8 } });
    await send(id, {
      Event: {
        kind: 'request_started',
        iteration: 0,
        index: 0,
        request_id: LOGIN,
        name: 'Login',
      },
    });
    const sending = await waitFor(() => {
      const row = all('runner-item-row').find((r) => r.dataset.state === 'running');
      expect(row).toBeTruthy();
      return row!;
    });
    expect(sending.querySelector('[data-testid="runner-spinner"]')).not.toBeNull();
    await send(id, {
      Event: {
        kind: 'request_done',
        iteration: 0,
        index: 0,
        item: fx.runItem(LOGIN, 100),
      },
    });
    await waitFor(() => expect(text(byId('runner-progress'))).toContain('1/8'));
    const login = all('runner-item-row').find((r) => r.textContent?.includes('Login'))!;
    expect(login.dataset.state).toBe('passed');
    expect(login.querySelector('[data-testid="runner-spinner"]')).toBeNull();
    await finish(id, fx.TEAM_API_REPORT);
    await waitFor(() => expect(runBtn().dataset.state).toBe('idle'));
    expect(text(runBtn())).toBe('Run Again');
  });

  it('ac21_e_nothing_ticked_disables_run', async () => {
    await open();
    for (const item of fx.TEAM_API_ITEMS) await fireEvent.click(check(item.id));
    await waitFor(() => expect(isDisabled(runBtn())).toBe(true));
  });

  it('ac21_a_listener_before_run_start_dropped_on_a_synchronous_error', async () => {
    let heard = 0;
    await open({
      run_start: ({ runId }) => {
        heard = listenerTargets(`run://${runId}`).length;
        throw { code: 'run.busy', message: 'busy', detail: {} };
      },
    });
    const id = await start();
    expect(heard).toBeGreaterThan(0);
    await waitFor(() => expect(listenerTargets(`run://${id}`)).toHaveLength(0));
    await waitFor(() => expect(alertText()).toContain(tCode('run.busy')));
    expect(runBtn().dataset.state).toBe('idle');
  });

  it('ac22_a_stop_cancels_and_shows_the_cancelled_banner', async () => {
    await open();
    const id = await start();
    await waitFor(() => expect(runBtn().dataset.state).toBe('running'));
    await fireEvent.click(runBtn());
    await waitFor(() => expect(calls('run_cancel')).toHaveLength(1));
    await finish(
      id,
      fx.runReport([fx.runIteration(0, [fx.runItem(LOGIN, 100)])], {
        cancelled: true,
      }),
    );
    await waitFor(() => expect(byId('runner-banner')?.dataset.kind).toBe('cancelled'));
  });

  it('ac22_b_bail_stopped_banner_and_report_error_banner_with_card', async () => {
    await open();
    await finish(
      await start(),
      fx.runReport([fx.runIteration(0, [fx.runItem(LOGIN, 100)])], {
        stopped: true,
      }),
    );
    await waitFor(() => expect(byId('runner-banner')?.dataset.kind).toBe('stopped'));
    const error = {
      code: 'run.data_empty',
      args: { path: '/w/customers.csv' },
      message: 'empty',
    };
    await finish(await start(), fx.runReport([], { error }));
    await waitFor(() => expect(byId('runner-banner')?.dataset.kind).toBe('error'));
    expect(alertText()).toContain(tCode('run.data_empty', error.args));
  });

  it('ac22_c_requests_left_unsent_show_dimmed_not_run', async () => {
    await open();
    await finish(
      await start(),
      fx.runReport([fx.runIteration(0, [fx.runItem(LOGIN, 100)])], {
        cancelled: true,
      }),
    );
    await waitFor(() => expect(all('runner-item-row').filter((r) => r.dataset.state === 'not-run')).toHaveLength(3));
    for (const r of all('runner-item-row').filter((x) => x.dataset.state === 'not-run')) expect(text(r)).toContain('not run');
  });

  it('d57_retarget_while_running_keep_or_stop_and_switch', async () => {
    await open();
    const id = await start();
    await waitFor(() => expect(runBtn().dataset.state).toBe('running'));
    await emitEvent('runner://target', { kind: 'item', id: ORDERS });
    await fireEvent.click(await waitFor(() => shown('runner-retarget-cancel')));
    await settle();
    expect(calls('run_cancel')).toHaveLength(0);
    expect(runBtn().dataset.state).toBe('running');
    await emitEvent('runner://target', { kind: 'item', id: ORDERS });
    await fireEvent.click(await waitFor(() => shown('runner-retarget-ok')));
    await waitFor(() => expect(calls('run_cancel')).toHaveLength(1));
    await finish(id, fx.runReport([fx.runIteration(0, [fx.runItem(LOGIN, 100)])], { cancelled: true }));
    await waitFor(() =>
      expect(calls('run_plan').at(-1)).toEqual({
        target: { kind: 'item', id: ORDERS },
      }),
    );
  });

  it('d57_confirmed_retarget_keeps_run_disabled_until_the_cancelled_run_ends', async () => {
    // The engine's slot stays busy until the cancelled run sends its last event.
    let busy = false;
    await open({
      run_start: () => {
        if (busy) throw { code: 'run.busy', message: 'busy', detail: {} };
        busy = true;
        return null;
      },
    });
    const id = await start();
    await waitFor(() => expect(runBtn().dataset.state).toBe('running'));
    const plans = calls('run_plan').length;
    await emitEvent('runner://target', { kind: 'item', id: ORDERS });
    await fireEvent.click(await waitFor(() => shown('runner-retarget-ok')));
    await waitFor(() => expect(calls('run_cancel')).toHaveLength(1));
    await settle();
    expect(runBtn().dataset.state).toBe('running');
    expect(isDisabled(runBtn())).toBe(true);
    expect(calls('run_plan')).toHaveLength(plans);

    busy = false;
    await finish(id, fx.runReport([fx.runIteration(0, [fx.runItem(LOGIN, 100)])], { cancelled: true }));
    await waitFor(() => expect(calls('run_plan').at(-1)).toEqual({ target: { kind: 'item', id: ORDERS } }));
    await waitFor(() => expect(runBtn().dataset.state).toBe('idle'));
    await waitFor(() => expect(isDisabled(runBtn())).toBe(false));
    await start();
    await waitFor(() => expect(runBtn().dataset.state).toBe('running'));
    expect(alertText()).not.toContain(tCode('run.busy'));
  });
});

describe('runner gate', () => {
  it('ac26_a_trust_required_shows_the_trust_alert', async () => {
    await open({ run_start: refuse(trustRequired, 9) });
    const id = await start();
    await waitFor(() => expect(byId('trust-alert')).not.toBeNull());
    expect(listenerTargets(`run://${id}`)).toHaveLength(0);
  });

  it('ac26_b_trust_or_dont_run_records_the_answer_and_runs_again', async () => {
    for (const [button, decision] of [
      ['trust-alert-trust', 'trust'],
      ['trust-alert-deny', 'deny'],
    ]) {
      await open({ run_start: refuse(trustRequired) });
      const first = await start();
      await fireEvent.click(await waitFor(() => shown(button)));
      await waitFor(() => expect(calls('run_start')).toHaveLength(2));
      expect(calls('workspace_trust_set')).toEqual([{ decision, path: null }]);
      expect(fx.lastRunId(calls)).not.toBe(first);
      cleanup();
    }
  });

  it('ac26_c_prompt_required_asks_every_field_then_runs_with_the_answers', async () => {
    const prompt = {
      code: 'template.prompt_required',
      message: 'prompt',
      detail: {
        keys: 'order_id\notp',
        'default:order_id': '1',
        'default:otp': '',
      },
    };
    await open({ run_start: refuse(prompt) });
    const first = await start();
    const sheet = await waitFor(() => shown('prompt-dialog'));
    const inputs = Array.from(
      sheet.querySelectorAll<HTMLInputElement>('[data-testid="prompt-input"] input, input[data-testid="prompt-input"]'),
    );
    expect(inputs).toHaveLength(2);
    await fireEvent.input(inputs[0]!, { target: { value: '42' } });
    await fireEvent.input(inputs[1]!, { target: { value: '7' } });
    await fireEvent.click(sheet.querySelector('[data-testid="prompt-submit"]')!);
    await waitFor(() => expect(calls('run_start')).toHaveLength(2));
    const second = calls('run_start')[1] as {
      runId: string;
      options: { prompt_answers: object; remember: boolean };
    };
    expect(second.runId).not.toBe(first);
    expect(second.options.prompt_answers).toEqual({ order_id: '42', otp: '7' });
    expect(second.options.remember).toBe(false);
  });

  it('ac26_d_cancel_at_the_prompt_sheet_runs_nothing_and_shows_no_error', async () => {
    const prompt = {
      code: 'template.prompt_required',
      message: 'prompt',
      detail: { keys: 'order_id', 'default:order_id': '1' },
    };
    await open({ run_start: refuse(prompt, 9) });
    await start();
    await fireEvent.click(await waitFor(() => shown('prompt-cancel')));
    await settle();
    expect(calls('run_start')).toHaveLength(1);
    expect(document.querySelector('[role="alert"]')).toBeNull();
    expect(runBtn().dataset.state).toBe('idle');
  });
});
