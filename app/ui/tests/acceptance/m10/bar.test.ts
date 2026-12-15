// The Git bar at the foot of the main window's sidebar. It shows the branch and summary (↑ / ↓ /
// changed, `No changes`, a short sha when detached), a Commit… link that runs `git-open`, Initialize for a
// folder that is not a repository, and the missing-Git state. It also covers the `git-open` palette command,
// its ⌃⇧G shortcut and the cheat sheet entry, a reload when the window's workspace changes and a status
// refresh on window focus.
//
// | Clause  | Tests |
// | AC-22.a | ac22_a_* |
// | AC-22.b | ac22_b_* |
// | AC-22.c | ac22_c_* |
// | AC-22.d | ac22_d_* |
// | AC-22.e | ac22_e_* |
// | AC-22.f | ac22_f_* |
// | AC-22.g | ac22_g_* |

import { fireEvent, render, waitFor } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import { COMMAND_IDS, commandList, effectiveBindings, validateBinding } from '../../../src/lib/commands';
import CheatSheet from '../../../src/lib/components/shortcuts/CheatSheet.svelte';
import { workspace } from '../../../src/lib/stores/workspace';
import { defaultRequests, ipcLog, row, treeOf } from '../harness';
import { GIT_OPEN, ID, NO_REPO, bootMain, callsOf, find, focusWindow, gitChanged, mainStatus, markOf, one, text, tr, type Json } from './helpers';

const repo = (patch: Json): Json => ({ ...mainStatus().repo, ...patch });

describe('AC-22 Git bar', () => {
  it('ac22_a_branch_and_summary_follow_ahead_behind_changes_and_a_detached_head', async () => {
    const { world } = await bootMain();
    await waitFor(async () => expect(text(await find('sidebar-git-branch'))).toBe('main'));
    expect(one('sidebar-git-bar')).not.toBeNull();
    await waitFor(() => expect(text(one('sidebar-git-summary'))).toBe('↑1 · 2 changed'));
    expect(text(one('sidebar-git-summary'))).toBe(tr('en', 'git-bar-summary', { ahead: 1, behind: 0, count: 2 }));

    await gitChanged(mainStatus({ repo: repo({ ahead: 0, behind: 2 }) }), world.label);
    await waitFor(() => expect(text(one('sidebar-git-summary'))).toBe('↓2 · 2 changed'));

    await gitChanged(mainStatus({ repo: repo({ ahead: 0, behind: 0 }), files: [], items: [] }), world.label);
    await waitFor(() => expect(text(one('sidebar-git-summary'))).toBe('No changes'));
    expect(text(one('sidebar-git-summary'))).toBe(tr('en', 'git-bar-clean'));

    await gitChanged(mainStatus({ repo: repo({ branch: null, head: '9de62d2' }) }), world.label);
    await waitFor(() => expect(text(one('sidebar-git-branch'))).toBe('9de62d2'));
  });

  it('ac22_b_commit_link_runs_git_open_which_opens_the_git_window', async () => {
    await bootMain();
    const link = await find('sidebar-git-commit');
    expect(text(link)).toBe('Commit…');
    expect(text(link)).toBe(tr('en', 'git-bar-commit'));
    await fireEvent.click(link);
    await waitFor(() => expect(callsOf('window_open_git')).toHaveLength(1));
  });

  it('ac22_c_not_a_repository_offers_initialize_which_runs_git_init_then_shows_the_new_branch', async () => {
    let inited = false;
    await bootMain({
      git_status: () => (inited ? mainStatus({ files: [], items: [] }) : NO_REPO),
      git_init: () => {
        inited = true;
        return null;
      },
    });
    const bar = await find('sidebar-git-bar');
    await waitFor(() => expect(text(bar)).toContain('Not a Git repository'));
    expect(text(bar)).toContain(tr('en', 'git-bar-no-repo'));
    const init = await find('sidebar-git-init');
    expect(text(init)).toBe(tr('en', 'git-bar-init'));
    await fireEvent.click(init);
    await waitFor(() => expect(callsOf('git_init')).toHaveLength(1));
    await waitFor(async () => expect(text(await find('sidebar-git-branch'))).toBe('main'));
    expect(ipcLog.lastIndexOf('git_status')).toBeGreaterThan(ipcLog.indexOf('git_init'));
  });

  it('ac22_d_git_missing_shows_git_is_not_installed_and_no_commit_link', async () => {
    await bootMain({ git_status: () => mainStatus({ available: false }) });
    const missing = await find('sidebar-git-missing');
    await waitFor(() => expect(text(missing)).toBe('Git is not installed'));
    expect(text(missing)).toBe(tr('en', 'git-bar-missing'));
    expect(one('sidebar-git-commit')).toBeNull();
  });

  it('ac22_e_palette_lists_git_open_with_ctrl_shift_g_without_conflict_and_the_cheat_sheet_shows_it', async () => {
    expect(COMMAND_IDS as readonly string[]).toContain('git-open');
    expect(commandList().find((c) => c.id === GIT_OPEN)?.labelKey).toBe('palette-cmd-git-open');
    expect(tr('en', 'palette-cmd-git-open')).toBe('Open Git');
    const binding = { key: 'g', code: 'KeyG', mod_key: false, alt: false, shift: true, ctrl: true };
    expect(effectiveBindings({}).get(GIT_OPEN)).toEqual([binding]);
    expect(validateBinding(GIT_OPEN, binding, {})).toBeNull();

    await bootMain();
    render(CheatSheet, { props: { overrides: {}, onclose: () => {} } });
    const sheet = await find('cheatsheet');
    expect(text(sheet)).toContain(tr('en', 'palette-cmd-git-open'));
  });

  it('ac22_f_a_new_workspace_root_resets_and_reloads_git_so_nothing_of_the_old_one_stays', async () => {
    let root = '/w';
    await bootMain({
      workspace_open: ({ path }) => {
        root = path;
        return { tree: { ...treeOf(defaultRequests()), root: path }, warnings: [] };
      },
      git_status: () => (root === '/shop' ? mainStatus({ repo: repo({ branch: 'develop', ahead: 0 }), files: [], items: [] }) : mainStatus()),
    });
    await waitFor(async () => expect(text(await find('sidebar-git-branch'))).toBe('main'));
    const list = await row(ID.list);
    await waitFor(() => expect(markOf(list)).not.toBeNull());
    const before = callsOf('git_status').length;

    await workspace.open('/shop');
    await waitFor(() => expect(text(one('sidebar-git-branch'))).toBe('develop'));
    expect(callsOf('git_status').length).toBeGreaterThan(before);
    await waitFor(() => expect(text(one('sidebar-git-summary'))).toBe('No changes'));
    expect(markOf(await row(ID.list))).toBeNull();
    expect(markOf(await row(ID.stats))).toBeNull();
  });

  it('ac22_g_window_focus_calls_git_status', async () => {
    await bootMain();
    await find('sidebar-git-branch');
    await waitFor(() => expect(callsOf('git_status').length).toBeGreaterThan(0));
    const before = callsOf('git_status').length;
    await focusWindow();
    await waitFor(() => expect(callsOf('git_status').length).toBeGreaterThan(before));
  });
});
