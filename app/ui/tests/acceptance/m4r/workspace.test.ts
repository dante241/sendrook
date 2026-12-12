// Workspace switching in the main window: the sidebar workspace button and menu, the New
// Workspace sheet, Show in Finder, Welcome when nothing is open (AC-16), and the workspace
// commands `new-workspace`, `open-folder`, `open-workspaces` (AC-11.f part, AC-31.a command).
//
// | Clause  | Tests |
// | AC-16.a | ac16_a_workspace_button_initials_name_path |
// | AC-16.b | ac16_b_workspace_menu_items_and_manage |
// | AC-16.c | ac16_c_new_workspace_sheet_creates_once, ac16_c_new_window_opens_elsewhere |
// | AC-16.d | ac16_d_create_disabled_without_name_or_location |
// | AC-16.e | ac16_e_reveal_once |
// | AC-16.f | ac16_f_welcome_without_workspace, ac16_f_welcome_without_recent_has_no_list |
// | AC-11.f | ac11_f_workspace_commands_run_their_backend |
// | AC-31.a | ac31_a_open_workspaces_passes_the_open_root_or_null |

import { fireEvent, waitFor } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { byTestId, callCount, errorInfo, one, typeInto, userSettings } from '../harness';
import { bootEmpty, bootShop, calledTimes, click, find, lastArg, load, text } from './helpers';

type Json = any;

const dialog = vi.hoisted(() => ({ open: vi.fn(), save: vi.fn(), ask: vi.fn(), message: vi.fn(), confirm: vi.fn() }));
vi.mock('@tauri-apps/plugin-dialog', () => dialog);

beforeEach(() => {
  for (const f of Object.values(dialog)) f.mockReset();
});

async function menu(): Promise<HTMLElement> {
  await click('ws-button');
  return find('ws-menu');
}

function inputOf(el: HTMLElement): HTMLInputElement {
  return (el instanceof HTMLInputElement ? el : el.querySelector('input')) as HTMLInputElement;
}

async function run(id: string): Promise<void> {
  const { executeCommand } = await load<Json>('lib/commands.ts');
  await executeCommand(id);
}

const failingOpen = () => {
  throw errorInfo('workspace.not_found', { path: '/gone' });
};

describe('workspace button and menu', () => {
  it('ac16_a_workspace_button_initials_name_path', async () => {
    await bootShop();
    const button = await find('ws-button');
    await waitFor(() => expect(text(button)).toContain('Demo WS'));
    expect(text(one('ws-initials', button))).toMatch(/^D/);
    // D70: the folder is in the tooltip, not on the button; the button is the status bar's workspace chip,
    // clear of the traffic lights.
    expect(button.getAttribute('title')).toBe('/w');
    expect(text(button)).not.toContain('/w');
    expect(button.closest('[data-testid="status-workspace"]')).not.toBeNull();
    expect(button.closest('[data-testid="side-top"]')).toBeNull();
  });

  it('ac16_b_workspace_menu_items_and_manage', async () => {
    await bootShop({ settings: userSettings({ recent_workspaces: ['/w', '/Users/demo/blog'], onboarding_seen: true }) });
    const m = await menu();
    const items = byTestId('ws-recent-item', m);
    expect(items).toHaveLength(2);
    expect(items.filter((i) => i.getAttribute('aria-current') === 'true').map((i) => text(i))).toEqual([expect.stringContaining('Demo WS')]);
    for (const id of ['ws-new', 'ws-open', 'ws-reveal', 'ws-manage']) expect(one(id, m), id).not.toBeNull();
    const ids = Array.from(m.querySelectorAll('[data-testid]')).map((e) => e.getAttribute('data-testid')!);
    expect(ids.filter((i) => /clone/i.test(i))).toEqual([]);
    expect(text(m)).not.toMatch(/Clone/i);
    await fireEvent.click(one('ws-manage', m)!);
    await calledTimes('window_open_workspaces', 1);
    expect(lastArg('window_open_workspaces', 'path')).toBe('/w');
  });

  it('ac16_e_reveal_once', async () => {
    await bootShop();
    const m = await menu();
    await fireEvent.click(one('ws-reveal', m)!);
    await calledTimes('workspace_reveal', 1);
  });
});

describe('new workspace sheet', () => {
  async function fill(name: string, location: string | null) {
    const m = await menu();
    await fireEvent.click(one('ws-new', m)!);
    const sheet = await find('new-workspace-sheet');
    expect(sheet.closest('[role="dialog"]') ?? (sheet.getAttribute('role') === 'dialog' ? sheet : null)).not.toBeNull();
    await typeInto(inputOf(await find('nw-name', sheet)), name);
    if (location !== null) {
      dialog.open.mockResolvedValueOnce(location);
      await click('nw-choose', sheet);
      await waitFor(() => expect(dialog.open).toHaveBeenCalledTimes(1));
      expect(dialog.open.mock.calls[0][0]).toMatchObject({ directory: true });
      await waitFor(() => expect(inputOf(one('nw-location', sheet)!).value).toBe(location.replace(/^\/Users\/[^/]+/, '~')));
    }
    return sheet;
  }

  it('ac16_c_new_workspace_sheet_creates_once', async () => {
    await bootShop();
    const sheet = await fill('Blog', '/Users/demo/Projects');
    await click('ws-template-demo', sheet);
    const sw = inputOf(await find('nw-new-window', sheet));
    expect(sw.getAttribute('role')).toBe('switch');
    await click('nw-create', sheet);
    await calledTimes('workspace_create', 1);
    // The workspace folder `Blog` is created inside the chosen one, with Git and .gitignore as shown.
    expect(lastArg('workspace_create', 'parent')).toBe('/Users/demo/Projects');
    expect(lastArg('workspace_create', 'name')).toBe('Blog');
    expect(lastArg('workspace_create', 'template')).toBe('Demo');
    expect(lastArg('workspace_create', 'git')).toBe(true);
    expect(lastArg('workspace_create', 'gitignore')).toBe(true);
    expect(callCount('window_open')).toBe(0);
  });

  it('ac16_c_new_window_opens_elsewhere', async () => {
    await bootShop();
    const sheet = await fill('Blog', '/Users/demo/Projects');
    await click('ws-template-empty', sheet);
    await fireEvent.click(inputOf(await find('nw-new-window', sheet)));
    await click('nw-create', sheet);
    await calledTimes('window_open', 1);
    expect(JSON.stringify(lastArg('window_open', 'target'))).toContain('/Users/demo/Projects/Blog');
  });

  it('ac16_d_create_disabled_without_name_or_location', async () => {
    await bootShop();
    const noLocation = await fill('Blog', null);
    expect((await find('nw-create', noLocation)).hasAttribute('disabled')).toBe(true);
    await typeInto(inputOf(one('nw-name', noLocation)!), '');
    dialog.open.mockResolvedValueOnce('/Users/demo/Projects/blog');
    await click('nw-choose', noLocation);
    await waitFor(() => expect(dialog.open).toHaveBeenCalled());
    await typeInto(inputOf(one('nw-name', noLocation)!), '   ');
    expect(one('nw-create', noLocation)!.hasAttribute('disabled')).toBe(true);
    await typeInto(inputOf(one('nw-name', noLocation)!), 'Blog');
    await waitFor(() => expect(one('nw-create', noLocation)!.hasAttribute('disabled')).toBe(false));
  });
});

describe('welcome', () => {
  it('ac16_f_welcome_without_workspace', async () => {
    await bootEmpty({ handlers: { workspace_open: failingOpen } as Json }, ['/Users/demo/blog', '/Users/demo/shop']);
    const welcome = await find('welcome');
    expect(one('welcome-new', welcome)).not.toBeNull();
    expect(one('welcome-open', welcome)).not.toBeNull();
    await waitFor(() => expect(byTestId('welcome-recent-item', welcome)).toHaveLength(2));
    expect(one('sidebar-tree')).toBeNull();
  });

  it('ac16_f_welcome_without_recent_has_no_list', async () => {
    await bootEmpty();
    const welcome = await find('welcome');
    expect(byTestId('welcome-recent-item', welcome)).toHaveLength(0);
  });
});

describe('workspace commands', () => {
  it('ac11_f_workspace_commands_run_their_backend', async () => {
    await bootShop();
    await run('new-workspace');
    await find('new-workspace-sheet');

    dialog.open.mockResolvedValueOnce('/Users/demo/Projects/blog');
    await run('open-folder');
    await calledTimes('workspace_open', 2);
    expect(lastArg('workspace_open', 'path')).toBe('/Users/demo/Projects/blog');

    await run('open-workspaces');
    await calledTimes('window_open_workspaces', 1);
  });

  it('ac31_a_open_workspaces_passes_the_open_root_or_null', async () => {
    await bootShop();
    await run('open-workspaces');
    await calledTimes('window_open_workspaces', 1);
    expect(lastArg('window_open_workspaces', 'path')).toBe('/w');

    await bootEmpty();
    await find('welcome');
    await run('open-workspaces');
    await calledTimes('window_open_workspaces', 1);
    expect(lastArg('window_open_workspaces', 'path')).toBeNull();
  });
});
