// AC-14.d, AC-14.e: the code snippet dialog (`request-code` on the open request tab,
// `ctx-copy-snippet` on a request row) with 12 languages in `SnippetLang` order, copy and
// translated warnings, remembered language; Postman export of a collection/folder row
// through the save dialog with a success toast; Copy as cURL through the snippet command.

import { fireEvent, waitFor } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import {
  ID,
  arg,
  bootWorkspace,
  callCount,
  clipboard,
  contextMenu,
  lastCall,
  menuItem,
  openMenu,
  openRequest,
  row,
  tr,
  type Json,
} from '../harness';
import { find, runFromPalette, settle, trCode } from '../m2/helpers';
import { closeDialog } from '../m3b/helpers';

const dialog = vi.hoisted(() => ({ open: vi.fn(), save: vi.fn() }));
vi.mock('@tauri-apps/plugin-dialog', () => dialog);

/** `SnippetLang::ALL` serde ids, in order. */
const LANGS = [
  'curl',
  'httpie',
  'wget',
  'rust-reqwest',
  'js-fetch',
  'python-requests',
  'go-nethttp',
  'php',
  'java',
  'csharp',
  'swift',
  'kotlin',
];

const JAVA_WARNING = { code: 'export.header_unsupported', message: 'header', args: { lang: 'java', name: 'Host' } };

function snippetText(a: Json): string {
  return `snippet ${arg(a, 'lang')} of ${arg(a, 'id')}`;
}

async function boot(handlers: Record<string, (a: Json) => unknown> = {}) {
  return bootWorkspace({
    handlers: {
      request_export_snippet: (a: Json) => ({
        text: snippetText(a),
        warnings: arg(a, 'lang') === 'java' ? [JAVA_WARNING] : [],
      }),
      collection_export: (a: Json) => ({
        path: arg(a, 'path'),
        bytes: 42,
        warnings: [
          { code: 'export.credential_masked', message: 'm', args: { location: 'Users / List users.header Authorization' } },
          { code: 'export.example_body_skipped', message: 's', args: { location: 'Users / List users / Big' } },
        ],
      }),
      ...handlers,
    },
  });
}

/** Right-clicks `el` and runs `id` from its "Export as" submenu. */
async function exportAs(el: HTMLElement, id: string) {
  const sub = menuItem((await openMenu(el)).menu, 'ctx-export');
  const child = sub.items?.find((i) => 'id' in i && i.id === id);
  if (!child || !('action' in child)) throw new Error(`no ${id} under ctx-export`);
  await child.action();
  await waitFor(() => undefined);
}

/** The language options of the snippet sheet's list, in order. */
function langOptions(): HTMLElement[] {
  return Array.from(document.querySelectorAll<HTMLElement>('[data-testid="snippet-dialog"] [role="listbox"] [role="option"]'));
}

const langOf = (option: HTMLElement) => (option.dataset.testid ?? '').replace(/^snippet-lang-/, '');

async function pickLang(lang: string) {
  await fireEvent.click(await find(`snippet-lang-${lang}`));
}

function selectedLang(): string {
  const on = langOptions().filter((o) => o.getAttribute('aria-selected') === 'true');
  expect(on).toHaveLength(1);
  return langOf(on[0]);
}

beforeEach(() => {
  dialog.open.mockReset();
  dialog.save.mockReset();
});

describe('AC-14.d code snippet dialog', () => {
  it('ac14_d request-code opens the dialog with 12 languages in SnippetLang order', async () => {
    await boot();
    await openRequest(ID.list);
    await runFromPalette('request-code');
    await find('snippet-dialog');
    const values = langOptions().map(langOf);
    expect(values).toEqual(LANGS);
  });

  it('ac14_d changing the language calls request_export_snippet and shows the text; copy writes it', async () => {
    await boot();
    await openRequest(ID.list);
    await runFromPalette('request-code');
    await find('snippet-dialog');
    await pickLang('python-requests');
    await waitFor(() => expect(arg(lastCall('request_export_snippet'), 'lang')).toBe('python-requests'));
    expect(arg(lastCall('request_export_snippet'), 'id')).toBe(ID.list);
    const want = snippetText({ id: ID.list, lang: 'python-requests' });
    await waitFor(() => expect((document.querySelector('[data-testid="snippet-code"]')?.textContent ?? '')).toContain(want));

    await fireEvent.click(await find('snippet-copy'));
    await waitFor(() => expect(clipboard.writeText).toHaveBeenCalledWith(want));
  });

  it('ac14_d warnings are translated by code', async () => {
    await boot();
    await openRequest(ID.list);
    await runFromPalette('request-code');
    await find('snippet-dialog');
    await pickLang('java');
    const warning = await find('snippet-warning');
    await waitFor(() => expect(warning.textContent ?? '').toContain(trCode('en', JAVA_WARNING.code, JAVA_WARNING.args)));
  });

  it('ac14_d ctx-copy-snippet on a request row opens the dialog; reopening keeps the last language', async () => {
    await boot();
    await contextMenu(await row(ID.list), 'ctx-copy-snippet');
    await find('snippet-dialog');
    await pickLang('kotlin');
    await waitFor(() => expect(arg(lastCall('request_export_snippet'), 'lang')).toBe('kotlin'));
    await closeDialog('snippet-dialog');

    await contextMenu(await row(ID.list), 'ctx-copy-snippet');
    await find('snippet-dialog');
    expect(selectedLang()).toBe('kotlin');
    await waitFor(() => expect(arg(lastCall('request_export_snippet'), 'lang')).toBe('kotlin'));
  });
});

describe('AC-14.e Postman export and Copy as cURL', () => {
  it('ac14_e ctx-export ▸ ctx-export-postman → save dialog → collection_export → toast with warning count', async () => {
    await boot();
    dialog.save.mockResolvedValue('/out/Users.postman_collection.json');
    await exportAs(await row(ID.users), 'ctx-export-postman');
    await waitFor(() => expect(callCount('collection_export')).toBe(1));
    const options = dialog.save.mock.calls[0]?.[0] as Json;
    expect(options?.defaultPath).toBe('users.postman_collection.json');
    const call = lastCall('collection_export');
    expect(arg(call, 'id')).toBe(ID.users);
    expect(arg(call, 'format')).toBe('postman');
    expect(arg(call, 'path')).toBe('/out/Users.postman_collection.json');
    const done = tr('en', 'export-done', { format: tr('en', 'export-format-postman'), warnings: 2 });
    await waitFor(() => expect(document.body.textContent ?? '').toContain(done));
  });

  it('ac14_e ctx-export ▸ ctx-export-postman works on a folder row too', async () => {
    await boot();
    dialog.save.mockResolvedValue('/out/Auth.postman_collection.json');
    await exportAs(await row(ID.auth), 'ctx-export-postman');
    await waitFor(() => expect(callCount('collection_export')).toBe(1));
    expect((dialog.save.mock.calls[0]?.[0] as Json)?.defaultPath).toBe('auth.postman_collection.json');
    expect(arg(lastCall('collection_export'), 'id')).toBe(ID.auth);
  });

  it('ac14_e cancelling the save dialog exports nothing', async () => {
    await boot();
    dialog.save.mockResolvedValue(null);
    await exportAs(await row(ID.users), 'ctx-export-postman');
    await waitFor(() => expect(dialog.save).toHaveBeenCalled());
    await settle(50);
    expect(callCount('collection_export')).toBe(0);
  });

  it('ac14_e ctx-copy-curl copies the curl snippet', async () => {
    await boot();
    await contextMenu(await row(ID.list), 'ctx-copy-curl');
    await waitFor(() => expect(callCount('request_export_snippet')).toBe(1));
    const call = lastCall('request_export_snippet');
    expect(arg(call, 'id')).toBe(ID.list);
    expect(arg(call, 'lang')).toBe('curl');
    await waitFor(() => expect(clipboard.writeText).toHaveBeenCalledWith(snippetText({ id: ID.list, lang: 'curl' })));
    expect(callCount('request_export_curl')).toBe(0);
  });
});
