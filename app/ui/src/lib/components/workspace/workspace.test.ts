import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, onTestFinished, vi } from 'vitest';
import { calls, mockCommands } from '../../../test/ipc-mock';
import type { WorkspaceTree_Serialize } from '../../bindings';
import { registerCommands } from '../../commands';
import type { CommandName } from '../../ipc';
import { settings } from '../../stores/settings';
import { workspace } from '../../stores/workspace';
import NewWorkspaceSheet from './NewWorkspaceSheet.svelte';
import SwitchConfirm from './SwitchConfirm.svelte';
import Welcome from './Welcome.svelte';
import Sidebar from '../sidebar/Sidebar.svelte';
import WorkspaceSwitcher from './WorkspaceSwitcher.svelte';
import { avatarColor, initials, shortPath } from './switching';

/** What the native folder picker returns next, and the options it was opened with. */
const picker = vi.hoisted(() => ({ path: null as string | null, options: [] as unknown[] }));

vi.mock('@tauri-apps/plugin-dialog', () => ({
  open: vi.fn(async (options: unknown) => {
    picker.options.push(options);
    return picker.path;
  }),
}));

const REQ = '01HXWSMENR00000000000000R1';
const ROOT = '/Users/demo/Projects/storefront';

type Handlers = Partial<Record<CommandName, (args: any) => unknown>>;

/** `readOnly` is how the engine reports a workspace with a newer `format_version`. */
function tree(root: string, name = 'Storefront API', readOnly = false): WorkspaceTree_Serialize {
  return { root, name, read_only: readOnly, nodes: [] };
}

function world(opts: { dirty?: string[]; readOnly?: boolean; recent?: string[]; git?: boolean } = {}): Handlers {
  return {
    workspace_open: (a) => ({ tree: tree(a.path, 'Storefront API', opts.readOnly), warnings: [] }),
    workspace_create: (a) => ({ tree: tree(`${a.parent}/${a.name}`, a.name), warnings: [] }),
    git_available: () => opts.git ?? true,
    workspace_recent: () => opts.recent ?? [ROOT, '/Users/demo/Work/billing'],
    workspaces_list: () =>
      (opts.recent ?? [ROOT, '/Users/demo/Work/billing', '/Volumes/gone']).map((path) => ({
        path,
        name: path.split('/').at(-1),
        missing: path.startsWith('/Volumes/'),
        open: false,
      })),
    app_info: () => ({ version: '1.2.3' }),
    settings_get: () => ({ settings: { show_welcome: true }, revision: 1 }),
    settings_set: (a) => ({ settings: a.settings, revision: 2 }),
    workspace_dirty: () => opts.dirty ?? [],
    workspace_local_get: () => ({ tabs: [], focused_pane: 'primary' }),
    workspace_local_set: () => null,
    workspace_reveal: () => null,
    request_save: () => ({ request: null, dirty: false, conflict: null }),
    window_open: () => ({ label: 'workspace-01HXWSMENW0000000000000W1', transfer_id: null }),
    response_close: () => null,
  };
}

/** Opens `ROOT` the way the app does, so the switcher has a workspace to name. */
async function openRoot(handlers: Handlers = world()) {
  mockCommands(handlers);
  await workspace.open(ROOT);
  mockCommands(handlers);
}

beforeEach(() => {
  picker.path = null;
  picker.options = [];
});

afterEach(() => {
  cleanup();
  workspace.reset();
});

function byTestId(id: string): HTMLElement {
  const el = document.querySelector<HTMLElement>(`[data-testid="${id}"]`);
  if (!el) throw new Error(`no ${id}`);
  return el;
}

function recent(path: string): HTMLElement {
  const el = document.querySelector<HTMLElement>(`[data-testid="ws-recent-item"][data-path="${path}"]`);
  if (!el) throw new Error(`no recent item ${path}`);
  return el;
}

async function openMenu(): Promise<HTMLElement> {
  await fireEvent.click(byTestId('ws-button'));
  return waitFor(() => byTestId('ws-menu'));
}

describe('display helpers', () => {
  it('initials are the first two letters or digits of the name', () => {
    expect(initials('Storefront API')).toBe('ST');
    expect(initials('orders-api')).toBe('OR');
    expect(initials('billing')).toBe('BI');
    expect(initials('đơn hàng')).toBe('ĐƠ');
    expect(initials('-- 7 up')).toBe('7U');
  });

  it('shortPath writes the home folder as ~ and leaves other paths alone', () => {
    expect(shortPath('/Users/demo/Projects/shop')).toBe('~/Projects/shop');
    expect(shortPath('/home/lan/api')).toBe('~/api');
    expect(shortPath('C:\\Users\\lan\\api')).toBe('~\\api');
    expect(shortPath('/w')).toBe('/w');
    expect(shortPath('/Users/demo')).toBe('~');
  });
});

describe('avatarColor', () => {
  it('is a function of the name: the same name keeps its colour wherever it lives, names spread over the palette', () => {
    expect(avatarColor('Storefront API')).toBe(avatarColor('Storefront API'));
    const colours = new Set(Array.from({ length: 64 }, (_, i) => avatarColor(`Workspace ${i}`)));
    expect(colours.size).toBeGreaterThanOrEqual(6);
    expect([...colours].filter((c) => /gr[ae]y|graphite/.test(c))).toEqual([]);
  });
});

describe('workspace button and menu', () => {
  it('names the open workspace: initials and name, the folder only in its tooltip', async () => {
    await openRoot();
    render(WorkspaceSwitcher);
    const button = byTestId('ws-button');
    expect(byTestId('ws-initials').textContent).toBe('ST');
    expect(button.textContent).toContain('Storefront API');
    expect(button.textContent).not.toContain('storefront');
    expect(button.getAttribute('title')).toBe(ROOT);
    expect(button.getAttribute('aria-haspopup')).toBe('menu');
    expect(button.getAttribute('aria-expanded')).toBe('false');
  });

  it('lists workspace_recent with a check on the open one and the four actions, no Clone', async () => {
    await openRoot();
    render(WorkspaceSwitcher);
    const menu = await openMenu();
    expect(menu.getAttribute('role')).toBe('menu');
    expect(byTestId('ws-button').getAttribute('aria-expanded')).toBe('true');
    await waitFor(() => recent('/Users/demo/Work/billing'));
    expect(recent(ROOT).getAttribute('aria-checked')).toBe('true');
    expect(recent(ROOT).getAttribute('role')).toBe('menuitemradio');
    expect(recent('/Users/demo/Work/billing').getAttribute('aria-checked')).toBe('false');
    expect(recent('/Users/demo/Work/billing').textContent).toContain('billing');
    const ids = Array.from(menu.querySelectorAll('[data-testid]')).map((e) => e.getAttribute('data-testid'));
    expect(ids.filter((id) => id !== 'ws-recent-item')).toEqual(['ws-new', 'ws-open', 'ws-reveal', 'ws-manage']);
    expect(menu.textContent).not.toMatch(/clone/i);
    // The open workspace takes the focus, as a checked radio item does.
    expect(document.activeElement).toBe(recent(ROOT));
  });

  it('arrows move between items; Escape closes and gives the focus back to the button', async () => {
    await openRoot();
    render(WorkspaceSwitcher);
    const menu = await openMenu();
    await waitFor(() => expect(document.activeElement).toBe(recent(ROOT)));
    expect(menu.querySelectorAll('.mi.on'), 'opens with no row lit, as a native menu').toHaveLength(0);
    await fireEvent.keyDown(menu, { key: 'ArrowDown' });
    expect(document.activeElement).toBe(recent('/Users/demo/Work/billing'));
    expect(Array.from(menu.querySelectorAll('.mi.on'))).toEqual([recent('/Users/demo/Work/billing')]);
    await fireEvent.keyDown(menu, { key: 'ArrowUp' });
    await fireEvent.keyDown(menu, { key: 'ArrowUp' });
    expect(document.activeElement).toBe(byTestId('ws-manage'));
    await fireEvent.keyDown(menu, { key: 'Escape' });
    expect(document.querySelector('[data-testid="ws-menu"]')).toBeNull();
    expect(document.activeElement).toBe(byTestId('ws-button'));
  });

  it('a press outside closes the menu', async () => {
    await openRoot();
    render(WorkspaceSwitcher);
    await openMenu();
    await fireEvent.pointerDown(document.body);
    expect(document.querySelector('[data-testid="ws-menu"]')).toBeNull();
  });

  it('switches to another recent workspace right away when nothing is unsaved', async () => {
    await openRoot();
    render(WorkspaceSwitcher);
    await openMenu();
    await waitFor(() => recent('/Users/demo/Work/billing'));
    await fireEvent.click(recent('/Users/demo/Work/billing'));
    await waitFor(() => expect(calls('workspace_open')).toEqual([{ path: '/Users/demo/Work/billing' }]));
    expect(document.querySelector('[data-testid="ws-menu"]')).toBeNull();
  });

  it('the open workspace item only closes the menu', async () => {
    await openRoot();
    render(WorkspaceSwitcher);
    await openMenu();
    await waitFor(() => recent(ROOT));
    await fireEvent.click(recent(ROOT));
    await new Promise((r) => setTimeout(r, 20));
    expect(calls('workspace_open')).toEqual([]);
    expect(document.querySelector('[data-testid="ws-menu"]')).toBeNull();
  });

  it('asks before switching while workspace_dirty is not empty; Save saves, then switches', async () => {
    await openRoot(world({ dirty: [REQ] }));
    render(WorkspaceSwitcher);
    render(SwitchConfirm);
    await openMenu();
    await waitFor(() => recent('/Users/demo/Work/billing'));
    await fireEvent.click(recent('/Users/demo/Work/billing'));
    await waitFor(() => byTestId('confirm-dialog'));
    expect(calls('workspace_open')).toEqual([]);
    await fireEvent.click(byTestId('confirm-save'));
    await waitFor(() => expect(calls('workspace_open')).toEqual([{ path: '/Users/demo/Work/billing' }]));
    expect(calls('request_save')).toEqual([expect.objectContaining({ id: REQ })]);
  });

  it('Cancel on the question keeps the open workspace', async () => {
    await openRoot(world({ dirty: [REQ] }));
    render(WorkspaceSwitcher);
    render(SwitchConfirm);
    await openMenu();
    await waitFor(() => recent('/Users/demo/Work/billing'));
    await fireEvent.click(recent('/Users/demo/Work/billing'));
    await fireEvent.click(await waitFor(() => byTestId('confirm-cancel')));
    expect(document.querySelector('[data-testid="confirm-dialog"]')).toBeNull();
    expect(calls('workspace_open')).toEqual([]);
  });

  it('Show in Finder calls workspace_reveal once', async () => {
    await openRoot();
    render(WorkspaceSwitcher);
    await openMenu();
    await fireEvent.click(byTestId('ws-reveal'));
    await waitFor(() => expect(calls('workspace_reveal')).toHaveLength(1));
  });

  it('New Workspace…, Open Folder… and Workspace Settings… run their commands once each', async () => {
    await openRoot();
    const ran: string[] = [];
    const stop = registerCommands({
      'new-workspace': { run: () => void ran.push('new-workspace') },
      'open-folder': { run: () => void ran.push('open-folder') },
      'open-workspaces': { run: () => void ran.push('open-workspaces') },
    });
    try {
      render(WorkspaceSwitcher);
      for (const id of ['ws-new', 'ws-open', 'ws-manage']) {
        await openMenu();
        await fireEvent.click(byTestId(id));
      }
      await waitFor(() => expect(ran).toEqual(['new-workspace', 'open-folder', 'open-workspaces']));
    } finally {
      stop();
    }
  });

  it('the sidebar shows the read-only banner only for a read-only workspace', async () => {
    await openRoot();
    render(Sidebar);
    await waitFor(() => expect(document.querySelector('[data-testid="sidebar-filter"]')).not.toBeNull());
    expect(document.querySelector('[data-testid="ws-readonly"]')).toBeNull();
    cleanup();
    await openRoot(world({ readOnly: true }));
    render(Sidebar);
    await waitFor(() => expect(document.querySelector('[data-testid="ws-readonly"]')).not.toBeNull());
    expect(byTestId('ws-readonly').getAttribute('role')).toBe('status');
  });
});

describe('new workspace sheet', () => {
  function input(id: string): HTMLInputElement {
    const el = byTestId(id);
    return (el instanceof HTMLInputElement ? el : el.querySelector('input')) as HTMLInputElement;
  }

  async function fill(name: string, location: string | null) {
    await fireEvent.input(input('nw-name'), { target: { value: name } });
    if (location !== null) {
      picker.path = location;
      await fireEvent.click(byTestId('nw-choose'));
      await waitFor(() => expect(input('nw-location').value).toBe(shortPath(location)));
    }
  }

  it('Create stays disabled without a name (or only spaces) or without a folder', async () => {
    mockCommands(world());
    render(NewWorkspaceSheet, { onclose: () => {} });
    const create = byTestId('nw-create');
    expect(create.hasAttribute('disabled')).toBe(true);
    await fill('Shop', null);
    expect(create.hasAttribute('disabled')).toBe(true);
    await fill('   ', '/tmp');
    expect(create.hasAttribute('disabled')).toBe(true);
    await fill('Shop', null);
    expect(create.hasAttribute('disabled')).toBe(false);
    expect(picker.options).toEqual([expect.objectContaining({ directory: true })]);
  });

  it('a cancelled folder picker keeps the folder chosen before', async () => {
    mockCommands(world());
    render(NewWorkspaceSheet, { onclose: () => {} });
    await fill('Shop', '/tmp');
    picker.path = null;
    await fireEvent.click(byTestId('nw-choose'));
    await new Promise((r) => setTimeout(r, 10));
    expect(input('nw-location').value).toBe('/tmp');
  });

  it('creates in this window: workspace_create(parent, trimmed name, template, git, gitignore) once, then closes', async () => {
    mockCommands(world());
    const onclose = vi.fn();
    render(NewWorkspaceSheet, { onclose });
    expect(byTestId('new-workspace-sheet').getAttribute('role')).toBe('dialog');
    await fill('  Shop ', '/tmp');
    await fireEvent.click(byTestId('ws-template-demo'));
    await fireEvent.click(byTestId('nw-create'));
    await waitFor(() => expect(calls('workspace_create')).toEqual([{ parent: '/tmp', name: 'Shop', template: 'Demo', git: true, gitignore: true }]));
    expect(onclose).toHaveBeenCalledTimes(1);
    expect(calls('window_open')).toEqual([]);
  });

  it('templates are a radio group: Empty picked by click, arrows move the choice', async () => {
    mockCommands(world());
    render(NewWorkspaceSheet, { onclose: () => {} });
    const empty = byTestId('ws-template-empty');
    const demo = byTestId('ws-template-demo');
    const imp = byTestId('ws-template-import');
    expect(empty.closest('[role="radiogroup"]')).toBe(demo.closest('[role="radiogroup"]'));
    expect(imp.closest('[role="radiogroup"]')).toBe(demo.closest('[role="radiogroup"]'));
    await fireEvent.click(empty);
    expect(empty.getAttribute('aria-checked')).toBe('true');
    expect(demo.getAttribute('aria-checked')).toBe('false');
    await fireEvent.keyDown(empty, { key: 'ArrowRight' });
    expect(demo.getAttribute('aria-checked')).toBe('true');
    expect(document.activeElement).toBe(demo);
    await fireEvent.keyDown(demo, { key: 'ArrowRight' });
    expect(imp.getAttribute('aria-checked')).toBe('true');
    expect(document.activeElement).toBe(imp);
    await fireEvent.keyDown(imp, { key: 'ArrowRight' });
    expect(empty.getAttribute('aria-checked')).toBe('true');

    await fill('Shop', '/tmp');
    await fireEvent.click(byTestId('nw-create'));
    await waitFor(() => expect(calls('workspace_create')).toEqual([expect.objectContaining({ template: 'Empty' })]));
  });

  it('Import… creates an empty workspace, then opens Import on it once', async () => {
    mockCommands(world());
    const ran: string[] = [];
    const stop = registerCommands({ 'import-open': { run: () => void ran.push('import-open') } });
    try {
      render(NewWorkspaceSheet, { onclose: () => {} });
      await fireEvent.click(byTestId('ws-template-import'));
      await fill('Shop', '/tmp');
      await fireEvent.click(byTestId('nw-create'));
      await waitFor(() => expect(ran).toEqual(['import-open']));
      expect(calls('workspace_create')).toEqual([{ parent: '/tmp', name: 'Shop', template: 'Empty', git: true, gitignore: true }]);
    } finally {
      stop();
    }
  });

  it('"Will create" shows the folder <name> inside the chosen one and the files the template writes', async () => {
    mockCommands(world());
    render(NewWorkspaceSheet, { onclose: () => {} });
    expect(document.querySelector('[data-testid="nw-tree"]'), 'no folder, no tree').toBeNull();
    await fill('Shop', '/Users/demo/Projects');
    expect(input('nw-location').value, 'the parent, home as ~').toBe('~/Projects');
    expect(byTestId('nw-target').textContent).toBe('~/Projects/Shop');
    const tree = byTestId('nw-tree');
    expect(tree.getAttribute('role')).toBe('tree');
    expect(document.getElementById(tree.getAttribute('aria-labelledby')!)!.textContent).toBe('Will create');
    expect(tree.querySelector('[role="treeitem"]')!.textContent).toBe('Shop/');
    const files = () => Array.from(document.querySelectorAll('[data-testid="nw-tree-file"]')).map((f) => f.textContent!.replace(/\s+/g, ' ').trim());
    expect(files()).toEqual([
      '├─ sendrook.yaml',
      '├─ environments/development.env.yaml',
      '├─ collections/demo/ (12 requests)',
      '├─ collections/auth/ (4 requests)',
      '├─ .sendrook/local.yaml not in Git',
      '└─ .gitignore',
    ]);
    await fireEvent.click(byTestId('ws-template-empty'));
    expect(files()).toEqual(['├─ sendrook.yaml', '├─ .sendrook/local.yaml not in Git', '└─ .gitignore']);
    await fireEvent.click(byTestId('ws-template-import'));
    expect(files()).toEqual([
      '├─ sendrook.yaml',
      '├─ (collections from the file you pick)',
      '├─ .sendrook/local.yaml not in Git',
      '└─ .gitignore',
    ]);
  });

  it('Git and .gitignore are on by default and sent as set; off, .gitignore says the secret lines stay', async () => {
    mockCommands(world());
    render(NewWorkspaceSheet, { onclose: () => {} });
    await fill('Shop', '/tmp');
    const git = input('nw-git');
    const gitignore = input('nw-gitignore');
    await waitFor(() => expect(calls('git_available')).toHaveLength(1));
    expect([git.checked, git.disabled, gitignore.checked, gitignore.disabled]).toEqual([true, false, true, false]);
    const row = (el: HTMLElement) => el.closest('.frow')!.textContent!;
    expect(row(gitignore)).toContain('Keeps .env, local tab state and secrets out of Git');
    await fireEvent.click(gitignore);
    expect(row(gitignore)).toContain('Off: .gitignore still keeps .sendrook/ and .env out of Git');
    await fireEvent.click(git);
    await fireEvent.click(byTestId('nw-create'));
    await waitFor(() =>
      expect(calls('workspace_create')).toEqual([{ parent: '/tmp', name: 'Shop', template: 'Demo', git: false, gitignore: false }]),
    );
  });

  it('without Git installed the repository row is off and disabled, with the reason', async () => {
    mockCommands(world({ git: false }));
    render(NewWorkspaceSheet, { onclose: () => {} });
    await fill('Shop', '/tmp');
    const git = input('nw-git');
    await waitFor(() => expect(git.disabled).toBe(true));
    expect(git.checked).toBe(false);
    expect(git.closest('.frow')!.textContent).toContain('Git is not installed, so no repository can be created');
    await fireEvent.click(byTestId('nw-create'));
    await waitFor(() => expect(calls('workspace_create')).toEqual([expect.objectContaining({ git: false, gitignore: true })]));
  });

  it('with "Open in a new window" the new workspace opens there and this window keeps its own', async () => {
    await openRoot();
    render(NewWorkspaceSheet, { onclose: () => {} });
    await fill('Shop', '/tmp');
    const sw = input('nw-new-window');
    expect(sw.getAttribute('role')).toBe('switch');
    await fireEvent.click(sw);
    await fireEvent.click(byTestId('nw-create'));
    await waitFor(() => expect(calls('workspace_open')).toEqual([{ path: ROOT }]));
    expect(calls('workspace_create')).toEqual([{ parent: '/tmp', name: 'Shop', template: 'Demo', git: true, gitignore: true }]);
    expect(calls('window_open')).toEqual([{ target: { type: 'workspace', path: '/tmp/Shop' } }]);
  });

  it('asks about unsaved drafts before creating in this window', async () => {
    await openRoot(world({ dirty: [REQ] }));
    render(SwitchConfirm);
    render(NewWorkspaceSheet, { onclose: () => {} });
    await fill('Shop', '/tmp');
    await fireEvent.click(byTestId('nw-create'));
    await waitFor(() => byTestId('confirm-dialog'));
    expect(calls('workspace_create')).toEqual([]);
    await fireEvent.click(byTestId('confirm-discard'));
    await waitFor(() => expect(calls('workspace_create')).toHaveLength(1));
  });
});

describe('welcome', () => {
  it('offers New and Open and lists the recent workspaces, which open on click', async () => {
    mockCommands(world());
    const ran: string[] = [];
    const stop = registerCommands({
      'new-workspace': { run: () => void ran.push('new-workspace') },
      'open-folder': { run: () => void ran.push('open-folder') },
      'import-open': { run: () => void ran.push('import-open') },
    });
    try {
      render(Welcome);
      const items = await waitFor(() => {
        const all = Array.from(document.querySelectorAll<HTMLElement>('[data-testid="welcome-recent-item"]'));
        expect(all).toHaveLength(2);
        return all;
      });
      expect(items[0].textContent).toContain('storefront');
      expect(items[0].textContent).toContain('~/Projects/storefront');
      await fireEvent.click(byTestId('welcome-new'));
      await fireEvent.click(byTestId('welcome-open'));
      await fireEvent.click(byTestId('welcome-import'));
      await waitFor(() => expect(ran).toEqual(['new-workspace', 'open-folder', 'import-open']));
      expect(byTestId('welcome-version').textContent).toContain('1.2.3');
      await fireEvent.click(items[1]);
      await waitFor(() => expect(calls('workspace_open')).toEqual([{ path: '/Users/demo/Work/billing' }]));
    } finally {
      stop();
    }
  });

  it('shows no recent list when there are no recent workspaces', async () => {
    mockCommands(world({ recent: [] }));
    render(Welcome);
    await waitFor(() => expect(calls('workspaces_list')).toHaveLength(1));
    await new Promise((r) => setTimeout(r, 10));
    expect(byTestId('welcome-new')).toBeTruthy();
    expect(document.querySelector('[data-testid="welcome-recent-item"]')).toBeNull();
  });

  it('turning off "Show this window" stores show_welcome false in the user settings', async () => {
    mockCommands(world());
    await settings.load(null);
    onTestFinished(() => settings.reset());
    render(Welcome);
    const box = await waitFor(() => byTestId('welcome-show').querySelector('input') ?? byTestId('welcome-show'));
    expect((box as HTMLInputElement).checked).toBe(true);
    await fireEvent.click(box);
    await waitFor(() => expect(calls('settings_set').at(-1)).toMatchObject({ settings: { show_welcome: false } }));
  });
});
