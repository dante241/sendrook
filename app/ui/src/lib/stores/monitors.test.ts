// The monitors of the load test window follow the backend: `monitor://ran` and `settings://changed`
// load `monitor_list` again and the table shows the new state.

import { cleanup, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { setLang } from '../i18n';
import { notify } from './notify';
import { calls, emitEvent } from '../../test/ipc-mock';
import { userSettings } from '../../test/app-backend';
import * as fx from '../components/monitors/monitors-fixtures';

const { text, rowOf } = fx;
const lastRun = (name: string) => text(rowOf(name).cells[3]);

beforeEach(() => {
  notify.clear();
  setLang('en');
});

afterEach(() => {
  cleanup();
  window.history.replaceState(null, '', '/');
});

describe('monitors store', () => {
  it('ac17_d_monitor_ran_reloads_monitor_list_and_updates_last_run', async () => {
    const b = fx.monitorBackend();
    await fx.openMonitors(b);
    await waitFor(() => expect(lastRun('Health check')).toBe('Failed 23:00'));
    const before = calls('monitor_list').length;
    const run = fx.summary({ id: '01HXMON0RUNNEXT00000000000', started_unix_ms: fx.at(23, 15), outcome: 'passed', passed: 1, failed: 0 });
    b.monitors = [structuredClone(fx.NIGHTLY_STATUS), { ...structuredClone(fx.HEALTH_STATUS), last: run, next_unix_ms: fx.at(23, 45) }];
    await emitEvent('monitor://ran', { monitor_id: fx.HEALTH, run });
    await waitFor(() => expect(calls('monitor_list').length).toBeGreaterThan(before));
    await waitFor(() => expect(lastRun('Health check')).toBe('Passed'));
    expect(rowOf('Health check').cells[3].querySelector('.st.ok')).not.toBeNull();
    expect(text(rowOf('Health check').cells[4])).toBe('23:45');
  });

  it('ac17_d_settings_changed_reloads_monitor_list', async () => {
    const b = fx.monitorBackend();
    await fx.openMonitors(b);
    await waitFor(() => expect(rowOf('Health check')).toBeDefined());
    const before = calls('monitor_list').length;
    const renamed = structuredClone(fx.HEALTH_STATUS);
    renamed.monitor.name = 'Health probe';
    b.monitors = [structuredClone(fx.NIGHTLY_STATUS), renamed];
    await emitEvent('settings://changed', { settings: userSettings('en'), revision: 5 });
    await waitFor(() => expect(calls('monitor_list').length).toBeGreaterThan(before));
    await waitFor(() => expect(rowOf('Health probe')).toBeDefined());
    expect(rowOf('Health check')).toBeUndefined();
  });
});
