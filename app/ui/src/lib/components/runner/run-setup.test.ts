import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { setLang, t, tCode } from '../../i18n';
import { notify } from '../../stores/notify';
import { calls, emitEvent, mockCommands } from '../../../test/ipc-mock';
import RunnerWindow from '../../../RunnerWindow.svelte';
import * as fx from './runner-fixtures';

const dialog = vi.hoisted(() => ({ open: vi.fn() }));
vi.mock('@tauri-apps/plugin-dialog', () => dialog);

const { LOGIN, LIST, CREATE, GET, CANCEL, ADDED, ORDERS, byId, all, text, order, row, check } = fx;
const drag = (from: string, to: string) => fx.drag(fireEvent, from, to);
const CMD = 'sendrook run . --env Staging --delay-request 200 --data customers.csv --reporter junit,json,html';

const ci = () => text(byId('runner-ci'));
const backend = (patch: Partial<fx.RunnerBackend> = {}): fx.RunnerBackend => ({
  plan: structuredClone(fx.TEAM_API_PLAN),
  dirty: [],
  env: fx.envSnapshot(),
  ...patch,
});

/** Boots the window on `?view=runner&target=workspace` and waits for its order list. */
async function open(b: fx.RunnerBackend, extra: Record<string, (a: any) => unknown> = {}) {
  mockCommands(fx.runnerHandlers(b, extra) as never);
  window.history.replaceState(null, '', '/?view=runner&target=workspace');
  render(RunnerWindow);
  await waitFor(() => expect(all('runner-order-row')).toHaveLength(b.plan.items.length));
}

async function setNumber(id: string, value: string) {
  const el = byId(id) as HTMLInputElement;
  await fireEvent.input(el, { target: { value } });
  await fireEvent.change(el, { target: { value } });
}

async function pickEnv(label: string) {
  const select = byId('runner-env') as HTMLSelectElement;
  const opt = Array.from(select.options).find((o) => text(o) === label)!;
  await fireEvent.change(select, { target: { value: opt.value } });
}

function chooseData(path: string, load: () => unknown) {
  dialog.open.mockResolvedValueOnce(path);
  return { run_data_load: load };
}

beforeEach(() => {
  dialog.open.mockReset();
  notify.clear();
  setLang('en');
});

afterEach(() => {
  cleanup();
  window.history.replaceState(null, '', '/');
});

describe('runner setup', () => {
  it('ac18_a_order_list_from_run_plan_all_checked_untick_clears_one', async () => {
    await open(backend());
    expect(byId('runner-window')).not.toBeNull();
    expect(calls('run_plan')[0]).toEqual({ target: { kind: 'workspace' } });
    expect(byId('runner-order')).not.toBeNull();
    expect(order()).toEqual([LOGIN, LIST, CREATE, GET, CANCEL]);
    for (const item of fx.TEAM_API_ITEMS) {
      expect(check(item.id).checked).toBe(true);
      expect(check(item.id).getAttribute('aria-label')).toBe(item.name);
      expect(text(row(item.id))).toContain(item.name);
    }
    expect(text(row(LOGIN))).toContain('POST');
    await fireEvent.click(check(CANCEL));
    expect(check(CANCEL).checked).toBe(false);
    expect(row(CANCEL).dataset.included).toBe('false');
    expect(check(GET).checked).toBe(true);
    expect(row(GET).dataset.included).toBe('true');
    await fireEvent.click(check(CANCEL));
    expect(check(CANCEL).checked).toBe(true);
    expect(row(CANCEL).dataset.included).toBe('true');
  });

  it('ac18_b_dragging_a_whole_row_reorders_the_list', async () => {
    await open(backend());
    await drag(CANCEL, LOGIN);
    await waitFor(() => expect(order()).toEqual([CANCEL, LOGIN, LIST, CREATE, GET]));
  });

  it('ac21_run_start_sends_only_the_ticked_requests_in_the_users_order', async () => {
    await open(backend());
    await drag(CANCEL, LOGIN);
    await waitFor(() => expect(order()).toEqual([CANCEL, LOGIN, LIST, CREATE, GET]));
    await fireEvent.click(check(LIST));
    await fireEvent.click(byId('runner-run')!);
    await waitFor(() => expect(calls('run_start')).toHaveLength(1));
    const { options } = calls('run_start')[0] as { options: { requests: string[] } };
    expect(options.requests).toEqual([CANCEL, LOGIN, CREATE, GET]);
    expect(options.requests).not.toContain(LIST);
  });

  it('ac18_c_environment_iterations_delay_defaults_and_invalid_numbers', async () => {
    await open(backend());
    const select = byId('runner-env') as HTMLSelectElement;
    const labels = Array.from(select.options).map((o) => text(o));
    expect(labels).toHaveLength(4);
    expect(labels).toEqual(expect.arrayContaining(['No environment', 'Development', 'Staging', 'Production']));
    expect(text(select.selectedOptions[0])).toBe('Staging');
    expect((byId('runner-iterations') as HTMLInputElement).value).toBe('1');
    expect((byId('runner-delay') as HTMLInputElement).value).toBe('0');
    await setNumber('runner-iterations', '0');
    expect(byId('runner-iterations')!.getAttribute('aria-invalid')).toBe('true');
    await setNumber('runner-iterations', '3');
    expect(byId('runner-iterations')!.getAttribute('aria-invalid')).not.toBe('true');
    await setNumber('runner-delay', '-1');
    expect(byId('runner-delay')!.getAttribute('aria-invalid')).toBe('true');
    await setNumber('runner-delay', '200');
    expect(byId('runner-delay')!.getAttribute('aria-invalid')).not.toBe('true');
  });

  it('ac18_d_choose_loads_data_file_clear_drops_it', async () => {
    await open(backend(), chooseData('/w/customers.csv', () => ({ name: 'customers.csv', rows: 3 })));
    await fireEvent.click(byId('runner-data-choose')!);
    await waitFor(() => expect(text(byId('runner-data-file'))).toContain('customers.csv · 3 rows'));
    expect(calls('run_data_load')).toHaveLength(1);
    expect(ci()).toContain('--data customers.csv');
    await fireEvent.click(byId('runner-data-clear')!);
    await waitFor(() => expect(byId('runner-data-file')).toBeNull());
    expect(ci()).not.toContain('--data');
  });

  it('ac18_d_data_error_shows_an_error_card_and_no_data', async () => {
    const detail = { path: '/w/notes.txt', extension: 'txt' };
    await open(
      backend(),
      chooseData('/w/notes.txt', () => {
        throw { code: 'run.data_unsupported', message: 'unsupported', detail };
      }),
    );
    await fireEvent.click(byId('runner-data-choose')!);
    await waitFor(() => expect(document.body.textContent).toContain(tCode('run.data_unsupported', detail)));
    expect(byId('runner-data-file')).toBeNull();
    expect(ci()).not.toContain('--data');
  });

  it('ac18_e_workspace_changed_keeps_order_and_ticks_appends_new_drops_removed', async () => {
    const b = backend();
    await open(b);
    await fireEvent.click(check(CANCEL));
    await drag(CANCEL, LOGIN);
    await waitFor(() => expect(order()).toEqual([CANCEL, LOGIN, LIST, CREATE, GET]));
    const added = { id: ADDED, name: 'Refund order', method: 'POST', path: 'Orders / Refund order' };
    b.plan = { target_path: '.', items: [...fx.TEAM_API_ITEMS.filter((i) => i.id !== LIST), added] };
    await emitEvent('workspace://changed', fx.workspaceChanged([LIST]));
    await waitFor(() => expect(order()).toEqual([CANCEL, LOGIN, CREATE, GET, ADDED]));
    expect(check(CANCEL).checked).toBe(false);
    expect(check(ADDED).checked).toBe(true);
    expect(check(LOGIN).checked).toBe(true);
  });

  it('ac18_f_runner_target_while_idle_retargets_and_reloads', async () => {
    const b = backend();
    await open(b);
    b.plan = structuredClone(fx.ORDERS_PLAN);
    await emitEvent('runner://target', { kind: 'item', id: ORDERS });
    await waitFor(() => expect(order()).toEqual(fx.ORDERS_PLAN.items.map((i) => i.id)));
    expect(calls('run_plan').at(-1)).toEqual({ target: { kind: 'item', id: ORDERS } });
    expect(byId('runner-retarget-confirm')).toBeNull();
    expect(calls('run_cancel')).toHaveLength(0);
    expect(ci()).toContain('sendrook run collections/shop/orders');
  });

  it('ac19_a_one_draft_shows_the_singular_notice', async () => {
    await open(backend({ dirty: [GET] }));
    const notice = await waitFor(() => byId('runner-unsaved-notice')!);
    expect(text(notice)).toContain('1 request has unsaved changes; the run uses it');
    expect(text(notice)).not.toContain('requests have');
    expect(all('runner-unsaved-dot')).toHaveLength(1);
  });

  it('ac19_a_b_unsaved_notice_dots_and_save_all', async () => {
    const b = backend({ dirty: [GET, CANCEL, '01HXRUNNER00000000000OTHER'] });
    await open(b);
    const notice = await waitFor(() => byId('runner-unsaved-notice')!);
    expect(text(notice)).toContain('2 requests have unsaved changes; the run uses them');
    expect(text(notice)).toContain(t('runner-unsaved-notice', { count: 2 }));
    const dotted = all('runner-order-row').filter((r) => r.querySelector('[data-testid="runner-unsaved-dot"]'));
    expect(dotted.map((r) => r.dataset.id)).toEqual([GET, CANCEL]);
    await fireEvent.click(byId('runner-save-all')!);
    await waitFor(() => expect(byId('runner-unsaved-notice')).toBeNull());
    expect(calls('request_save').map((c: any) => c.id).sort()).toEqual([CANCEL, GET].sort());
    expect(all('runner-unsaved-dot')).toHaveLength(0);
  });

  it('ac19_c_no_drafts_no_notice', async () => {
    await open(backend());
    expect(byId('runner-unsaved-notice')).toBeNull();
    expect(byId('runner-save-all')).toBeNull();
    expect(all('runner-unsaved-dot')).toHaveLength(0);
  });

  it('ac20_a_ci_block_follows_the_setup_live', async () => {
    await open(backend(), chooseData('/w/customers.csv', () => ({ name: 'customers.csv', rows: 3 })));
    expect(ci()).toContain('sendrook run . --env Staging --reporter junit,json,html');
    await setNumber('runner-iterations', '3');
    await setNumber('runner-delay', '200');
    await fireEvent.click(byId('runner-data-choose')!);
    await waitFor(() => expect(ci()).toContain(CMD));
    await fireEvent.click(byId('runner-stop-on-failure')!);
    expect(ci()).toContain(CMD.replace(' --reporter', ' --bail --reporter'));
    await pickEnv('No environment');
    expect(ci()).not.toContain('--env');
    await pickEnv('Production');
    expect(ci()).toContain('--env Production');
    expect(ci()).toContain('--reporter junit,json,html');
  });

  it('ac20_b_defaults_without_active_env_give_the_bare_command', async () => {
    await open(backend({ env: fx.envSnapshot(null) }));
    expect(text((byId('runner-env') as HTMLSelectElement).selectedOptions[0])).toBe('No environment');
    expect(ci()).toContain('sendrook run . --reporter junit,json,html');
  });

  it('ac20_d_subset_note_when_selection_or_order_differs_from_the_tree', async () => {
    await open(backend());
    expect(byId('runner-ci-subset-note')).toBeNull();
    await fireEvent.click(check(CANCEL));
    await waitFor(() => expect(byId('runner-ci-subset-note')).not.toBeNull());
    await fireEvent.click(check(CANCEL));
    await waitFor(() => expect(byId('runner-ci-subset-note')).toBeNull());
    await drag(CANCEL, LOGIN);
    await waitFor(() => expect(byId('runner-ci-subset-note')).not.toBeNull());
  });

  it('ac28_b_runner_strings_in_en_and_vi_with_plurals', () => {
    for (const key of ['runner-unsaved-notice', 'runner-ci-subset-note']) {
      for (const lang of ['en', 'vi']) {
        setLang(lang);
        expect(t(key, { count: 2 })).not.toBe(key);
      }
    }
    setLang('en');
    const en = t('runner-unsaved-notice', { count: 2 });
    expect(t('runner-unsaved-notice', { count: 1 })).not.toContain('requests');
    setLang('vi');
    expect(t('runner-unsaved-notice', { count: 2 })).not.toBe(en);
  });
});
