// The Import sheet on the macOS design: read-only steps Source / Review / Done that follow the flow,
// Back to the source, the "Import into" pop-up listing the workspace, collections and folders
// (defaulting to where the sheet was opened), the preview warnings in a design table, and a Done step
// whose only action closes the sheet. Driven through the app like a user.
import { fireEvent, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import {
  ID,
  bootWorkspace,
  calls,
  defaultRequests,
  envSnapshot,
  menuItem,
  one,
  openMenu,
  row,
  treeOf,
} from '../../../../tests/acceptance/harness';
import { availability, executeCommand } from '../../commands';
import { setLang, t, tCode } from '../../i18n';
import { notify } from '../../stores/notify';

const PREVIEW_ID = '01HXIMPM4R000000000000P001';
const CREATED = ['01HXIMPM4R000000000000C001'];
const WARNINGS: { code: string; args: Record<string, string>; message: string }[] = [
  { code: 'import.script_kept', args: { location: 'Shop/Login' }, message: 'kept' },
  { code: 'import.auth_unsupported', args: { location: 'Shop/Pay', kind: 'hawk' }, message: 'skipped' },
];
/** A pasted batch: one collection, Shop (2 folders, 6 requests), with the warnings above. */
const PREVIEW = {
  id: PREVIEW_ID,
  inputs: 1,
  sources: [
    {
      path: '',
      name: 'Pasted text',
      files: 0,
      format: 'curl',
      error: null,
      items: [{ key: 'i-shop', kind: 'collection', name: 'Shop', rename: null, folders: 2, requests: 6, variables: 0, included_default: true }],
      examples: 0,
      scripts: 0,
      secrets: 0,
      warnings: WARNINGS,
    },
  ],
  secret_names: [],
  warnings: [],
};

async function boot() {
  return bootWorkspace({
    envSnapshot: envSnapshot({ revision: 3 }),
    handlers: {
      import_preview_text: () => PREVIEW,
      import_commit: () => ({ created: CREATED, environments: [], tree: treeOf(defaultRequests()), warnings: [] }),
    },
  });
}

function sheet(): HTMLElement {
  const el = one('import-dialog');
  if (!el) throw new Error('import-dialog is not open');
  return el;
}

function control(id: string): HTMLElement {
  const el = one(id, sheet());
  if (!el) throw new Error(`no ${id} in import-dialog`);
  return el;
}

/** The step the Segmented shows as current. */
function currentStep(): string {
  const on = ['source', 'review', 'done'].filter((s) => control(`import-step-${s}`).getAttribute('aria-pressed') === 'true');
  expect(on).toHaveLength(1);
  return on[0];
}

async function openFromPalette() {
  await waitFor(() => expect(availability('import-open').enabled).toBe(true), { timeout: 3000 });
  await executeCommand('import-open');
  await waitFor(() => sheet(), { timeout: 3000 });
}

async function openFromRow(id: string) {
  await executeCommand('expand-all');
  const { menu } = await openMenu(await row(id));
  await menuItem(menu, 'ctx-import').action();
  await waitFor(() => sheet(), { timeout: 3000 });
}

async function toReview(text = 'curl https://x.test') {
  await fireEvent.input(control('import-text'), { target: { value: text } });
  await fireEvent.click(control('import-preview-text'));
  await waitFor(() => expect(currentStep()).toBe('review'));
}

const into = () => control('import-into') as HTMLSelectElement;
const footButtons = () => Array.from(sheet().querySelectorAll<HTMLButtonElement>('.sheet-foot button'));

afterEach(() => {
  notify.clear();
  setLang('en');
});

describe('import steps', () => {
  it('steps_follow_source_review_done_and_ignore_clicks', async () => {
    await boot();
    await openFromPalette();
    expect(currentStep()).toBe('source');
    expect(control('import-step-source').closest('.seg')).not.toBeNull();
    // Showing where the import is, the steps are no Tab stop: the sheet opens on its first action.
    const steps = ['source', 'review', 'done'].map((s) => control(`import-step-${s}`));
    expect(steps.map((s) => s.tabIndex)).toEqual([-1, -1, -1]);
    expect(steps).not.toContain(document.activeElement);
    await toReview();
    // The steps only reflect the flow: clicking one does not move to it.
    await fireEvent.click(control('import-step-source'));
    expect(currentStep()).toBe('review');
    expect(one('import-into', sheet())).not.toBeNull();
    await fireEvent.click(control('import-commit'));
    await waitFor(() => expect(currentStep()).toBe('done'));
    expect(calls('import_commit')).toHaveLength(1);
    // Done: one action left, the default button, which closes the sheet.
    const buttons = footButtons();
    expect(buttons.map((b) => b.dataset.testid)).toEqual(['import-close']);
    expect(buttons[0].classList.contains('def')).toBe(true);
    await fireEvent.click(buttons[0]);
    await waitFor(() => expect(one('import-dialog')).toBeNull());
  });

  it('back_returns_to_the_source_with_the_pasted_text', async () => {
    await boot();
    await openFromPalette();
    await toReview('curl https://kept.test');
    // Review: Add Files… and Back on the left, Cancel, then Import as the last, default button.
    expect(footButtons().map((b) => b.dataset.testid)).toEqual(['import-add-files', 'import-back', 'import-cancel', 'import-commit']);
    expect(footButtons().at(-1)!.classList.contains('def')).toBe(true);
    await fireEvent.click(control('import-back'));
    await waitFor(() => expect(currentStep()).toBe('source'));
    expect((control('import-text') as HTMLTextAreaElement).value).toBe('curl https://kept.test');
    expect(calls('import_commit')).toEqual([]);
  });
});

describe('import review', () => {
  it('warnings_are_rows_of_a_design_table', async () => {
    await boot();
    await openFromPalette();
    await toReview();
    // The warnings table is the one named by the "N warnings" count above it.
    const count = sheet().querySelector<HTMLElement>('b.count')!;
    expect(count.textContent).toBe(t('import-warnings-count', { count: WARNINGS.length }));
    const table = sheet().querySelector(`table.tbl[data-table][aria-labelledby="${count.id}"]`);
    expect(table).not.toBeNull();
    const rows = Array.from(table!.querySelectorAll<HTMLElement>('[data-testid="import-warning"]'));
    expect(rows.map((r) => r.dataset.code)).toEqual(WARNINGS.map((w) => w.code));
    for (const [i, w] of WARNINGS.entries()) expect(rows[i].textContent).toContain(tCode(w.code, w.args));
  });

  it('import_into_lists_workspace_collections_and_folders_and_defaults_to_the_workspace', async () => {
    await boot();
    await openFromPalette();
    await toReview();
    expect(Array.from(into().options).map((o) => o.value)).toEqual([
      'Workspace',
      `Collection:${ID.users}`,
      `Folder:${ID.auth}`,
      `Collection:${ID.admin}`,
    ]);
    expect(into().value).toBe('Workspace');
    // A folder is named with its collection.
    const folder = Array.from(into().options).find((o) => o.value === `Folder:${ID.auth}`)!;
    expect(folder.textContent).toContain('Users');
    expect(folder.textContent).toContain('Auth');
  });

  it('import_into_choice_is_the_commit_parent', async () => {
    await boot();
    await openFromPalette();
    await toReview();
    await fireEvent.change(into(), { target: { value: `Folder:${ID.auth}` } });
    await fireEvent.click(control('import-commit'));
    await waitFor(() => expect(calls('import_commit')).toHaveLength(1));
    expect(calls('import_commit')[0]).toEqual({ id: PREVIEW_ID, parent: { Folder: ID.auth }, include: ['i-shop'], expectedVarsRevision: 3 });
  });

  it('import_into_defaults_to_the_row_the_sheet_was_opened_on', async () => {
    await boot();
    await openFromRow(ID.admin);
    await toReview();
    expect(into().value).toBe(`Collection:${ID.admin}`);
  });
});
