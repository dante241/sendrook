// T26 (AC-14.b): after an import the toast lists only what the commit added — the report minus the
// preview's warnings — and a toast with warnings can always be dismissed. Driven through the app: palette `import-open`, paste, preview, commit.
import { fireEvent, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import {
  bootWorkspace,
  calls,
  defaultRequests,
  envSnapshot,
  one,
  treeOf,
  type Json,
} from '../../../../tests/acceptance/harness';
import { availability, executeCommand } from '../../commands';
import { setLang, tCode } from '../../i18n';
import { toasts } from '../../stores/toasts';

type Warning = { code: string; args: Record<string, string>; message: string };

const SCRIPT_A: Warning = {
  code: 'import.script_kept',
  args: { location: 'Shop / Login' },
  message: 'kept',
};
const SCRIPT_B: Warning = {
  code: 'import.script_kept',
  args: { location: 'Shop / Orders' },
  message: 'kept',
};
const RENAMED: Warning = {
  code: 'import.env_renamed',
  args: { from: 'Dev', to: 'Dev (2)' },
  message: 'renamed',
};
const PLAINTEXT: Warning = {
  code: 'secret.plaintext',
  args: { kind: 'bearer', field: 'Authorization' },
  message: 'plaintext',
};

const text = (w: Warning) => tCode(w.code, w.args);

/** Imports through the dialog: the preview answers `preview`, the commit `report`; resolves once the
 *  dialog has closed. */
async function importWith(preview: Warning[], report: Warning[]) {
  await bootWorkspace({
    envSnapshot: envSnapshot({ revision: 2 }),
    handlers: {
      import_preview_text: () => ({
        id: '01HXIMPRR20000000000000P01',
        format: 'postman_collection',
        collections: 1,
        folders: 0,
        requests: 2,
        environments: 1,
        globals: 0,
        examples: 0,
        secrets: 0,
        warnings: preview,
      }),
      import_commit: (): Json => ({
        created: ['01HXIMPRR20000000000000C01'],
        environments: ['01HXIMPRR20000000000000E01'],
        tree: treeOf(defaultRequests()),
        warnings: report,
      }),
    },
  });
  await waitFor(() => expect(availability('import-open').enabled).toBe(true), {
    timeout: 3000,
  });
  await executeCommand('import-open');
  const dialog = await waitFor(() => {
    const el = one('import-dialog');
    if (!el) throw new Error('import-dialog is not open');
    return el;
  });
  await fireEvent.input(one('import-text', dialog)!, {
    target: { value: '{"info":{}}' },
  });
  await fireEvent.click(one('import-preview-text', dialog)!);
  const commit = await waitFor(() => {
    const el = one('import-commit', dialog) as HTMLButtonElement;
    expect(el.disabled).toBe(false);
    return el;
  });
  await fireEvent.click(commit);
  await waitFor(() => expect(calls('import_commit')).toHaveLength(1));
  await waitFor(() => expect(one('import-dialog')).toBeNull());
}

/** The toast carrying the Undo of the import. */
function importToast(): HTMLElement {
  const undo = one('import-undo');
  const toast = undo?.closest<HTMLElement>('[data-testid="toast"]');
  if (!toast) throw new Error('no import toast');
  return toast;
}

afterEach(() => {
  toasts.clear();
  setLang('en');
});

describe('t26 import toast lists only commit-added warnings', () => {
  it('t26_preview_warnings_are_not_relisted_in_the_toast', async () => {
    for (const w of [SCRIPT_A, SCRIPT_B, RENAMED, PLAINTEXT]) expect(text(w)).not.toBe(w.code);
    await importWith([SCRIPT_A, SCRIPT_B], [SCRIPT_A, SCRIPT_B, RENAMED, PLAINTEXT]);
    await waitFor(() => expect(importToast().textContent).toContain(text(RENAMED)));
    const body = document.body.textContent ?? '';
    expect(body).toContain(text(PLAINTEXT));
    expect(body).not.toContain(text(SCRIPT_A));
    expect(body).not.toContain(text(SCRIPT_B));
  });

  it('t26_no_commit_added_warning_lists_nothing', async () => {
    await importWith([SCRIPT_A, SCRIPT_B], [SCRIPT_A, SCRIPT_B]);
    await waitFor(() => importToast());
    const body = document.body.textContent ?? '';
    expect(body).not.toContain(text(SCRIPT_A));
    expect(body).not.toContain(text(SCRIPT_B));
  });
});

describe('t26 import toast is never stuck', () => {
  it('t26_toast_with_warnings_can_be_dismissed', async () => {
    await importWith([], [RENAMED, PLAINTEXT]);
    const toast = await waitFor(() => {
      const el = importToast();
      expect(el.textContent).toContain(text(RENAMED));
      return el;
    });
    // Any button of the toast other than Undo that closes it; Undo would delete the import.
    const candidates = Array.from(toast.querySelectorAll<HTMLElement>('button, [role="button"]')).filter(
      (b) => b.dataset.testid !== 'import-undo',
    );
    expect(candidates.length).toBeGreaterThan(0);
    for (const button of candidates) {
      if (!toast.isConnected) break;
      await fireEvent.click(button);
    }
    await waitFor(() => expect(toast.isConnected).toBe(false));
    expect(document.body.textContent).not.toContain(text(RENAMED));
    expect(calls('item_delete')).toEqual([]);
  });
});
