// M6A in the runner window: `Export ▾` lists JUnit, JSON and HTML report; the HTML entry asks
// `run_report_name {kind: "html"}`, offers that name in the save dialog with an `html` filter and
// exports to the chosen path; a cancelled dialog exports nothing; the CI line asks for all three
// reporters.
//
// | Clause  | Tests |
// | AC-24.a | ac24_a_export_lists_three_kinds_in_order |
// | AC-24.b | ac24_b_html_export_name_filter_and_path |
// | AC-24.c | ac24_c_cancelled_dialog_and_no_report |
// | AC-24.d | ac24_d_ci_command_asks_for_three_reporters |

import { fireEvent, waitFor } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import {
  bootExportRunner,
  callsOf,
  disabled,
  find,
  load,
  menuEntries,
  menuEntry,
  mixedReport,
  one,
  ranWith,
  reportName,
  text,
  tr,
  type Json,
} from './helpers';

const dialog = vi.hoisted(() => ({ open: vi.fn(), save: vi.fn(), ask: vi.fn(), message: vi.fn(), confirm: vi.fn() }));
vi.mock('@tauri-apps/plugin-dialog', () => dialog);

beforeEach(() => {
  for (const f of Object.values(dialog)) f.mockReset();
});

async function openExport(): Promise<void> {
  await bootExportRunner();
  await ranWith(mixedReport());
  await fireEvent.click(one('runner-export')!);
  await waitFor(() => expect(menuEntries().length).toBeGreaterThan(0));
}

describe('runner export', () => {
  it('ac24_a_export_lists_three_kinds_in_order', async () => {
    await openExport();
    expect(menuEntries().map(text)).toEqual(['runner-export-junit', 'runner-export-json', 'runner-export-html'].map((id) => tr('en', id)));
  });

  it('ac24_b_html_export_name_filter_and_path', async () => {
    dialog.save.mockResolvedValue('/tmp/out/r.html');
    await openExport();
    await fireEvent.click(await menuEntry('runner-export-html'));
    await waitFor(async () => expect(await callsOf('run_export')).toHaveLength(1));
    expect((await callsOf('run_report_name')).map((c: Json) => c.kind)).toEqual(['html']);
    const options = dialog.save.mock.calls[0][0] as Json;
    expect(options.defaultPath).toContain(reportName('html'));
    expect(options.filters[0].extensions).toEqual(['html']);
    const call = (await callsOf('run_export'))[0];
    expect([call.kind, call.path]).toEqual(['html', '/tmp/out/r.html']);
  });

  it('ac24_c_cancelled_dialog_and_no_report', async () => {
    dialog.save.mockResolvedValue(null);
    await openExport();
    await fireEvent.click(await menuEntry('runner-export-html'));
    await waitFor(() => expect(dialog.save).toHaveBeenCalledTimes(1));
    await new Promise((r) => setTimeout(r, 50));
    expect(await callsOf('run_export')).toHaveLength(0);

    await bootExportRunner();
    expect(disabled(await find('runner-export'))).toBe(true);
  });

  it('ac24_d_ci_command_asks_for_three_reporters', async () => {
    const { ciCommand } = await load<Json>('lib/components/runner/ci-hint.ts');
    const base = { target_path: '.', environment: null, iterations: 1, delay_ms: 0, data_file: null, data_rows: 0, stop_on_failure: false };
    for (const input of [
      base,
      { ...base, environment: 'Staging', iterations: 3, delay_ms: 200, data_file: 'customers.csv', data_rows: 3 },
      { ...base, data_file: 'my data.csv', data_rows: 1 },
      { ...base, stop_on_failure: true },
      { ...base, target_path: 'collections/shop/orders' },
    ]) {
      expect(ciCommand(input)).toMatch(/ --reporter junit,json,html$/);
    }
    await bootExportRunner();
    await waitFor(() => expect(text(one('runner-ci'))).toContain('--reporter junit,json,html'));
  });
});
