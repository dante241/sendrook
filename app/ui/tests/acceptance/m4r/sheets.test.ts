// Dialogs as Sheets: role, primary button last in the footer, Esc/Tab/focus return (AC-22.a/b),
// Import in three steps with Undo (AC-22.c/d), Code Snippet (AC-22.e), Cookies with search and
// the Clear All alert (AC-22.f/g, AC-09.d).
//
// | Clause  | Tests |
// | AC-09.d | ac09_d_clear_all_cookies_asks_first |
// | AC-22.a | ac22_a_dialogs_are_sheets_with_primary_last, ac22_a_dialog_sources_use_sheet |
// | AC-22.b | ac22_b_escape_closes_tab_stays_focus_returns |
// | AC-22.c | ac22_c_import_steps_and_review |
// | AC-22.d | ac22_d_import_commit_done_status_undo |
// | AC-22.e | ac22_e_code_snippet_sheet |
// | AC-22.f | ac22_f_cookies_search_add_remove_done |
// | AC-22.g | ac22_g_cookies_search_without_match_is_empty |

import { fireEvent, waitFor } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { byTestId, callCount, clipboard, envSnapshot, one, openRequest, treeOf, typeInto, type Json } from '../harness';
import { trCode } from '../m2/helpers';
import { cookie } from '../m3b/helpers';
import { ID, bootShop, calledTimes, click, dialogs, find, gone, lastArg, load, settle, shopRequests, statusMessage, text, uiSources } from './helpers';

const dialog = vi.hoisted(() => ({ open: vi.fn(), save: vi.fn(), ask: vi.fn(), message: vi.fn(), confirm: vi.fn() }));
vi.mock('@tauri-apps/plugin-dialog', () => dialog);

beforeEach(() => {
  for (const f of Object.values(dialog)) f.mockReset();
});

const LANGS = ['curl', 'httpie', 'wget', 'rust-reqwest', 'js-fetch', 'python-requests', 'go-nethttp', 'php', 'java', 'csharp', 'swift', 'kotlin'];

function cookieWorld(rows: Json[] = [cookie('api.shop.example', 'sid', 'a1'), cookie('cdn.example', 'theme', 'dark'), cookie('api.shop.example', 'csrf', 'z')]) {
  const state = { revision: 1, cookies: rows };
  return {
    cookie_list: () => state,
    cookie_set: (a: Json) => {
      state.cookies = [...state.cookies, a.row];
      state.revision++;
      return state;
    },
    cookie_delete: (a: Json) => {
      state.cookies = state.cookies.filter((c) => !(c.domain === a.domain && c.name === a.name));
      state.revision++;
      return state;
    },
    cookie_clear: () => {
      state.cookies = [];
      state.revision++;
      return state;
    },
  };
}

async function openCookies(rows?: Json[]) {
  await bootShop({ handlers: cookieWorld(rows) as Json });
  await openRequest(ID.list, true);
  await click('cookies-open');
  return find('cookies-search');
}

async function run(id: string) {
  const { executeCommand } = await load<Json>('lib/commands.ts');
  await executeCommand(id);
}

function topDialog(): HTMLElement {
  const all = dialogs('dialog');
  if (!all.length) throw new Error('no dialog open');
  return all[all.length - 1];
}

function primaryLast(box: HTMLElement) {
  const foot = box.querySelector('.sheet-foot');
  expect(foot, '.sheet-foot').not.toBeNull();
  const buttons = Array.from(foot!.querySelectorAll('button'));
  const last = buttons[buttons.length - 1];
  expect(last.classList.contains('btn') && last.classList.contains('def'), 'primary .btn.def is last').toBe(true);
}

describe('sheets', () => {
  it('ac22_a_dialogs_are_sheets_with_primary_last', async () => {
    await bootShop({ handlers: cookieWorld() as Json });
    await openRequest(ID.list, true);
    for (const opener of ['request-snippet', 'cookies-open']) {
      await click(opener);
      const box = await waitFor(topDialog);
      expect(box.classList.contains('sheet') || box.querySelector('.sheet') !== null || box.closest('.sheet') !== null).toBe(true);
      primaryLast(box.closest('.sheet') ?? box);
      await fireEvent.keyDown(document.activeElement ?? box, { key: 'Escape' });
      await waitFor(() => expect(dialogs('dialog')).toHaveLength(0));
    }
    await run('import-open');
    primaryLast(await waitFor(topDialog));
  });

  it('ac22_a_dialog_sources_use_sheet', () => {
    const names = ['PromptVariablesDialog', 'SecretUnlockDialog', 'SaveExampleDialog', 'ItemConfigDialog', 'DeviceCodeDialog', 'ImportDialog', 'CodeSnippetDialog', 'CookiesDialog'];
    const files = uiSources('src/lib/components', /\.svelte$/);
    for (const n of names) {
      const f = files.find(([p]) => p.endsWith(`/${n}.svelte`));
      expect(f, n).toBeDefined();
      expect(f![1], `${n} renders Sheet`).toMatch(/<Sheet\b/);
      expect(f![1], `${n} has no Modal`).not.toMatch(/<Modal\b/);
    }
  });

  it('ac22_b_escape_closes_tab_stays_focus_returns', async () => {
    await bootShop({ handlers: cookieWorld() as Json });
    await openRequest(ID.list, true);
    for (const opener of ['request-snippet', 'cookies-open']) {
      const button = await find(opener);
      button.focus();
      await fireEvent.click(button);
      const box = await waitFor(topDialog);
      const focusables = Array.from(box.querySelectorAll<HTMLElement>('button:not([disabled]), input, select, textarea, [tabindex="0"]'));
      const last = focusables[focusables.length - 1];
      last.focus();
      await fireEvent.keyDown(last, { key: 'Tab' });
      expect(box.contains(document.activeElement), `${opener}: Tab stays in the sheet`).toBe(true);
      await fireEvent.keyDown(document.activeElement!, { key: 'Escape' });
      await waitFor(() => expect(dialogs('dialog')).toHaveLength(0));
      await waitFor(() => expect(document.activeElement).toBe(one(opener)));
    }
  });

  it('ac22_b_import_sheet_escape_closes_tab_stays_focus_returns', async () => {
    await bootShop({ handlers: importHandlers() });
    const opener = await find('sidebar-filter');
    const field = (opener instanceof HTMLInputElement ? opener : opener.querySelector('input'))!;
    field.focus();
    await run('import-open');
    const box = await waitFor(topDialog);
    expect(box.closest('.sheet') ?? box).toBe(one('import-dialog'));
    await waitFor(() => expect(box.contains(document.activeElement)).toBe(true));
    const focusables = Array.from(box.querySelectorAll<HTMLElement>('button:not([disabled]), input, select, textarea, [tabindex="0"]'));
    const last = focusables[focusables.length - 1];
    last.focus();
    await fireEvent.keyDown(last, { key: 'Tab' });
    expect(box.contains(document.activeElement), 'Tab stays in the import sheet').toBe(true);
    await fireEvent.keyDown(document.activeElement!, { key: 'Escape' });
    await waitFor(() => expect(dialogs('dialog')).toHaveLength(0));
    await waitFor(() => expect(document.activeElement).toBe(field));
  });
});

const PREVIEW_ID = '01HXACCEPTP0000000000000P1';
const CREATED = '01HXACCEPTC0000000000000C9';
const WARNING = { code: 'import.auth_unsupported', message: 'm', args: { kind: 'ntlm', location: 'Shop API / Orders' } };
const COMMIT_WARNING = { code: 'import.env_renamed', message: 'r', args: { from: 'Dev', to: 'Dev (2)' } };

function importHandlers(): Json {
  return {
    import_preview_paths: () => ({
      id: PREVIEW_ID,
      inputs: 1,
      sources: [
        {
          path: '/data/shop.postman_collection.json',
          name: 'shop.postman_collection.json',
          files: 1,
          format: 'postman_collection',
          error: null,
          items: [
            { key: 'k-shop', kind: 'collection', name: 'Shop API', rename: null, folders: 2, requests: 6, variables: 0, included_default: true },
            { key: 'k-dev', kind: 'environment', name: 'Dev', rename: null, folders: 0, requests: 0, variables: 1, included_default: true },
            { key: 'k-stage', kind: 'environment', name: 'Stage', rename: null, folders: 0, requests: 0, variables: 1, included_default: true },
            { key: 'k-prod', kind: 'environment', name: 'Prod', rename: null, folders: 0, requests: 0, variables: 1, included_default: true },
          ],
          examples: 4,
          scripts: 0,
          secrets: 0,
          warnings: [WARNING],
        },
      ],
      secret_names: [],
      warnings: [],
    }),
    import_commit: () => ({ created: [CREATED], environments: [], tree: treeOf(shopRequests()), warnings: [WARNING, COMMIT_WARNING] }),
  };
}

async function toReview() {
  await bootShop({ envSnapshot: envSnapshot({ revision: 5 }), handlers: importHandlers() });
  await run('import-open');
  const step = await find('import-step-source');
  expect(step.getAttribute('aria-pressed') ?? step.getAttribute('aria-current')).toMatch(/true|step/);
  dialog.open.mockResolvedValue('/data/shop.postman_collection.json');
  await click('import-pick');
  await calledTimes('import_preview_paths', 1);
  return find('import-step-review');
}

describe('import', () => {
  it('ac22_c_import_steps_and_review', async () => {
    const review = await toReview();
    const seg = review.closest('.seg');
    expect(seg, 'steps are a Segmented').not.toBeNull();
    await waitFor(() => expect(review.getAttribute('aria-pressed') ?? review.getAttribute('aria-current')).toMatch(/true|step/));
    expect(one('import-step-source')!.getAttribute('aria-pressed') ?? 'false').toBe('false');
    // One row per previewed item: the collection with its requests, then its environments.
    const rows = byTestId('import-row');
    expect(rows.map((r) => r.dataset.key)).toEqual(['k-shop', 'k-dev', 'k-stage', 'k-prod']);
    expect(text(one('import-row-requests', rows[0]))).toBe('6');
    expect(text(await find('import-scripts-examples'))).toContain('4');
    // The warnings table is the one named by the warning count above it.
    const count = document.querySelector<HTMLElement>('[role="dialog"] .count[id]');
    expect(count, 'warning count').not.toBeNull();
    const table = document.querySelector(`[role="dialog"] table.tbl[data-table][aria-labelledby="${count!.id}"]`);
    expect(table, 'warnings table').not.toBeNull();
    expect(text(table)).toContain(trCode('en', WARNING.code, WARNING.args));
    const into = await find('import-into');
    expect(into.querySelector('select') ?? (into instanceof HTMLSelectElement ? into : null)).not.toBeNull();
    await click('import-step-source');
    expect(one('import-step-review')).not.toBeNull();
    await find('import-commit');
  });

  it('ac22_d_import_commit_done_status_undo', async () => {
    await toReview();
    const commit = await find('import-commit');
    await waitFor(() => expect((commit as HTMLButtonElement).disabled).toBe(false));
    await fireEvent.click(commit);
    await calledTimes('import_commit', 1);
    const done = await find('import-step-done');
    await waitFor(() => expect(done.getAttribute('aria-pressed') ?? done.getAttribute('aria-current')).toMatch(/true|step/));
    const msg = await statusMessage();
    expect(text(msg)).toContain('Imported');
    await find('status-message-warnings', msg);
    await click('status-message-undo', msg);
    await calledTimes('item_delete', 1);
    expect(lastArg('item_delete', 'ids')).toEqual([CREATED]);
  });
});

describe('code snippet', () => {
  it('ac22_e_code_snippet_sheet', async () => {
    await bootShop({ handlers: { request_export_snippet: (a: Json) => ({ text: `snippet for ${a.lang}`, warnings: [] }) } as Json });
    await openRequest(ID.list, true);
    await click('request-snippet');
    const box = await waitFor(topDialog);
    const list = box.querySelector('[role="listbox"]');
    expect(list).not.toBeNull();
    for (const id of LANGS) expect(one(`snippet-lang-${id}`, list!), id).not.toBeNull();
    await click('snippet-lang-python-requests', box);
    const code = await waitFor(() => {
      const c = box.querySelector<HTMLElement>('.code');
      if (!c || !text(c).includes('python-requests')) throw new Error('code not shown');
      return c;
    });
    expect(getComputedStyle(code).userSelect === 'none').toBe(false);
    const copy = await find('snippet-copy', box);
    expect(copy.classList.contains('def')).toBe(true);
    await fireEvent.click(copy);
    await waitFor(() => expect(clipboard.writeText).toHaveBeenCalledWith('snippet for python-requests'));
    await click('snippet-done', box);
    await waitFor(() => expect(dialogs('dialog')).toHaveLength(0));
  });
});

describe('cookies', () => {
  it('ac22_f_cookies_search_add_remove_done', async () => {
    const search = await openCookies();
    await waitFor(() => expect(byTestId('cookie-row')).toHaveLength(3));
    const input = (search instanceof HTMLInputElement ? search : search.querySelector('input'))!;
    await typeInto(input, 'cdn');
    await waitFor(() => expect(byTestId('cookie-row')).toHaveLength(1));
    await typeInto(input, 'CSRF');
    await waitFor(() => expect(byTestId('cookie-row').map((r) => text(r))).toEqual([expect.stringContaining('csrf')]));
    await typeInto(input, '');
    await waitFor(() => expect(byTestId('cookie-row')).toHaveLength(3));
    expect(one('cookie-add')).not.toBeNull();
    const remove = byTestId('cookie-remove')[0];
    await fireEvent.click(remove);
    await calledTimes('cookie_delete', 1);
    await click('cookies-done');
    await waitFor(() => expect(dialogs('dialog')).toHaveLength(0));
  });

  it('ac22_g_cookies_search_without_match_is_empty', async () => {
    const search = await openCookies();
    const input = (search instanceof HTMLInputElement ? search : search.querySelector('input'))!;
    await typeInto(input, 'zzz');
    await waitFor(() => expect(byTestId('cookie-row')).toHaveLength(0));
    expect(topDialog().querySelector('.empty, .side-empty')).not.toBeNull();
  });

  it('ac09_d_clear_all_cookies_asks_first', async () => {
    await openCookies();
    await click('cookies-clear-all');
    const alert = await find('cookies-clear-alert');
    expect(alert.getAttribute('role') ?? alert.querySelector('[role="alertdialog"]')?.getAttribute('role')).toBe('alertdialog');
    await click('cookies-clear-cancel');
    await gone('cookies-clear-alert');
    await settle(50);
    expect(callCount('cookie_clear')).toBe(0);
    await click('cookies-clear-all');
    await click('cookies-clear-confirm', await find('cookies-clear-alert'));
    await calledTimes('cookie_clear', 1);
  });
});

