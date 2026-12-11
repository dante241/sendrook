// Mount of `ImportDialog` for the many-source Import sheet tests: mocked commands answering the batches of
// `import-m4c-batches.ts` (re-exported here), native menus recorded instead of shown, and row lookups.
import { fireEvent, render, waitFor } from '@testing-library/svelte';
import { expect, vi } from 'vitest';
import { calls, mockCommands } from '../../../test/ipc-mock';
import { envSnapshot, type Json } from '../../../../tests/acceptance/harness';
import { setMenuBackend, type MenuEntry } from '../../native-menu';
import ImportDialog from './ImportDialog.svelte';
import { PICKED, REVISION, artboardBatch, importReport, pastedBatch } from './import-m4c-batches';

export * from './import-m4c-batches';

// ---------------------------------------------------------------- the mounted sheet

/** Every native menu the sheet asked for since the last mount, oldest first. */
export const menus: MenuEntry[][] = [];

export type Mounted = { addPaths: (paths: string[]) => Promise<void> | void };

/** Renders the sheet under the workspace with the batch commands answered (`handlers` on top). */
export function mount(
  opts: {
    paths?: string[];
    handlers?: Record<string, (a: Json) => unknown>;
  } = {},
) {
  menus.length = 0;
  setMenuBackend(async (items) => {
    menus.push(items);
  });
  mockCommands({
    env_list: () => envSnapshot({ revision: REVISION }),
    import_preview_paths: () => artboardBatch(),
    import_preview_text: () => pastedBatch(),
    import_commit: () => importReport(),
    ...opts.handlers,
  } as never);
  const onclose = vi.fn();
  const view = render(ImportDialog, {
    props: { parent: 'Workspace', paths: opts.paths, onclose } as never,
  });
  return { view, onclose, sheet: view.component as unknown as Mounted };
}

/** Mounts with the artboard's paths (as a drop does) and waits for the Review rows. */
export async function mountReview(handlers: Record<string, (a: Json) => unknown> = {}) {
  const mounted = mount({ paths: PICKED, handlers });
  await waitFor(() => expect(rows().length).toBeGreaterThan(0));
  return mounted;
}

export const byId = (id: string, root: ParentNode = document) => [
  ...root.querySelectorAll<HTMLElement>(`[data-testid="${id}"]`),
];
export const oneId = (id: string, root: ParentNode = document) => byId(id, root)[0] ?? null;
export const textOf = (el: Element | null) => (el?.textContent ?? '').replace(/\s+/g, ' ').trim();

export const rows = () => byId('import-row');
export const rowKeys = () => rows().map((r) => r.dataset.key ?? '');

export function rowByKey(key: string): HTMLElement {
  const row = rows().find((r) => r.dataset.key === key);
  if (!row) throw new Error(`no import-row ${key} (have ${rowKeys().join(', ')})`);
  return row;
}

/** The include checkbox of the row `key` (the input itself when the testid wraps one). */
export function checkOf(key: string): HTMLInputElement {
  const el = oneId('import-row-check', rowByKey(key));
  if (!el) throw new Error(`row ${key} has no import-row-check`);
  return (el.querySelector('input') ?? el) as HTMLInputElement;
}

export async function toggle(key: string): Promise<void> {
  await fireEvent.click(checkOf(key));
}

export function commitButton(): HTMLButtonElement {
  const b = oneId('import-commit');
  if (!b) throw new Error('no import-commit');
  return b as HTMLButtonElement;
}

/** The arguments of every `cmd` call since the last mount. */
export const callsOf = (cmd: string) => calls(cmd as never) as Json[];
