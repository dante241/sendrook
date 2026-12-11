// After an import, the status message lists only what the commit added — the report minus the
// preview's warnings — and a status message with warnings can always be dismissed. Driven through the app: palette `import-open`, paste, preview, commit.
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
import { notify } from '../../stores/notify';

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
        inputs: 1,
        sources: [
          {
            path: '',
            name: 'Pasted text',
            files: 0,
            format: 'postman_collection',
            error: null,
            items: [
              { key: 'i-c', kind: 'collection', name: 'Shop', rename: null, folders: 0, requests: 2, variables: 0, included_default: true },
              { key: 'i-e', kind: 'environment', name: 'dev', rename: null, folders: 0, requests: 0, variables: 1, included_default: true },
            ],
            examples: 0,
            scripts: 0,
            secrets: 0,
            warnings: preview,
          },
        ],
        secret_names: [],
        warnings: [],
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
  // The sheet stays on its Done step until closed.
  const close = await waitFor(() => {
    const el = one('import-close', dialog);
    if (!el) throw new Error('no import-close');
    return el;
  });
  await fireEvent.click(close);
  await waitFor(() => expect(one('import-dialog')).toBeNull());
}

/** The status message carrying the Undo of the import. */
function importToast(): HTMLElement {
  const undo = one('status-message-undo');
  const msg = undo?.closest<HTMLElement>('[data-testid="status-message"]');
  if (!msg) throw new Error('no import status message');
  return msg;
}

/** Opens the warnings sheet of the import's status message; its text. */
async function warningsText(): Promise<string> {
  const button = await waitFor(() => {
    const el = importToast().querySelector<HTMLElement>('[data-testid="status-message-warnings"]');
    if (!el) throw new Error('no warnings button');
    return el;
  });
  await fireEvent.click(button);
  const sheet = await waitFor(() => {
    const el = one('warnings-sheet');
    if (!el) throw new Error('no warnings sheet');
    return el;
  });
  return sheet.textContent ?? '';
}

afterEach(() => {
  notify.clear();
  setLang('en');
});

describe('t26 import status message lists only commit-added warnings', () => {
  it('t26_preview_warnings_are_not_relisted_in_the_status_message', async () => {
    for (const w of [SCRIPT_A, SCRIPT_B, RENAMED, PLAINTEXT]) expect(text(w)).not.toBe(w.code);
    await importWith([SCRIPT_A, SCRIPT_B], [SCRIPT_A, SCRIPT_B, RENAMED, PLAINTEXT]);
    const listed = await warningsText();
    expect(listed).toContain(text(RENAMED));
    expect(listed).toContain(text(PLAINTEXT));
    const body = document.body.textContent ?? '';
    expect(body).not.toContain(text(SCRIPT_A));
    expect(body).not.toContain(text(SCRIPT_B));
  });

  it('t26_no_commit_added_warning_lists_nothing', async () => {
    await importWith([SCRIPT_A, SCRIPT_B], [SCRIPT_A, SCRIPT_B]);
    await waitFor(() => importToast());
    expect(importToast().querySelector('[data-testid="status-message-warnings"]')).toBeNull();
    const body = document.body.textContent ?? '';
    expect(body).not.toContain(text(SCRIPT_A));
    expect(body).not.toContain(text(SCRIPT_B));
  });
});

describe('t26 import status message is never stuck', () => {
  it('t26_status_message_with_warnings_can_be_dismissed', async () => {
    await importWith([], [RENAMED, PLAINTEXT]);
    const toast = await waitFor(() => {
      const el = importToast();
      expect(el.querySelector('[data-testid="status-message-warnings"]')).not.toBeNull();
      return el;
    });
    // Any button of the message other than Undo or the warnings list that closes it; Undo would
    // delete the import.
    const candidates = Array.from(toast.querySelectorAll<HTMLElement>('button, [role="button"]')).filter(
      (b) => b.dataset.testid !== 'status-message-undo' && b.dataset.testid !== 'status-message-warnings',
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
