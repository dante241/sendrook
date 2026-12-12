// The app shell around environments (AC-04.a, AC-04.c, AC-11.a): the environment pop-up of the status
// bar (also with the sidebar hidden), `toggle-environments` opening the environments view, the palette
// `env-switch`
// command opening the palette on its environments, and the sidebar "Configure…" menu entry of collections/folders.

import { cleanup, fireEvent, render, waitFor, within } from '@testing-library/svelte';
import { FluentBundle, FluentResource } from '@fluent/bundle';
import { afterEach, describe, expect, it } from 'vitest';
import App from '../App.svelte';
import { calls, mockCommands } from '../test/ipc-mock';
import { commandList, executeCommand } from './commands';
import { t } from './i18n';
import type { CommandName } from './ipc';
import { setMenuBackend, type MenuEntry } from './native-menu';
import { settings } from './stores/settings';

const sources = import.meta.glob('../../../../locales/*/*.ftl', {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;

function tr(language: string, id: string): string {
  const bundle = new FluentBundle(language, { useIsolating: false });
  for (const [path, text] of Object.entries(sources)) {
    if (path.includes(`/locales/${language}/`)) bundle.addResource(new FluentResource(text));
  }
  const msg = bundle.getMessage(id);
  return msg?.value ? bundle.formatPattern(msg.value) : id;
}

type Handlers = Partial<Record<CommandName, (args: any) => unknown>>;

const NAMES = ['Prod', 'dev', 'Môi trường thử', 'Alpha'];
const ENVS = NAMES.map((name, i) => ({ id: `env-${i}`, name, variables: [] }));
const DEV = ENVS[1];

const TREE = {
  root: '/w',
  name: 'Demo WS',
  read_only: false,
  nodes: [
    {
      id: 'col-users',
      kind: 'Collection',
      name: 'Users',
      method: null,
      url: null,
      children: [{ id: 'fld-auth', kind: 'Folder', name: 'Auth', method: null, url: null, children: [] }],
    },
  ],
};

const CONFIG = {
  variables: [{ key: 'team', value: 'core', enabled: true }],
  headers: [{ key: 'X-Team', value: 'core', enabled: true }],
};

function userSettings(patch: Record<string, unknown> = {}): any {
  return {
    language: 'en',
    theme: 'Light',
    editor_font: null,
    editor_font_size: 13,
    ui_zoom_pct: 100,
    layout: { orientation: 'Vertical', sidebar_visible: true, sidebar_px: 260, split_ratio: 0.5 },
    defaults: {},
    ca_cert_path: null,
    display_limit_bytes: 2097152,
    allow_outside_workspace: false,
    recent_workspaces: ['/w'],
    ...patch,
  };
}

/** A backend with workspace `/w` (unless `recent_workspaces` is empty) and four environments. */
function world(initial: any, extra: Handlers): Handlers {
  let snapshot = { environments: ENVS, globals: [], active: null as string | null, revision: 1 };
  const noWorkspace = () => {
    throw { code: 'engine.no_workspace', message: 'no workspace', detail: {} };
  };
  const open = initial.recent_workspaces.length > 0;
  return {
    app_info: () => ({ version: '0.1.0', system_locale: 'en-US', settings_path: '/data/settings.json', data_dir: '/data', startup_ms: 1 }),
    settings_get: () => ({ settings: initial, revision: 0 }),
    settings_set: (a) => ({ settings: a.settings, revision: 1 }),
    window_bootstrap: () => ({
      label: 'main',
      window_key: 'main',
      workspace: null,
      startup_workspace: initial.recent_workspaces?.[0] ?? null,
      tabs: [],
      active_tab: null,
      secondary_tab: null,
      settings: { settings: initial, revision: 0 },
    }),
    workspace_open: () => ({ tree: TREE, warnings: [] }),
    workspace_tree: () => (open ? TREE : noWorkspace()),
    workspace_recent: () => initial.recent_workspaces,
    workspace_local_get: () => ({ tabs: [], active_tab: null, secondary_tab: null, focused_pane: 'primary' }),
    workspace_local_set: () => null,
    workspace_dirty: () => [],
    env_list: () => (open ? snapshot : noWorkspace()),
    env_select: (a) => {
      snapshot = { ...snapshot, active: a.id ?? null };
      return snapshot;
    },
    item_config_get: (a) => ({ id: a.id, ...CONFIG, revision: 7 }),
    item_config_set: (a) => ({ id: a.id, variables: a.variables, headers: a.headers, revision: 8 }),
    ...extra,
  };
}

const menus: MenuEntry[][] = [];

async function boot(initial: any = userSettings(), extra: Handlers = {}) {
  cleanup();
  settings.reset();
  menus.length = 0;
  setMenuBackend(async (items) => void menus.push(items));
  mockCommands(world(initial, extra));
  render(App);
  // The request panes, or Welcome when no workspace is open.
  await waitFor(() => expect(one('split-pane') ?? one('welcome')).not.toBeNull());
}

afterEach(() => {
  cleanup();
  setMenuBackend(null);
});

function one(id: string, scope: ParentNode = document): HTMLElement | null {
  return scope.querySelector<HTMLElement>(`[data-testid="${id}"]`);
}

function all(id: string, scope: ParentNode = document): HTMLElement[] {
  return Array.from(scope.querySelectorAll<HTMLElement>(`[data-testid="${id}"]`));
}

async function find(id: string, scope: ParentNode = document): Promise<HTMLElement> {
  return waitFor(() => {
    const el = one(id, scope);
    if (!el) throw new Error(`no ${id}`);
    return el;
  });
}

function text(e: Element): string {
  return (e.textContent ?? '').trim();
}

function dialogs(): HTMLElement[] {
  return Array.from(document.querySelectorAll<HTMLElement>('[role="dialog"]'));
}

/** The status bar's environment pop-up select, once it lists "no environment" plus every environment, by accessible name. */
async function envSelect(bar: HTMLElement): Promise<HTMLSelectElement> {
  const select = await waitFor(() => within(bar).getByRole('combobox', { name: /\S/ }) as HTMLSelectElement);
  expect(select.closest('[data-testid="status-env"]')).not.toBeNull();
  await waitFor(() => expect(select.options.length).toBe(NAMES.length + 1));
  return select;
}

/** The environments view of the content area, once the sidebar lists every environment name. */
async function viewListingEnvironments(): Promise<HTMLElement> {
  return waitFor(() => {
    // The view fills the content area; its environments are listed in the sidebar.
    const view = one('environments-view');
    const list = one('env-list');
    if (!view || !list || !NAMES.every((n) => text(list).includes(n))) throw new Error('no view listing the environments');
    return view;
  });
}

describe('AC-04.a status bar environment pop-up', () => {
  it('ac04a_status_bar_holds_labelled_env_select_with_none_then_collated_names', async () => {
    await boot();
    const bar = await find('status-bar');
    const toolbar = await find('toolbar');
    expect(toolbar.querySelector('select')).toBeNull();
    expect(one('sidebar')!.contains(bar)).toBe(false);
    const select = await envSelect(bar);
    const options = Array.from(select.options);
    expect(options[0].value).toBe('');
    expect(text(options[0])).toBe('No Environment');
    expect(options.slice(1).map(text)).toEqual([...NAMES].sort(new Intl.Collator('en').compare));
  });

  it('ac04a_first_option_is_translated_in_vi', async () => {
    await boot(userSettings({ language: 'vi' }));
    const select = await envSelect(await find('status-bar'));
    expect(select.options[0].value).toBe('');
    expect(text(select.options[0])).toBe('Không dùng environment');
  });

  it('ac04a_env_select_stays_visible_with_the_sidebar_hidden', async () => {
    const base = userSettings();
    await boot(userSettings({ layout: { ...base.layout, sidebar_visible: false } }));
    await envSelect(await find('status-bar'));
    expect(one('sidebar')).toBeNull();
  });

  it('ac04a_toggle_environments_opens_the_environments_view_listing_the_environments', async () => {
    await boot();
    await envSelect(await find('status-bar'));
    expect(dialogs()).toHaveLength(0);
    await executeCommand('toggle-environments');
    const view = await viewListingEnvironments();
    expect(one('window')!.contains(view)).toBe(true);
    expect(dialogs()).toHaveLength(0);
  });
});

describe('AC-04.c palette env-switch', () => {
  it.each(['en', 'vi'])('ac04c_palette_shows_env_switch_enabled_without_the_m3_reason_in_%s', async (language) => {
    await boot(userSettings({ language }));
    await waitFor(() => expect(commandList().find((c) => c.id === 'env-switch')!.available().enabled).toBe(true));
    await executeCommand('palette');
    const palette = await waitFor(() => {
      const d = dialogs().find((x) => x.querySelector('input[role="combobox"]'));
      if (!d) throw new Error('no palette');
      return d;
    });
    const label = t(commandList().find((c) => c.id === 'env-switch')!.labelKey);
    const input = palette.querySelector<HTMLInputElement>('input[role="combobox"]')!;
    await fireEvent.input(input, { target: { value: label } });
    const option = await waitFor(() => {
      const o = within(palette).getAllByRole('option').find((x) => text(x).includes(label));
      if (!o) throw new Error('no env-switch option');
      return o;
    });
    expect(option.getAttribute('aria-disabled')).not.toBe('true');
    expect(text(option)).not.toMatch(/Available in M3|Có ở M3|M3/);
  });

  it('ac04c_enabled_with_a_workspace_and_running_it_opens_the_palette_environments_where_a_click_selects_and_closes', async () => {
    await boot();
    await waitFor(() => expect(commandList().find((c) => c.id === 'env-switch')!.available()).toEqual({ enabled: true }));
    await executeCommand('env-switch');
    const dlg = await find('palette');
    expect(dlg.getAttribute('role') === 'dialog' || dlg.closest('[role="dialog"]') !== null).toBe(true);
    expect(dlg.querySelector('[role="listbox"]')).not.toBeNull();
    await waitFor(() => expect(all('palette-row', dlg).map(text)).toContain(DEV.name));
    const dev = all('palette-row', dlg).find((o) => text(o) === DEV.name)!;
    await fireEvent.click(dev);
    await waitFor(() => expect(one('palette')).toBeNull());
    expect(calls('env_select')).toEqual([{ id: DEV.id }]);
  });

  it('ac04c_enter_on_the_highlighted_option_selects_and_closes', async () => {
    await boot();
    await waitFor(() => expect(commandList().find((c) => c.id === 'env-switch')!.available().enabled).toBe(true));
    await executeCommand('env-switch');
    const dlg = await find('palette');
    await waitFor(() => expect(all('palette-row', dlg)).toHaveLength(NAMES.length + 1));
    const highlighted = () => {
      const list = dlg.querySelector<HTMLElement>('[role="listbox"]');
      const active = list?.getAttribute('aria-activedescendant');
      const byActive = active ? document.getElementById(active) : null;
      return byActive ?? all('palette-row', dlg).find((o) => o.getAttribute('aria-selected') === 'true') ?? null;
    };
    await waitFor(() => expect(dlg.contains(document.activeElement)).toBe(true));
    for (let i = 0; i <= NAMES.length && text(highlighted() ?? dlg) !== DEV.name; i++) {
      await fireEvent.keyDown(document.activeElement!, { key: 'ArrowDown' });
    }
    expect(text(highlighted()!)).toBe(DEV.name);
    await fireEvent.keyDown(document.activeElement!, { key: 'Enter' });
    await waitFor(() => expect(one('palette')).toBeNull());
    expect(calls('env_select')).toEqual([{ id: DEV.id }]);
  });

  it('ac04c_disabled_without_a_workspace', async () => {
    await boot(userSettings({ recent_workspaces: [] }));
    const env = commandList().find((c) => c.id === 'env-switch')!;
    expect(env.available().enabled).toBe(false);
    await executeCommand('env-switch');
    expect(one('palette')).toBeNull();
    expect(calls('env_select')).toEqual([]);
  });
});

// ---------------------------------------------------------------- AC-11.a

async function configure(name: string): Promise<HTMLElement> {
  const row = await waitFor(() => {
    // A folder row also shows the count of its requests after the name.
    const el = Array.from(document.querySelectorAll<HTMLElement>('[role="treeitem"]')).find((r) => text(r.querySelector('.name') ?? r) === name);
    if (!el) throw new Error(`no row ${name}`);
    return el;
  });
  const before = menus.length;
  await fireEvent.contextMenu(row);
  await waitFor(() => expect(menus.length).toBeGreaterThan(before));
  const entry = menus.at(-1)!.find((i): i is Extract<MenuEntry, { action: unknown }> => 'action' in i && i.id === 'configure');
  expect(entry, `configure on ${name}`).toBeDefined();
  expect(entry!.label).toBe(tr('en', 'sidebar-configure'));
  await entry!.action();
  const dlg = await find('item-config-dialog');
  expect(dlg.getAttribute('role') === 'dialog' || dlg.closest('[role="dialog"]') !== null).toBe(true);
  return dlg;
}

/** The dialog's section switch: a group of exactly the buttons Variables, Headers, Auth and Scripts. */
function sections(dlg: HTMLElement): HTMLButtonElement[] {
  for (const g of Array.from(dlg.querySelectorAll<HTMLElement>('[role="group"], [role="tablist"], [role="radiogroup"]'))) {
    const buttons = Array.from(g.querySelectorAll<HTMLButtonElement>('button, [role="tab"], [role="radio"]'));
    if (buttons.length === 4 && buttons.map(text).join('|') === 'Variables|Headers|Auth|Scripts') return buttons;
  }
  throw new Error('no Variables/Headers switch');
}

/** Editable key-value tables shown in `dlg`: groups (besides the switch) holding text inputs. */
function tables(dlg: HTMLElement): HTMLElement[] {
  return Array.from(dlg.querySelectorAll<HTMLElement>('[role="group"]')).filter(
    (g) => g.querySelector('input[type="text"], input:not([type]), textarea') && !g.parentElement?.closest('[role="group"]'),
  );
}

function saveButton(dlg: HTMLElement): HTMLButtonElement {
  const scope = dlg.closest<HTMLElement>('[role="dialog"]') ?? dlg;
  const b = within(scope).getAllByRole('button').find((x) => text(x) === 'Save');
  if (!b) throw new Error('no Save button');
  return b as HTMLButtonElement;
}

function revisionOf(a: any): unknown {
  return a.expectedRevision ?? a.expected_revision;
}

describe('AC-11.a sidebar configure', () => {
  it('ac11a_configure_entry_label_is_translated', () => {
    expect(tr('en', 'sidebar-configure')).toBe('Configure…');
    expect(tr('vi', 'sidebar-configure')).not.toBe('sidebar-configure');
  });

  it.each([
    ['collection', 'Users'],
    ['folder', 'Auth'],
  ])('ac11a_%s_context_menu_configure_entry_opens_item_config_dialog', async (_kind, name) => {
    await boot();
    await configure(name);
  });

  it('ac11a_dialog_switches_variables_and_headers_each_with_its_own_kv_table', async () => {
    await boot();
    const dlg = await configure('Users');
    const [variables, headers] = sections(dlg);
    await fireEvent.click(variables);
    await waitFor(() => expect(tables(dlg)).toHaveLength(1));
    const varInputs = Array.from(tables(dlg)[0].querySelectorAll<HTMLInputElement>('input')).map((i) => i.value);
    expect(varInputs).toContain('team');
    await fireEvent.click(headers);
    await waitFor(() => {
      expect(tables(dlg)).toHaveLength(1);
      expect(Array.from(tables(dlg)[0].querySelectorAll<HTMLInputElement>('input')).map((i) => i.value)).toContain('X-Team');
    });
  });

  it('ac11a_save_sends_exactly_one_item_config_set_with_id_variables_headers_and_expected_revision', async () => {
    await boot();
    const dlg = await configure('Users');
    const save = saveButton(dlg);
    await waitFor(() => expect(save.disabled).toBe(false));
    await fireEvent.click(save);
    await waitFor(() => expect(calls('item_config_set')).toHaveLength(1));
    const sent = calls('item_config_set')[0] as any;
    expect(sent.id).toBe('col-users');
    expect(sent.variables.map((v: any) => [v.key, v.value])).toEqual([['team', 'core']]);
    expect(sent.headers.map((h: any) => [h.key, h.value])).toEqual([['X-Team', 'core']]);
    expect(revisionOf(sent)).toBe(7);
  });

  it('ac11a_stale_save_shows_a_toast_and_reloads_item_config_get', async () => {
    await boot(userSettings(), {
      item_config_set: () => {
        throw { code: 'vars.stale_revision', message: 'stale', detail: {} };
      },
    });
    const dlg = await configure('Users');
    const save = saveButton(dlg);
    await waitFor(() => expect(save.disabled).toBe(false));
    const loads = calls('item_config_get').length;
    await fireEvent.click(save);
    await waitFor(() => expect(calls('item_config_get').length).toBeGreaterThan(loads));
    expect(calls('item_config_set')).toHaveLength(1);
    const status = document.querySelector<HTMLElement>('[role="status"], [role="alert"]');
    await waitFor(() => expect(text(status!)).not.toBe(''));
  });
});
