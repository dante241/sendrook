// Templates in the main window. The `+` menu and folder / collection rows offer "New from Template ▸"
// with every request template, a separator and Manage Templates…. Choosing one asks the engine to build
// the request (`template_instantiate`) and opens it pinned. The palette finds templates under
// "Templates". "Save as Template…" (row menu and palette) prompts for a name, offers Replace on a name
// clash and reports dropped credentials. The list follows `templates://changed` and the open workspace.
//
// | Clause  | Tests |
// | AC-26.a | ac26_a_* |
// | AC-26.b | ac26_b_* |
// | AC-26.c | ac26_c_* |
// | AC-26.d | ac26_d_* |
// | AC-26.e | ac26_e_* |
// | AC-26.f | ac26_f_* |
// | AC-26.g | ac26_g_* |
// | AC-26.h | ac26_h_* |

import { fireEvent, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import {
  arg,
  byTestId,
  defaultRequests,
  lastCall,
  menuIds,
  menus,
  openMenu,
  openRequest,
  reveal,
  row,
  tabRequestId,
  tabs,
  treeOf,
  userSettings,
  type RecordedMenu,
} from '../harness';
import { activate, openPalette, options, paletteInput, query, runFromPalette } from '../m2/helpers';
import {
  ID,
  PAGINATED,
  PAGINATED_INFO,
  JSON_BODY_INFO,
  TENANT_INFO,
  backend,
  bootMain,
  callsOf,
  closeWindow,
  codeText,
  diagnostic,
  entryOf,
  errorInfo,
  find,
  isSeparator,
  labelsOf,
  one,
  promptInput,
  answerPrompt,
  resetBackend,
  runEntry,
  saved,
  settle,
  shows,
  submenu,
  templateInfo,
  templateList,
  templatesChanged,
  text,
  type Json,
} from './helpers';

beforeEach(() => resetBackend());
afterEach(closeWindow);

const NEW_FROM_TEMPLATE = 'New from Template';
const MANAGE = 'Manage Templates…';
const ORDERS_PAGE = templateInfo('templates/orders-page.req.yaml', 'Orders page', 'request', { method: 'GET', url: '{{baseUrl}}/orders', request_kind: 'http' });

/** `template_instantiate` opens the existing request Stats, as the engine would open the new one. */
const instantiate = () => [ID.stats, treeOf(defaultRequests())];

/** Clicks `+` and returns the menu it showed. */
async function plusMenu(): Promise<RecordedMenu> {
  const before = menus.length;
  await fireEvent.click(await find('sidebar-new-request'));
  return waitFor(() => {
    if (menus.length === before) throw new Error('no + menu');
    return menus[menus.length - 1];
  });
}

/** The parent a plain new request gets from `+` right after boot (`workspace.parentFor`). */
async function newRequestParent(): Promise<Json> {
  await bootMain();
  const plus = await plusMenu();
  await runEntry(submenu(plus, 'new-menu-request'), 'new-menu-request-http');
  await waitFor(() => expect(callsOf('item_create')).toHaveLength(1));
  return arg(lastCall('item_create'), 'parent');
}

/** The last instantiate call, after one happened. */
async function instantiated(): Promise<Json> {
  await waitFor(() => expect(callsOf('template_instantiate')).toHaveLength(1));
  return lastCall('template_instantiate');
}

/** Waits for a pinned (not preview) tab of `id`. */
async function pinnedTab(id: string): Promise<void> {
  await waitFor(() => {
    const t = tabs().find((x) => tabRequestId(x) === id);
    if (!t) throw new Error(`no tab of ${id}`);
    expect(t.getAttribute('data-preview')).not.toBe('true');
  });
}

/** The open alert dialog. */
async function alertDialog(): Promise<HTMLElement> {
  return waitFor(() => {
    const a = document.querySelector<HTMLElement>('[role="alertdialog"]');
    if (!a) throw new Error('no alert dialog');
    return a;
  });
}

describe('AC-26 New from Template', () => {
  it('ac26_a_plus_menu_lists_request_templates_a_separator_and_manage', async () => {
    resetBackend({ templates: templateList([ORDERS_PAGE, PAGINATED_INFO, TENANT_INFO]) });
    await bootMain();
    const plus = await plusMenu();
    const entry = entryOf(plus.items as Json[], 'new-menu-template');
    expect(entry.label).toBe(NEW_FROM_TEMPLATE);
    const items = submenu(plus, 'new-menu-template');
    expect(labelsOf(items)).toEqual(['Orders page', 'Paginated GET', '---', MANAGE]);
    expect(isSeparator(items[2])).toBe(true);
    expect(entryOf(items, MANAGE).id).toBe('new-menu-template-manage');
  });

  it('ac26_a_folder_and_collection_rows_have_the_same_submenu', async () => {
    await bootMain();
    for (const id of [ID.auth, ID.users]) {
      const { menu } = await openMenu(await row(id));
      expect(entryOf(menu.items as Json[], 'ctx-new-template').label, id).toBe(NEW_FROM_TEMPLATE);
      expect(labelsOf(submenu(menu, 'ctx-new-template')), id).toEqual(['Paginated GET', '---', MANAGE]);
    }
  });

  it('ac26_b_plus_template_instantiates_under_the_new_request_parent_and_opens_a_pinned_tab', async () => {
    const parent = await newRequestParent();
    await bootMain({ template_instantiate: instantiate });
    await runEntry(submenu(await plusMenu(), 'new-menu-template'), 'Paginated GET');
    expect(await instantiated()).toEqual({ path: PAGINATED, parent, name: null, index: null });
    await pinnedTab(ID.stats);
  });

  it('ac26_b_row_template_instantiates_under_that_folder_or_collection', async () => {
    await bootMain({ template_instantiate: instantiate });
    const { menu } = await openMenu(await row(ID.auth));
    await runEntry(submenu(menu, 'ctx-new-template'), 'Paginated GET');
    expect(await instantiated()).toEqual({ path: PAGINATED, parent: { Folder: ID.auth }, name: null, index: null });
    await pinnedTab(ID.stats);

    await bootMain({ template_instantiate: instantiate });
    const col = await openMenu(await row(ID.users));
    await runEntry(submenu(col.menu, 'ctx-new-template'), 'Paginated GET');
    expect(await instantiated()).toEqual({ path: PAGINATED, parent: { Collection: ID.users }, name: null, index: null });
  });

  it('ac26_c_palette_finds_a_template_under_templates_and_enter_instantiates', async () => {
    const parent = await newRequestParent();
    await bootMain({ template_instantiate: instantiate });
    await openPalette();
    await query('pagin');
    const option = await waitFor(() => {
      const o = options().find((x) => x.dataset.kind === 'template');
      if (!o) throw new Error('no template option');
      return o;
    });
    expect(text(option)).toContain('Paginated GET');
    const palette = one('palette')!;
    const heading = Array.from(palette.querySelectorAll<HTMLElement>('*')).find((el) => el.children.length === 0 && text(el) === 'Templates');
    expect(heading, 'a "Templates" group heading').toBeTruthy();
    expect(heading!.compareDocumentPosition(option) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    await activate(option);
    await fireEvent.keyDown(paletteInput(), { key: 'Enter' });
    expect(await instantiated()).toEqual({ path: PAGINATED, parent, name: null, index: null });
    await pinnedTab(ID.stats);
  });
});

describe('AC-26 Save as Template', () => {
  it('ac26_d_request_row_menu_has_save_as_template_after_duplicate', async () => {
    await bootMain();
    const { menu } = await openMenu(await row(ID.list));
    const ids = menuIds(menu);
    expect(ids).toContain('ctx-save-template');
    expect(ids.indexOf('ctx-save-template')).toBe(ids.indexOf('ctx-duplicate') + 1);
    expect(entryOf(menu.items as Json[], 'ctx-save-template').label).toBe('Save as Template…');
  });

  it('ac26_d_row_menu_prompts_with_the_request_name_and_saves', async () => {
    await bootMain();
    const { menu } = await openMenu(await row(ID.list));
    await runEntry(menu.items as Json[], 'ctx-save-template');
    expect((await promptInput()).value).toBe('List users');
    await answerPrompt();
    await waitFor(() => expect(callsOf('template_save_request')).toEqual([{ request_id: ID.list, name: 'List users', replace: false }]));
  });

  it('ac26_d_palette_template_save_saves_the_active_request', async () => {
    await bootMain();
    await openRequest(ID.list, true);
    await runFromPalette('template-save', '>');
    expect((await promptInput()).value).toBe('List users');
    await answerPrompt('Users list');
    await waitFor(() => expect(callsOf('template_save_request')).toEqual([{ request_id: ID.list, name: 'Users list', replace: false }]));
  });

  const clash = () => ({
    template_save_request: (a: Json) => {
      if (!a.replace) throw errorInfo('request_template.exists', { name: a.name });
      return saved(templateInfo('templates/list-users.req.yaml', a.name, 'request'));
    },
  });

  it('ac26_e_a_name_clash_offers_replace_and_calls_again_with_replace_true', async () => {
    await bootMain(clash());
    const { menu } = await openMenu(await row(ID.list));
    await runEntry(menu.items as Json[], 'ctx-save-template');
    await answerPrompt();
    const alert = await alertDialog();
    const replace = Array.from(alert.querySelectorAll<HTMLElement>('button')).find((b) => text(b) === 'Replace');
    expect(replace, 'a Replace button').toBeTruthy();
    await fireEvent.click(replace!);
    await waitFor(() =>
      expect(callsOf('template_save_request')).toEqual([
        { request_id: ID.list, name: 'List users', replace: false },
        { request_id: ID.list, name: 'List users', replace: true },
      ]),
    );
  });

  it('ac26_e_cancelling_the_clash_alert_saves_nothing_more', async () => {
    await bootMain(clash());
    const { menu } = await openMenu(await row(ID.list));
    await runEntry(menu.items as Json[], 'ctx-save-template');
    await answerPrompt();
    const alert = await alertDialog();
    const cancel = alert.querySelector<HTMLElement>('[data-cancel]');
    expect(cancel, 'a cancel button').toBeTruthy();
    await fireEvent.click(cancel!);
    await settle(80);
    expect(callsOf('template_save_request')).toHaveLength(1);
  });

  it('ac26_e_dropped_credentials_are_reported_without_blocking', async () => {
    const warning = diagnostic('request_template.credential_dropped', { location: 'header Authorization' });
    await bootMain({ template_save_request: (a: Json) => saved(templateInfo('templates/list-users.req.yaml', a.name, 'request'), [warning]) });
    const { menu } = await openMenu(await row(ID.list));
    await runEntry(menu.items as Json[], 'ctx-save-template');
    await answerPrompt();
    await shows(codeText('en', 'request_template.credential_dropped', { location: 'header Authorization' }));
    expect(document.querySelector('[role="alertdialog"]')).toBeNull();
    expect(one('prompt-dialog')).toBeNull();
  });
});

describe('AC-26 no templates, Extensions, live list', () => {
  it('ac26_f_no_request_template_shows_a_disabled_no_templates_and_manage_opens_extensions', async () => {
    resetBackend({ templates: templateList([JSON_BODY_INFO, TENANT_INFO]) });
    await bootMain();
    const items = submenu(await plusMenu(), 'new-menu-template');
    const none = entryOf(items, 'new-menu-template-none');
    expect(none.label).toBe('No Templates');
    expect(none.enabled).toBe(false);
    const manage = entryOf(items, 'new-menu-template-manage');
    expect(manage.enabled).not.toBe(false);
    await runEntry(items, 'new-menu-template-manage');
    await waitFor(() => expect(callsOf('window_open_extensions')).toEqual([{ item: 'templates' }]));
  });

  it('ac26_g_palette_extensions_open_opens_the_window', async () => {
    await bootMain();
    await runFromPalette('extensions-open', '>');
    await waitFor(() => expect(callsOf('window_open_extensions')).toEqual([{ item: null }]));
  });

  it('ac26_h_templates_changed_reloads_the_list', async () => {
    await bootMain();
    const before = callsOf('template_list').length;
    backend.templates = templateList([ORDERS_PAGE, PAGINATED_INFO, TENANT_INFO]);
    await templatesChanged([ORDERS_PAGE.path], 'main');
    await waitFor(() => expect(callsOf('template_list').length).toBeGreaterThan(before));
    await settle(30);
    expect(labelsOf(submenu(await plusMenu(), 'new-menu-template'))).toEqual(['Orders page', 'Paginated GET', '---', MANAGE]);
  });

  it('ac26_h_switching_workspace_loads_that_workspace_templates', async () => {
    await bootMain(
      {
        workspace_open: (a: Json) => {
          backend.templates = templateList([ORDERS_PAGE], [], 'Other');
          return { tree: { ...treeOf(defaultRequests()), root: a.path ?? '/other', name: 'Other' }, warnings: [] };
        },
      },
      { settings: userSettings({ recent_workspaces: ['/w', '/other'], onboarding_seen: true }) },
    );
    const before = callsOf('template_list').length;
    await fireEvent.click(await reveal('ws-button'));
    await reveal('ws-recent-item');
    const other = byTestId('ws-recent-item').find((e) => e.dataset.path === '/other');
    expect(other, 'a recent item /other').toBeTruthy();
    await fireEvent.click(other!);
    await waitFor(() => expect(callsOf('template_list').length).toBeGreaterThan(before));
    await settle(30);
    expect(labelsOf(submenu(await plusMenu(), 'new-menu-template'))).toEqual(['Orders page', '---', MANAGE]);
  });
});
