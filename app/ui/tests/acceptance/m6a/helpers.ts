// Helpers of the M6A runner export acceptance file: the M5C runner world (booted through
// `?view=runner` over the mocked IPC of `../harness.ts`) with a `run_report_name` that knows the
// `html` kind, the entries of the open `Export ▾` menu and Fluent lookups for their labels.

import { waitFor } from '@testing-library/svelte';
import { expect } from 'vitest';
import { tr, type Json } from '../harness';
import { text } from '../m4r/helpers';
import { bootRunner, type RunnerWorld } from '../m5c/helpers';

export { callsOf, disabled, mixedReport, ranWith } from '../m5c/helpers';
export { find, load, text } from '../m4r/helpers';
export { one, tr, type Json } from '../harness';

/** Extension of the report file of each kind. */
export const EXT: Record<string, string> = { junit: 'xml', json: 'json', html: 'html' };

/** The report name `run_report_name` answers for `kind`. */
export const reportName = (kind: string): string => `shop-20261213-094103.${EXT[kind]}`;

/** Boots the runner on `Shop`; `run_report_name` answers `reportName(kind)`. */
export async function bootExportRunner(patch: Partial<RunnerWorld> = {}): Promise<RunnerWorld> {
  return bootRunner({
    ...patch,
    handlers: {
      run_report_name: (a: Json) => reportName(a.kind),
      run_export: (a: Json) => a.path ?? `/w/sendrook-reports/${reportName(a.kind)}`,
      ...(patch.handlers ?? {}),
    },
  });
}

/** Entries of the open menu (`menuitem` / `option`), in order. */
export function menuEntries(): HTMLElement[] {
  return Array.from(document.querySelectorAll<HTMLElement>('[role="menuitem"], [role="option"]'));
}

/** Waits for the menu entry labelled with message `id` (en). */
export async function menuEntry(id: string): Promise<HTMLElement> {
  const label = tr('en', id);
  return waitFor(() => {
    const el = menuEntries().find((e) => text(e) === label);
    expect(el, `no menu entry ${label}`).toBeTruthy();
    return el!;
  });
}
