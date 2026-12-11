// AC-14.b, AC-14.c: the Import dialog — opened from the palette (`import-open`, parent =
// workspace) or the sidebar (`ctx-import` on a collection/folder row, parent = that row);
// file pick → `import_preview_paths`, pasted text → `import_preview_text`, one row per item and
// translated warnings, one `import_commit` with the vars revision, Undo → `item_delete`;
// preview errors translated with commit disabled; cancelling commits nothing.

import { fireEvent, waitFor } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import {
  ID,
  arg,
  bootWorkspace,
  callCount,
  contextMenu,
  envSnapshot,
  errorInfo,
  lastCall,
  row,
  typeInto,
  type Json,
} from '../harness';
import { find, gone, runFromPalette, settle, trCode } from '../m2/helpers';

const dialog = vi.hoisted(() => ({ open: vi.fn(), save: vi.fn() }));
vi.mock('@tauri-apps/plugin-dialog', () => dialog);

const PREVIEW_ID = '01HXACCEPTP0000000000000P1';
const CREATED = '01HXACCEPTC0000000000000C9';
const WARNING = {
  code: 'import.auth_unsupported',
  message: 'auth not supported',
  args: { kind: 'ntlm', location: 'Shop API / Orders / Upload receipt' },
};

function item(key: string, kind: string, name: string, patch: Json = {}): Json {
  return { key, kind, name, rename: null, folders: 0, requests: 0, variables: 0, included_default: true, ...patch };
}

/** A batch of one source holding `items` (by default the Shop API collection and three environments). */
function preview(patch: Json = {}, items: Json[] = SHOP_ITEMS): Json {
  return {
    id: PREVIEW_ID,
    inputs: 1,
    sources: [
      {
        path: '/data/shop.postman_collection.json',
        name: 'shop.postman_collection.json',
        files: 1,
        format: 'postman_collection',
        error: null,
        items,
        examples: 4,
        scripts: 0,
        secrets: 0,
        warnings: [WARNING],
        ...patch,
      },
    ],
    secret_names: [],
    warnings: [],
  };
}

const SHOP_ITEMS = [
  item('k-shop', 'collection', 'Shop API', { folders: 2, requests: 6 }),
  item('k-dev', 'environment', 'dev', { variables: 1 }),
  item('k-stage', 'environment', 'stage', { variables: 1 }),
  item('k-prod', 'environment', 'prod', { variables: 1 }),
];

function report(): Json {
  return { created: [CREATED], environments: [], tree: { root: '/ws', name: 'Acceptance', read_only: false, nodes: [] }, warnings: [] };
}

async function boot(handlers: Record<string, (a: Json) => unknown> = {}) {
  return bootWorkspace({
    envSnapshot: envSnapshot({ revision: 5 }),
    handlers: {
      import_preview_paths: () => preview(),
      import_preview_text: () =>
        preview({ path: '', name: 'Pasted text', files: 0, format: 'curl', examples: 0, warnings: [] }, [item('k-curl', 'collection', 'cURL', { requests: 1 })]),
      import_commit: () => report(),
      ...handlers,
    },
  });
}

async function pickFile(path = '/data/shop.postman_collection.json') {
  dialog.open.mockResolvedValue(path);
  await fireEvent.click(await find('import-pick'));
  await waitFor(() => expect(callCount('import_preview_paths')).toBe(1));
  await settle();
}

function commitButton(): HTMLButtonElement {
  return document.querySelector('[data-testid="import-commit"]') as HTMLButtonElement;
}

beforeEach(() => {
  dialog.open.mockReset();
  dialog.save.mockReset();
});

describe('AC-14.b import dialog', () => {
  it('ac14_b palette import-open → pick file → one row per item and translated warning', async () => {
    await boot();
    await runFromPalette('import-open');
    await find('import-dialog');
    await pickFile();
    expect(arg(lastCall('import_preview_paths'), 'paths')).toEqual(['/data/shop.postman_collection.json']);

    const rows = [...document.querySelectorAll<HTMLElement>('[data-testid="import-row"]')];
    expect(rows.map((r) => r.dataset.key)).toEqual(['k-shop', 'k-dev', 'k-stage', 'k-prod']);
    expect(rows[0].querySelector('[data-testid="import-row-name"]')?.textContent).toBe('Shop API');
    expect(rows[0].querySelector('[data-testid="import-row-requests"]')?.textContent?.trim()).toBe('6');
    expect((await find('import-scripts-examples')).textContent).toContain('4');
    const warnings = document.querySelectorAll('[data-testid="import-warning"]');
    expect(warnings.length).toBe(1);
    expect(warnings[0].textContent).toContain(trCode('en', WARNING.code, WARNING.args));
  });

  it('ac14_b pasted text → import_preview_text', async () => {
    await boot();
    await runFromPalette('import-open');
    await find('import-dialog');
    await typeInto(await find('import-text'), "curl https://x.test -H 'a: b'");
    await fireEvent.click(await find('import-preview-text'));
    await waitFor(() => expect(callCount('import_preview_text')).toBe(1));
    expect(arg(lastCall('import_preview_text'), 'text')).toBe("curl https://x.test -H 'a: b'");
    await waitFor(() => expect(document.querySelector('[data-testid="import-row-requests"]')?.textContent ?? '').toContain('1'));
  });

  it('ac14_b commit from the palette: parent Workspace, vars revision, exactly once; Undo deletes created', async () => {
    await boot();
    await runFromPalette('import-open');
    await find('import-dialog');
    await pickFile();
    await waitFor(() => expect(commitButton().disabled).toBe(false));
    await fireEvent.click(commitButton());
    await waitFor(() => expect(callCount('import_commit')).toBe(1));
    const call = lastCall('import_commit');
    expect(arg(call, 'id')).toBe(PREVIEW_ID);
    expect(arg(call, 'parent')).toEqual('Workspace');
    expect(arg(call, 'expected_vars_revision')).toBe(5);
    expect(arg(call, 'include')).toEqual(['k-shop', 'k-dev', 'k-stage', 'k-prod']);
    await settle(50);
    expect(callCount('import_commit')).toBe(1);

    await fireEvent.click(await find('status-message-undo'));
    await waitFor(() => expect(callCount('item_delete')).toBe(1));
    expect(arg(lastCall('item_delete'), 'ids')).toEqual([CREATED]);
  });

  it('ac14_b sidebar ctx-import on a collection row commits under that collection', async () => {
    await boot();
    await contextMenu(await row(ID.users), 'ctx-import');
    await find('import-dialog');
    await pickFile();
    await waitFor(() => expect(commitButton().disabled).toBe(false));
    await fireEvent.click(commitButton());
    await waitFor(() => expect(callCount('import_commit')).toBe(1));
    expect(arg(lastCall('import_commit'), 'parent')).toEqual({ Collection: ID.users });
  });

  it('ac14_b sidebar ctx-import on a folder row commits under that folder', async () => {
    await boot();
    await contextMenu(await row(ID.auth), 'ctx-import');
    await find('import-dialog');
    await pickFile();
    await waitFor(() => expect(commitButton().disabled).toBe(false));
    await fireEvent.click(commitButton());
    await waitFor(() => expect(callCount('import_commit')).toBe(1));
    expect(arg(lastCall('import_commit'), 'parent')).toEqual({ Folder: ID.auth });
  });
});

describe('AC-14.c import dialog edges', () => {
  it('ac14_c preview error is translated and commit stays disabled', async () => {
    await boot({
      import_preview_paths: () => {
        throw errorInfo('import.unknown_format');
      },
    });
    await runFromPalette('import-open');
    const dlg = await find('import-dialog');
    await pickFile();
    await waitFor(() => expect(dlg.textContent ?? '').toContain(trCode('en', 'import.unknown_format')));
    const commit = commitButton();
    expect(commit === null || commit.disabled).toBe(true);
    expect(callCount('import_commit')).toBe(0);
  });

  it('ac14_c cancel closes the dialog without committing', async () => {
    await boot();
    await runFromPalette('import-open');
    await find('import-dialog');
    await pickFile();
    await fireEvent.click(await find('import-cancel'));
    await gone('import-dialog');
    expect(callCount('import_commit')).toBe(0);
  });

  it('ac14_c cancelled file picker previews nothing', async () => {
    await boot();
    await runFromPalette('import-open');
    await find('import-dialog');
    dialog.open.mockResolvedValue(null);
    await fireEvent.click(await find('import-pick'));
    await settle(50);
    expect(callCount('import_preview_paths')).toBe(0);
    expect(callCount('import_commit')).toBe(0);
  });
});
