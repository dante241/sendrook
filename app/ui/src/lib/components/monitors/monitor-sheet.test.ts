// The monitor sheet: New Monitor… or Edit from the row's context menu, its fields, the schedule sent
// to `monitor_save` as `{kind, …}`, field errors by code that keep the sheet open, and Delete behind a
// confirmation alert.

import { cleanup, fireEvent, screen, waitFor, within } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { setLang } from '../../i18n';
import { setMenuBackend, type MenuEntry } from '../../native-menu';
import { notify } from '../../stores/notify';
import { calls } from '../../../test/ipc-mock';
import * as fx from './monitors-fixtures';

const { byId, rowOf } = fx;
const sheet = () => byId('monitor-sheet')!;
const inSheet = () => within(sheet());

/** Opens the sheet of monitor `name` through Edit in its row's context menu. */
async function edit(name: string) {
  let opened: MenuEntry[] = [];
  setMenuBackend(async (items) => void (opened = items));
  await waitFor(() => expect(rowOf(name)).toBeDefined());
  await fireEvent.contextMenu(rowOf(name));
  await waitFor(() => expect(opened.length).toBeGreaterThan(0));
  const entry = opened.find((e): e is Extract<MenuEntry, { action: unknown }> => 'action' in e && e.label === 'Edit');
  expect(entry).toBeDefined();
  await entry!.action();
  await waitFor(() => expect(byId('monitor-sheet')).not.toBeNull());
}

const cronField = () => sheet().querySelector<HTMLInputElement>('input.mono')!;
const save = () => fireEvent.click(inSheet().getByRole('button', { name: 'Save' }));
const savedMonitor = () => (calls('monitor_save').at(-1) as { monitor: Record<string, any> }).monitor;

beforeEach(() => {
  notify.clear();
  setLang('en');
});

afterEach(() => {
  setMenuBackend(null);
  cleanup();
  window.history.replaceState(null, '', '/');
});

describe('monitor sheet', () => {
  it('ac18_a_new_monitor_opens_the_sheet_with_every_field_and_the_drafts_note', async () => {
    await fx.openMonitors();
    await fireEvent.click(byId('monitor-new')!);
    await waitFor(() => expect(byId('monitor-sheet')).not.toBeNull());
    const s = inSheet();
    expect(s.getByRole('textbox', { name: 'Name' })).toBeTruthy();
    expect(s.getByRole('combobox', { name: 'Target' })).toBeTruthy();
    expect(s.getByRole('combobox', { name: 'Environment' })).toBeTruthy();
    const schedule = s.getByRole('group', { name: 'Schedule' });
    expect(within(schedule).getAllByRole('button')).toHaveLength(2);
    expect(within(schedule).getByRole('button', { name: /every/i })).toBeTruthy();
    expect(within(schedule).getByRole('button', { name: 'Cron' })).toBeTruthy();
    expect(s.getByRole('switch', { name: 'Notify' })).toBeTruthy();
    expect(s.getByRole('switch', { name: 'Enabled' })).toBeTruthy();
    expect(s.getByText('Runs use unsaved changes in open windows')).toBeTruthy();
  });

  it('ac18_a_target_lists_collections_folders_and_requests_in_tree_order', async () => {
    await fx.openMonitors();
    await fireEvent.click(byId('monitor-new')!);
    await waitFor(() => expect(byId('monitor-sheet')).not.toBeNull());
    const target = inSheet().getByRole<HTMLSelectElement>('combobox', { name: 'Target' });
    const options = Array.from(target.options);
    // Collection `Team API`, its folder `Admin`, request `List users`, then collection `Auth` and request `Me`.
    const order = ['Team API', 'Admin', 'List users', 'Auth', 'Me'].map((n) => options.findIndex((o) => fx.text(o).endsWith(n)));
    expect(order.every((i) => i >= 0)).toBe(true);
    expect([...order].sort((a, b) => a - b)).toEqual(order);
    // Picking the folder saves it as the target.
    await fireEvent.input(inSheet().getByRole('textbox', { name: 'Name' }), { target: { value: 'Admin smoke' } });
    await fireEvent.change(target, { target: { value: options[order[1]].value } });
    await save();
    await waitFor(() => expect(calls('monitor_save')).toHaveLength(1));
    expect(savedMonitor().target).toEqual({ kind: 'item', id: fx.ADMIN });
  });

  it('ac18_b_cron_saves_kind_cron_with_the_expression', async () => {
    await fx.openMonitors();
    await edit('Health check');
    await fireEvent.click(inSheet().getByRole('button', { name: 'Cron' }));
    await fireEvent.input(cronField(), { target: { value: '0 2 * * *' } });
    await save();
    await waitFor(() => expect(calls('monitor_save')).toHaveLength(1));
    expect(savedMonitor().id).toBe(fx.HEALTH);
    expect(savedMonitor().schedule).toEqual({ kind: 'cron', expr: '0 2 * * *' });
  });

  it('ac18_b_every_15_saves_kind_interval_with_minutes', async () => {
    await fx.openMonitors();
    await edit('Nightly smoke');
    await fireEvent.click(inSheet().getByRole('button', { name: /every/i }));
    await fireEvent.input(inSheet().getByRole('spinbutton'), { target: { value: '15' } });
    await save();
    await waitFor(() => expect(calls('monitor_save')).toHaveLength(1));
    expect(savedMonitor().id).toBe(fx.NIGHTLY);
    expect(savedMonitor().schedule).toEqual({ kind: 'interval', minutes: 15 });
  });

  it('ac18_c_schedule_invalid_marks_the_cron_field_and_keeps_the_sheet', async () => {
    const invalid = { code: 'monitor.schedule_invalid', message: 'bad', detail: { value: '0 2 * *' } };
    await fx.openMonitors(fx.monitorBackend(), {
      monitor_save: () => {
        throw invalid;
      },
    });
    await edit('Health check');
    await fireEvent.click(inSheet().getByRole('button', { name: 'Cron' }));
    await fireEvent.input(cronField(), { target: { value: '0 2 * *' } });
    await save();
    await waitFor(() => expect(cronField().classList).toContain('err'));
    expect(byId('monitor-sheet')).not.toBeNull();
  });

  it('ac18_c_schedule_invalid_with_every_marks_the_minutes_field', async () => {
    const invalid = { code: 'monitor.schedule_invalid', message: 'bad', detail: { value: '0' } };
    await fx.openMonitors(fx.monitorBackend(), {
      monitor_save: () => {
        throw invalid;
      },
    });
    await edit('Nightly smoke');
    await fireEvent.click(inSheet().getByRole('button', { name: /every/i }));
    await fireEvent.input(inSheet().getByRole('spinbutton'), { target: { value: '0' } });
    await save();
    await waitFor(() => expect(inSheet().getByRole('spinbutton').classList).toContain('err'));
    expect(cronField()?.classList.contains('err') ?? false).toBe(false);
    expect(byId('monitor-sheet')).not.toBeNull();
  });

  it('ac18_c_name_required_marks_the_name_field_and_keeps_the_sheet', async () => {
    const required = { code: 'saved.name_required', message: 'name', detail: {} };
    await fx.openMonitors(fx.monitorBackend(), {
      monitor_save: () => {
        throw required;
      },
    });
    await edit('Health check');
    const name = inSheet().getByRole('textbox', { name: 'Name' });
    await fireEvent.input(name, { target: { value: '' } });
    await save();
    await waitFor(() => expect(inSheet().getByRole('textbox', { name: 'Name' }).classList).toContain('err'));
    expect(byId('monitor-sheet')).not.toBeNull();
  });

  it('ac18_d_delete_asks_in_an_alert_then_calls_monitor_delete', async () => {
    await fx.openMonitors();
    await edit('Health check');
    await fireEvent.click(inSheet().getByRole('button', { name: 'Delete' }));
    const alert = await screen.findByRole('alertdialog');
    expect(calls('monitor_delete')).toHaveLength(0);
    await fireEvent.click(within(alert).getByRole('button', { name: 'Delete' }));
    await waitFor(() => expect(calls('monitor_delete')).toEqual([{ id: fx.HEALTH }]));
  });

  it('ac18_d_cancelling_the_alert_deletes_nothing', async () => {
    await fx.openMonitors();
    await edit('Health check');
    await fireEvent.click(inSheet().getByRole('button', { name: 'Delete' }));
    const alert = await screen.findByRole('alertdialog');
    await fireEvent.click(within(alert).getByRole('button', { name: 'Cancel' }));
    await waitFor(() => expect(screen.queryByRole('alertdialog')).toBeNull());
    expect(calls('monitor_delete')).toHaveLength(0);
  });
});
