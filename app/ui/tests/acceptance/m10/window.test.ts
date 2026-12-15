// The Git window over the fixture GUI. Its Source control side has the branch pop-up with New Branch…
// through the kit `PromptDialog`, the Conflicts and Changes lists, stage checkboxes, Stage All /
// Unstage All and the missing-Git state. The commit box has a multi-line message, Commit N Files /
// Commit Merge and coded errors. It also covers Push / Pull / Fetch with Cancel, `?view=git` with its menu
// bridge, the `git-open` command and live `git://changed` / focus refreshes.
//
// | Clause  | Tests |
// | AC-23.a | ac23_a_* |
// | AC-23.b | ac23_b_* |
// | AC-23.c | ac23_c_* |
// | AC-23.d | ac23_d_* |
// | AC-23.e | ac23_e_* |
// | AC-23.f | ac23_f_* |
// | AC-24.a | ac24_a_* |
// | AC-24.b | ac24_b_* |
// | AC-24.c | ac24_c_* |
// | AC-24.d | ac24_d_* |
// | AC-24.e | ac24_e_* |
// | AC-26.a | ac26_a_* |
// | AC-26.b | ac26_b_* |
// | AC-26.c | ac26_c_* |
// | AC-26.d | [manual] native menu placement and window chrome |

import { fireEvent, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import { availability, executeCommand } from '../../../src/lib/commands';
import { SOURCES } from '../design-css';
import { boot, userSettings } from '../harness';
import {
  BRANCH,
  CHANGE_PATHS,
  CONFLICT_PATH,
  GIT_LABEL,
  GIT_OPEN,
  all,
  bootMain,
  callsOf,
  changeFiles,
  changeRow,
  chooseText,
  cleanStatus,
  closeGit,
  codeText,
  errorInfo,
  find,
  focusWindow,
  gitChanged,
  gitFile,
  gitStatus,
  isDisabled,
  menu,
  messageBox,
  nameOf,
  one,
  openGit,
  optionTexts,
  pickSync,
  runMenuItem,
  selectOf,
  settle,
  shown,
  stageBox,
  startBridge,
  text,
  tr,
  typeMessage,
  type Json,
} from './helpers';

afterEach(closeGit);

/** Opens New Branch… from `git-branch` and returns the dialog. */
async function newBranchDialog(): Promise<HTMLElement> {
  await chooseText(await find('git-branch'), tr('en', 'git-branch-new'));
  return find('prompt-dialog');
}

function promptInput(): HTMLInputElement {
  const el = one('prompt-dialog-input');
  const inp = el instanceof HTMLInputElement ? el : el?.querySelector('input');
  if (!inp) throw new Error('no prompt-dialog-input');
  return inp;
}

describe('AC-23 Source control side', () => {
  it('ac23_a_branch_popup_has_icon_name_caption_and_lists_three_branches_plus_new_branch', async () => {
    await openGit();
    const el = await find('git-branch');
    await waitFor(() => expect(optionTexts(el)).toContain('release/1.4'));
    const face = selectOf(el).parentElement!;
    expect(face.querySelector('svg[class*="lucide-git-branch"]')).not.toBeNull();
    expect(text(face)).toContain(BRANCH);
    expect(text(face)).toContain('↑1 ↓2');
    const opts = optionTexts(el).filter((t) => t !== '');
    expect(opts).toEqual([BRANCH, 'main', 'release/1.4', 'New Branch…']);
    expect(opts[3]).toBe(tr('en', 'git-branch-new'));
  });

  it('ac23_b_choosing_main_switches_without_create', async () => {
    await openGit();
    const el = await find('git-branch');
    await waitFor(() => expect(optionTexts(el)).toContain('main'));
    await chooseText(el, 'main');
    await waitFor(() => expect(callsOf('git_switch')).toEqual([{ branch: 'main', create: false }]));
  });

  it('ac23_b_new_branch_asks_a_name_in_prompt_dialog_and_creates_it', async () => {
    await openGit();
    await waitFor(async () => expect(optionTexts(await find('git-branch'))).toContain('New Branch…'));
    const dialog = await newBranchDialog();
    expect(text(dialog)).toContain(tr('en', 'git-branch-new'));
    expect(nameOf(promptInput())).toBe('Branch name');
    expect(nameOf(promptInput())).toBe(tr('en', 'git-branch-name'));
    const ok = one('prompt-dialog-ok')!;
    expect(text(ok)).toBe('Create Branch');
    expect(text(ok)).toBe(tr('en', 'git-branch-create'));

    expect(isDisabled(ok), 'OK with an empty name').toBe(true);
    await fireEvent.input(promptInput(), { target: { value: '   ' } });
    expect(isDisabled(one('prompt-dialog-ok')), 'OK with a blank name').toBe(true);
    await fireEvent.click(one('prompt-dialog-ok')!);
    expect(callsOf('git_switch')).toEqual([]);

    await fireEvent.input(promptInput(), { target: { value: 'feat/y' } });
    await waitFor(() => expect(isDisabled(one('prompt-dialog-ok'))).toBe(false));
    await fireEvent.click(one('prompt-dialog-ok')!);
    await waitFor(() => expect(callsOf('git_switch')).toEqual([{ branch: 'feat/y', create: true }]));
  });

  it('ac23_b_cancel_in_the_new_branch_dialog_calls_nothing', async () => {
    await openGit();
    await waitFor(async () => expect(optionTexts(await find('git-branch'))).toContain('New Branch…'));
    await newBranchDialog();
    await fireEvent.input(promptInput(), { target: { value: 'feat/z' } });
    await fireEvent.click(one('prompt-dialog-cancel')!);
    await waitFor(() => expect(one('prompt-dialog')).toBeNull());
    await settle(50);
    expect(callsOf('git_switch')).toEqual([]);
  });

  it('ac23_c_conflicts_list_one_row_and_changes_list_four_rows_in_fixture_order_with_letters', async () => {
    await openGit();
    await waitFor(() => expect(all('git-change-row')).toHaveLength(4));
    const conflicts = all('git-conflict-row');
    expect(conflicts).toHaveLength(1);
    expect(text(conflicts[0])).toContain('!');
    expect(text(conflicts[0])).toContain(CONFLICT_PATH);
    const rows = all('git-change-row');
    expect(rows.map((r) => r.dataset.path)).toEqual(CHANGE_PATHS);
    expect(rows.map((r) => text(one('git-change-status', r)))).toEqual(['M', 'A', 'M', 'D']);
    expect(text(one('git-change-status', rows[3]))).toBe(tr('en', 'git-letter-deleted'));
    expect(text(document.body)).toContain(tr('en', 'git-section-conflicts'));
    expect(text(document.body)).toContain(tr('en', 'git-section-changes'));
  });

  it('ac23_d_checkbox_is_checked_when_only_staged_mixed_when_both_and_ticks_stage_or_unstage', async () => {
    const files = changeFiles();
    files[1] = gitFile(CHANGE_PATHS[1], 'new', true, true);
    await openGit({ handlers: { git_status: () => cleanStatus({ files }) } });
    await waitFor(() => expect(all('git-change-row')).toHaveLength(4));
    const box = (p: string) => stageBox(changeRow(p));
    expect(box(CHANGE_PATHS[0]).checked).toBe(true);
    expect(box(CHANGE_PATHS[0]).indeterminate).toBe(false);
    expect(box(CHANGE_PATHS[1]).indeterminate).toBe(true);
    expect(box(CHANGE_PATHS[2]).checked).toBe(false);
    expect(box(CHANGE_PATHS[2]).indeterminate).toBe(false);

    await fireEvent.click(box(CHANGE_PATHS[2]));
    await waitFor(() => expect(callsOf('git_stage')).toEqual([{ paths: [CHANGE_PATHS[2]] }]));
    await fireEvent.click(box(CHANGE_PATHS[0]));
    await waitFor(() => expect(callsOf('git_unstage')).toEqual([{ paths: [CHANGE_PATHS[0]] }]));
  });

  it('ac23_e_row_context_menu_stage_all_and_unstage_all_send_every_changes_path', async () => {
    await openGit();
    await waitFor(() => expect(all('git-change-row')).toHaveLength(4));
    await fireEvent.contextMenu(changeRow(CHANGE_PATHS[2]));
    await runMenuItem(tr('en', 'git-stage-all'));
    await waitFor(() => expect(callsOf('git_stage')).toHaveLength(1));
    expect([...callsOf('git_stage')[0].paths].sort()).toEqual([...CHANGE_PATHS].sort());

    await fireEvent.contextMenu(changeRow(CHANGE_PATHS[0]));
    await runMenuItem(tr('en', 'git-unstage-all'));
    await waitFor(() => expect(callsOf('git_unstage')).toHaveLength(1));
    expect([...callsOf('git_unstage')[0].paths].sort()).toEqual([...CHANGE_PATHS].sort());
    expect(shown.length).toBeGreaterThanOrEqual(2);
  });

  it('ac23_f_git_missing_disables_checkboxes_commit_sync_branch_and_shows_not_installed', async () => {
    await openGit({ handlers: { git_status: () => cleanStatus({ available: false }) } });
    await waitFor(() => expect(all('git-change-row')).toHaveLength(4));
    for (const p of CHANGE_PATHS) expect(stageBox(changeRow(p)).disabled, p).toBe(true);
    expect(isDisabled(await find('git-commit'))).toBe(true);
    expect(isDisabled(await find('git-sync'))).toBe(true);
    expect(isDisabled(await find('git-branch'))).toBe(true);
    const error = await find('git-error');
    expect(text(error)).toBe(codeText('en', 'git.not_installed'));
    expect(text(error)).toBe('Git is not installed. Install Git to use source control.');
  });
});

describe('AC-24 commit box and sync', () => {
  it('ac24_a_message_is_a_kit_multiline_textarea_and_enter_does_not_commit', async () => {
    await openGit({ handlers: { git_status: () => cleanStatus() } });
    const ta = await messageBox();
    expect(ta.tagName).toBe('TEXTAREA');
    expect(ta.getAttribute('placeholder')).toBe(tr('en', 'git-commit-placeholder'));
    await typeMessage('feat: x');
    const ev = new KeyboardEvent('keydown', { key: 'Enter', code: 'Enter', bubbles: true, cancelable: true });
    ta.dispatchEvent(ev);
    expect(ev.defaultPrevented, 'Enter is left to the textarea (new line)').toBe(false);
    await settle(50);
    expect(callsOf('git_commit')).toEqual([]);
  });

  it('ac24_b_commit_reads_commit_2_files_and_is_off_with_an_empty_message_or_nothing_staged', async () => {
    await openGit({ handlers: { git_status: () => cleanStatus() } });
    const btn = await find('git-commit');
    await waitFor(() => expect(text(btn)).toBe('Commit 2 Files'));
    expect(text(btn)).toBe(tr('en', 'git-commit-files', { count: 2 }));
    expect(isDisabled(btn), 'empty message').toBe(true);
    await typeMessage('feat: add create-user request');
    await waitFor(() => expect(isDisabled(one('git-commit'))).toBe(false));
    await closeGit();

    const none = changeFiles().map((f: Json) => ({ ...f, staged: false, unstaged: true }));
    await openGit({ handlers: { git_status: () => cleanStatus({ files: none }) } });
    await typeMessage('feat: add create-user request');
    await settle(30);
    expect(isDisabled(await find('git-commit')), 'nothing staged').toBe(true);
  });

  it('ac24_b_a_merge_without_conflicts_enables_commit_merge_with_an_empty_message', async () => {
    const none = changeFiles().map((f: Json) => ({ ...f, staged: false, unstaged: true }));
    await openGit({ handlers: { git_status: () => gitStatus({ files: none }) } });
    const btn = await find('git-commit');
    await waitFor(() => expect(text(btn)).toBe('Commit Merge'));
    expect(text(btn)).toBe(tr('en', 'git-commit-merge'));
    expect(isDisabled(btn)).toBe(false);
    await fireEvent.click(btn);
    await waitFor(() => expect(callsOf('git_commit')).toEqual([{ message: '' }]));
  });

  it('ac24_c_commit_sends_the_message_verbatim_then_clears_it_and_reloads_status_and_log', async () => {
    await openGit({ handlers: { git_status: () => cleanStatus() } });
    await waitFor(() => expect(callsOf('git_log').length).toBeGreaterThan(0));
    const message = 'feat: add create-user request\n\nbody line';
    await typeMessage(message);
    await waitFor(() => expect(isDisabled(one('git-commit'))).toBe(false));
    const status = callsOf('git_status').length;
    const log = callsOf('git_log').length;
    await fireEvent.click(one('git-commit')!);
    await waitFor(() => expect(callsOf('git_commit')).toEqual([{ message }]));
    await waitFor(async () => expect((await messageBox()).value).toBe(''));
    await waitFor(() => expect(callsOf('git_status').length).toBeGreaterThan(status));
    await waitFor(() => expect(callsOf('git_log').length).toBeGreaterThan(log));
  });

  for (const lang of ['en', 'vi'] as const) {
    it(`ac24_d_identity_missing_shows_its_${lang}_sentence_in_git_error`, async () => {
      await openGit({
        lang,
        handlers: {
          git_status: () => cleanStatus(),
          git_commit: () => {
            throw errorInfo('git.identity_missing');
          },
        },
      });
      await typeMessage('feat: x');
      await waitFor(() => expect(isDisabled(one('git-commit'))).toBe(false));
      await fireEvent.click(one('git-commit')!);
      const error = await find('git-error');
      await waitFor(() => expect(text(error)).toBe(codeText(lang, 'git.identity_missing')));
      if (lang === 'en') expect(text(error)).toBe('Git does not know who you are. Set user.name and user.email in Git first.');
      else expect(text(error)).not.toBe(codeText('en', 'git.identity_missing'));
    });
  }

  it('ac24_e_push_sends_kind_and_op_shows_cancel_while_waiting_which_cancels_that_op_then_reloads', async () => {
    let finish!: () => void;
    await openGit({
      handlers: {
        git_status: () => cleanStatus(),
        git_sync: () => new Promise<null>((resolve) => (finish = () => resolve(null))),
      },
    });
    await find('git-sync');
    expect(one('git-cancel')).toBeNull();
    await pickSync('git-sync-push');
    await waitFor(() => expect(callsOf('git_sync')).toHaveLength(1));
    const { kind, op } = callsOf('git_sync')[0];
    expect(kind).toBe('push');
    expect(typeof op).toBe('string');
    expect(op.length).toBeGreaterThan(0);

    const cancel = await find('git-cancel');
    expect(text(cancel)).toBe(tr('en', 'git-cancel'));
    await fireEvent.click(cancel);
    await waitFor(() => expect(callsOf('git_cancel')).toEqual([{ op }]));

    const status = callsOf('git_status').length;
    finish();
    await waitFor(() => expect(callsOf('git_status').length).toBeGreaterThan(status));
    await waitFor(() => expect(one('git-cancel')).toBeNull());
  });

  it('ac24_e_pull_and_fetch_send_their_kind_with_a_fresh_op', async () => {
    await openGit({ handlers: { git_status: () => cleanStatus() } });
    await pickSync('git-sync-pull');
    await waitFor(() => expect(callsOf('git_sync')).toHaveLength(1));
    await waitFor(() => expect(one('git-cancel')).toBeNull());
    await pickSync('git-sync-fetch');
    await waitFor(() => expect(callsOf('git_sync')).toHaveLength(2));
    const [pull, fetch] = callsOf('git_sync');
    expect(pull.kind).toBe('pull');
    expect(fetch.kind).toBe('fetch');
    expect(fetch.op).not.toBe(pull.op);
  });
});

describe('AC-26 the Git window', () => {
  it('ac26_a_view_git_mounts_git_window_with_its_source_control_side', async () => {
    const main = SOURCES['main.ts'];
    expect(main).toContain('GitWindow');
    expect(main).toMatch(/['"]git['"]/);
    await openGit();
    expect(one('git-window')).not.toBeNull();
    expect(document.querySelector(`aside[aria-label="${tr('en', 'git-side-label')}"]`)).not.toBeNull();
  });

  it('ac26_a_menu_bridge_close_runs_window_close_and_app_commands_go_to_the_main_window', async () => {
    await openGit();
    await startBridge();
    await menu('close-tab');
    await waitFor(() => expect(callsOf('window_close')).toHaveLength(1));
    await menu('open-settings');
    await waitFor(() => expect(callsOf('window_run_command')).toEqual([{ command: 'open-settings' }]));
  });

  it('ac26_b_execute_git_open_calls_window_open_git', async () => {
    await bootMain();
    await waitFor(() => expect(availability(GIT_OPEN).enabled).toBe(true), { timeout: 3000 });
    await executeCommand(GIT_OPEN);
    await waitFor(() => expect(callsOf('window_open_git')).toHaveLength(1));
  });

  it('ac26_b_git_open_is_disabled_with_a_reason_without_a_workspace', async () => {
    await boot({
      settings: userSettings({ recent_workspaces: [], onboarding_seen: true }),
      handlers: { git_status: () => ({ available: true, repo: null, files: [], items: [] }), window_open_git: () => GIT_LABEL },
    });
    await find('welcome');
    await waitFor(() => expect(availability(GIT_OPEN).enabled).toBe(false));
    expect(availability(GIT_OPEN).reasonKey).toBeTruthy();
    await executeCommand(GIT_OPEN);
    expect(callsOf('window_open_git')).toEqual([]);
  });

  it('ac26_c_git_changed_updates_the_lists_and_focus_calls_git_status', async () => {
    await openGit();
    await waitFor(() => expect(all('git-change-row')).toHaveLength(4));
    await gitChanged(cleanStatus({ files: [changeFiles()[2]] }), GIT_LABEL);
    await waitFor(() => expect(all('git-change-row').map((r) => r.dataset.path)).toEqual([CHANGE_PATHS[2]]));
    expect(all('git-conflict-row')).toHaveLength(0);

    const before = callsOf('git_status').length;
    await focusWindow();
    await waitFor(() => expect(callsOf('git_status').length).toBeGreaterThan(before));
  });
});
