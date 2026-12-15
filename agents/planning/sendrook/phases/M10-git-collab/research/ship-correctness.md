# M10 ship — correctness lens

Scope: `git diff c1c5700a..HEAD` (HEAD `a4fc64c1`). Contract: `M10-CONTEXT.md` (AC table, Mệnh đề, Hợp đồng chung, D1–D50).
Single correctness lens (no cross-model review available: every role uses the same provider).
Method: read every M10 code area at HEAD (`git show HEAD:<path>`: another agent was mutating `crates/git/src/read.rs`
in the working tree while this review ran, e.g. `theirs: stage(Stage::Ours)`, so all line refs below are HEAD
blobs); mapped each clause to the test that measures it; two `git` CLI probes in `/tmp` (no repo files touched)
to confirm F2 and F6. No gate or workspace test re-run (gate 32/32 green per brief).

## Verdict per AC

All 30 AC: the clauses as written are implemented and each has a test that measures it. Verdicts that differ
from a plain PASS:

| AC | Verdict | Why |
|----|---------|-----|
| AC-07.d / AC-12.c | PARTIAL | "commit with nothing staged → `git.nothing_to_commit`" fails when the work tree has only untracked files (F2). The tests use a modified tracked file only. |
| AC-17.a | PASS, edge defect | The clause example passes. Resolving a `name` field to a side whose slug differs from the file stem stages a deletion instead (F1). |
| AC-11 | PASS, race | All clause tests pass. After C2 a direct `git_status` can still broadcast an older status than the refresh loop's last one (F3). |
| AC-13 | PASS, edge | After C1, a successful switch whose session reload fails reports an error, though the branch changed (F4). |
| AC-14.f / AC-14.g | PASS, edge | Conflict detection after a failed pull only looks at the workspace-scoped status (F5). |
| AC-18 | PASS, edge | `git_init` runs outside the ops mutex and leaves a half-initialized repo when `git add` fails (F6). |

## Clause → test map (what measures each clause)

- AC-01.a–d: `crates/model/src/git/tests.rs` `ac01_a_enums_use_snake_case_strings`, `ac01_b_resolution_is_tagged_by_type` (missing `keep` → error), `ac01_c_structs_round_trip_and_write_null_for_none`, `ac01_d_log_limit_is_twenty`; T0a copies in `acceptance_m5a/m10/model.rs` (`ac01_a…ac01_d`). AC-01.e: `crates/engine/tests/i18n_codes.rs::ac01_e_m10_codes_args_and_sentences`. Code: `crates/model/src/git.rs` (no `skip_serializing_if`, so `None` → `null`), `crates/engine/src/error.rs` (12 codes + args + `WARNING_CODES` `workspace.git_conflict`). OK.
- AC-02: GATE steps (`deny`, `gix-only-in-sendrook-git`, `git-no-tokio`, `git-crate-deps`) + `crates/engine/tests/layering.rs`. `crates/git/Cargo.toml` deps ⊆ {gix, libc, sendrook-model, similar, thiserror}. OK.
- AC-03: `crates/git/src/status/tests.rs` `ac03_a…ac03_f`; `m10/git_lib.rs` `ac03_a…ac03_f`. Code `crates/git/src/status.rs:183-315`. gix 0.91 defaults checked: `index_worktree.rewrites = None` (so worktree `Rewrite` items, which are ignored at :221, never come), `empty_patterns_match_prefix = false` (status is not narrowed to the process CWD), tree↔index renames come from `diff.renames` (D38). Staged state wins over the worktree state in `mark` (:301-307). OK.
- AC-04: `read/tests.rs` `ac04_b/c/d…`, `status/tests.rs` `the_upstream_and_the_distance…`, `repo/tests.rs` `ahead_behind_counts_each_side_since_the_merge_base`; `git_lib.rs` `ac04_a…ac04_d`. `ahead_behind` (`repo.rs:70-100`) = rev-walk tip hiding other, same as `rev-list --count`. OK.
- AC-05: `read/tests.rs` `ac05_a…ac05_d`, `git_lib.rs` `ac05_a…ac05_d`. OK.
- AC-06: `read/tests.rs` `ac06_a/b/c…`, `git_lib.rs` `ac06_a…ac06_c`. HEAD `read.rs:166-170` reads stage 1/2/3 correctly (the `Stage::Ours` twice seen in the work tree was a transient mutation by another agent, not committed). OK.
- AC-07: `crates/git/src/cli/tests.rs` `ac07_a_*` (env script, `SSH_ASKPASS` removed, stdin null), `ac07_b_*`, `ac07_c_fetch_to_a_401_server_is_auth_failed_within_10s`, `ac07_d_*`, `ac07_e_*` (400-char cap, stdout fallback, case-by-case table), `ac07_f_*` (≤1 s, group killed, grandchild holding pipes), `ac07_g_*`; `git_lib.rs` `ac07_a…ac07_g`. Gap: F2.
- AC-08: `crates/workspace/src/conflict/tests.rs` `ac08_a_*`, `ac08_b_*`, `ac08_c_*` (folder, collection, manifest, env, example, every file warns once), `ac08_d_save_after_open_writes_clean_deterministic_files`, `ac08_e_*`; `m10/status.rs::ac08_b_open_shows_our_side…`. The save rewrite works because `Plan::on_disk` (`workspace/src/lib.rs:783-794`) cannot parse the marker text, so the file is written again. OK.
- AC-09: `runner/git_status.rs` `ac09_a_pull_with_markers_reloads_with_the_ours_side`, `ac09_b_reopen_warns_git_conflict_with_the_path`, `ac09_c_git_dir_writes_send_no_workspace_event`; `m10/status.rs` `ac09_a/b/c`. Watcher split `engine/src/watch.rs:125-134`. OK.
- AC-10: `runner/git_status.rs` `ac10_a…ac10_g` (incl. `ac10_g_renamed_request_is_marked_modified`, `ac10_g_deleted_request_marks_only_its_parents`); `m10/status.rs` `ac10_a…ac10_g`. Folding in `engine/src/git/status.rs:114-139`: meta files start one level up, a file with no loaded node gives its parents `Modified`, conflicted gives `Conflicted`, rank `Conflicted > Modified > New`. Traced: new request in a folder → folder `Modified` through `_folder.yaml` order; deleted folder → only existing parents; examples live next to their request, so their parents fold correctly. OK.
- AC-11: `runner/git_status.rs` `ac11_a_external_write_pushes_status`, `ac11_b_save_request_pushes_status`, `ac11_d_external_commit_pushes_empty_files`, `ac11_e_unchanged_status_is_not_pushed`; `runner/git_ops.rs` `ac11_c_stage_pushes_status`, `ac11_c_commit_pushes_status` (D47); `m10/status.rs` `ac11_a…ac11_e`. Race: F3.
- AC-12: `runner/git_ops.rs` `ac12_a…ac12_d`; `m10/ops.rs` `ac12_a…ac12_d`. Gap: F2.
- AC-13: `runner/git_ops.rs` `ac13_a…ac13_d`; `m10/ops.rs` `ac13_a…ac13_d`. C1 (`git_switch` reloads the session before returning, `ops.rs:86-92`) plus watcher: the watcher's later batch finds the index fingerprints already updated (`changed_on_disk` false) and an equal model, so there is no second event and no lost reload. Edge: F4.
- AC-14: `runner/git_sync.rs` `ac14_a…ac14_g`; `m10/sync.rs` `ac14_a…ac14_g`. The cancel flag is registered before waiting on the ops mutex, and `exec` checks it before spawning, so a cancel while queued works. Edge: F5, F7.
- AC-15: `runner/git_sync.rs` `ac15_a_pull_over_a_draft_reports_changed_on_disk`, `ac15_b_pull_over_a_draft_keeps_it_and_offers_the_teammate_version`; `m10/sync.rs::ac15_a_b_…`. Uses the existing `watch::merge` AR-25 path. OK.
- AC-16: `runner/git_conflict.rs` `status_shows_the_merge…`, `conflict_has_the_three_requests…`, `conflict_lists_the_differing_fields_in_order`, `conflict_of_a_path_without_conflict_is_refused`, `conflict_of_a_file_that_is_no_request_has_only_the_texts`, `header_fields_compare_whole_entries_by_name_and_position`; `m10/conflict.rs` `ac16_a…ac16_e`. Field order relies on `serde_json` `preserve_order` (on in the workspace `Cargo.toml`). OK.
- AC-17: `runner/git_conflict.rs` `resolve_by_fields_…`, `resolve_with_theirs_…`, `resolve_with_ours_…`, `resolve_with_the_side_that_deleted_the_file_removes_it`, `committing_the_resolved_merge_ends_it`, `resolve_with_a_field_left_out_is_refused_and_changes_nothing`, `merge_abort_restores_the_file_from_before_the_pull`; `runner/git_ops.rs` `ac17_g_*`; `m10/conflict.rs` `ac17_a…ac17_g`. Merge logic (`engine/src/git/conflict.rs:225-263`): start from ours, a `Theirs` key takes theirs or drops; a header replaces the whole entry at its position, an only-theirs header is appended; `settings` gets created when ours has none (`RequestSettings` is skipped when empty, never `null`). Edge: F1.
- AC-18: `runner/git_init.rs` `ac18_a_*`, `ac18_b_*`; `m10/status.rs` `ac18_a…`, `ac18_b…`. Edge: F6.
- AC-19: `app/src-tauri/tests/run_ipc/git_ipc.rs` `ac19_a_ac19_b_*`, `ac19_b_*`; `acceptance_m5a/m10/ipc.rs` `ac19_a_commands_registered_bound_and_thin`, `ac19_b_main_and_git_window_capabilities`, `ac19_d_refused_commit_is_a_coded_ipc_error`. Commands are one-line forwards (`commands/git.rs`). OK.
- AC-20: `acceptance_m5a/m10/events.rs` `ac20_a…ac20_d` (ac20_b checks that another workspace's main window gets none); `run_ipc/git_ipc.rs` `ac20_a_*`, `ac20_c_*`, `ac20_d_*`. `open_git` reuses `forward_workspace_events`, which registers once per engine (`windows.rs:671-681`); `companions_left_by` includes `is_git`. OK.
- AC-21: `app/ui/tests/acceptance/m10/sidebar.test.ts` `ac21_a…ac21_d`; `sidebar-git.test.ts`. Sidebar only reads `gitMarks` by id; it never folds marks itself (AR-04). OK.
- AC-22: `m10/bar.test.ts` `ac22_a…ac22_g`; `git-bar.test.ts`. AC-22.f: the `App.svelte` `$effect` on `workspaceRoot` calls `resetGit` then `loadGit`. A `git://changed` from the previous workspace still in flight could drop that read (store `reads++`). This heals itself: after C2 the direct read also broadcasts the new status, which then reaches the window. Not a finding.
- AC-23: `m10/window.test.ts` `ac23_a…ac23_f`; `git-sidebar.test.ts`. OK.
- AC-24: `m10/window.test.ts` `ac24_a…ac24_e`; `commit-box.test.ts`. `ending = merging && !conflicted` enables Commit Merge. OK.
- AC-25: `m10/conflict.test.ts` `ac25_a…ac25_g`; `conflict-view.test.ts`. OK.
- AC-26: `src/GitWindow.test.ts` (focus → `git_status`, `git://changed` updates lists); `src/lib/commands.test.ts` (git-open, `reasonKey`). OK.
- AC-27 / AC-28 / AC-30: GATE (i18n, fidelity, responsive, fmt/clippy/test-workspace, no new test binaries). Outside this lens; nothing contradicts them in the code read.

## Findings

### F1 — P2 — Field resolution that renames the request stages a deletion, not the merged file
`crates/engine/src/git/conflict.rs:109-133` (stage at :129); `crates/workspace/src/lib.rs:798-829` (`assign`).
`git_resolve(path, Fields)` saves the merged request through the normal save path and then runs
`git add -A -- <path>` on the original conflicted path only. The save picks the file name from the request
`name`: a known item keeps its file only while `slug::is_variant(stem, slugify(name))` holds; otherwise it gets
a new `<slug>.req.yaml` and the old file is removed as stale. So when `name` is a differing field and the side
kept has a name whose slug does not fit the stem (theirs renamed the request by editing its YAML, so the path
stayed), the save writes `new-slug.req.yaml` and deletes `create-order.req.yaml`. `git add -A -- create-order.req.yaml`
then stages the deletion. The conflict is "resolved" as a delete and the merged file stays untracked; the parent
`_collection.yaml`/`_folder.yaml` order change is unstaged too. "Commit Merge" (enabled with 0 staged once no
conflict remains) then commits a merge that deletes the request, and a push spreads it. Fix: stage the paths the
save wrote or removed for that item (old path, new path, parent meta), e.g. from the index before and after
`commit`. No test covers a differing `name` (AC-17 tests change url/settings/header only). Confidence 0.6
(derived from the save code; not reproduced end to end).

### F2 — P2 — "Nothing staged" with only untracked files is `git.command_failed`, not `git.nothing_to_commit`
`crates/git/src/cli.rs:45` (`NOTHING` needles), classified at :121.
With nothing staged and only untracked files in the work tree, `git commit` (LC_ALL=C) prints
`nothing added to commit but untracked files present (use "git add" to track)` and exits 1. Probe in `/tmp`
confirmed. That text contains neither `nothing to commit` nor `no changes added to commit`, so `Cli::run`
returns `CommandFailed { step: "commit" }`. The engine maps that to `git.command_failed`, against AC-07.d /
AC-12.c and the Mã table. In the app this happens, for example, after only adding examples or a new environment
file, then committing from a stale status or through the engine API. The Commit button's 0-staged guard hides it
in the normal UI path. The tests only use a modified tracked file (`cli/tests.rs:274`
`ac07_d_commit_with_nothing_staged_is_nothing_to_commit`, `runner/git_ops.rs:218`). Fix: add
`"nothing added to commit"` to `NOTHING` and a case to `ac07_e_stderr_texts_are_classified_case_by_case`.

### F3 — P3 — After C2, a direct `git_status` can overwrite a newer status with an older one
`crates/engine/src/git/status.rs:32-41` (direct read then `send_if_changed`), :47-73 (refresh loop), :76-83.
Refresh-loop reads are serialized (`running`/`pending`), but direct `Engine::git_status` reads (every UI
`loadGit`: window focus, after each operation, `git_conflict`) run on the blocking pool concurrently with that
loop, and both call `send_if_changed`. Take a direct read that starts before an outside change and finishes after
the loop has read and sent the newer status. It still differs from `last`, so `last` becomes the older status and
that status goes to every main and Git window. No refresh is pending, so nothing corrects it until the next file
or `.git` change, or the next focus. The window that asked also takes the stale read result. Before C2 a direct
read never touched subscribers. Fix: number reads (ticket taken before reading) and in `send_if_changed` drop a
result older than the last one sent, or run direct reads through the refresh loop. Not covered by a test (timing
race). Confidence 0.5.

### F4 — P3 — `git_switch` reports an error after the branch has switched
`crates/engine/src/git/ops.rs:86-92` (C1).
After `git switch` succeeds, `self.refresh(&mut s).await?` reloads the session with `sendrook_workspace::open`.
If the target branch has a file the loader rejects (`workspace.parse` and similar; the watcher's `reload`
ignores such errors), `git_switch` returns that error although HEAD and the work tree are already on the new
branch. AC-13.d ties an error to "branch and files unchanged", so the UI shows a failure while the branch picker
then shows the new branch. Fix: after a successful switch, ignore or downgrade the reload error the way the
watcher does, or return `Ok` and leave the error to the watcher path.

### F5 — P3 — Pull conflict detection only looks at the workspace-scoped status
`crates/engine/src/git/sync.rs:181-189`.
A failed `git pull` counts as "stopped at a conflict" when `repo.status()` lists a `Conflicted` file, and that
status is filtered to the workspace prefix and includes conflicts from earlier merges.
(a) A merge with unresolved conflicts is already in progress and the user presses Pull: git refuses
("Pulling is not possible because you have unmerged files"), but the existing conflicted file makes
`git_sync` return `Ok(())`, so the refusal is not reported.
(b) The workspace is a subfolder and the pull's conflict is outside it: the result is
`git.command_failed {step:"pull"}`, yet a merge is left in progress (`merging` set, no conflicted row). The Git
window then offers Commit Merge, which fails, and no Abort Merge: D44 shows it only in ConflictView.
The contract reads "index has unmerged entries after the pull". Fix: compare the unmerged state (or `MERGE_HEAD`)
before and after the pull across the whole index.

### F6 — P3 — `git_init` is outside the ops mutex and leaves a half-initialized repo when `git add` fails
`crates/engine/src/git/init.rs:211-239`; `crates/engine/src/git.rs:228-252`.
(a) The contract says every CLI operation of one engine runs serially under the mutex, and `git_init` does not
take `git.ops`. Two quick Initialize clicks (GitBar has no busy state) both pass the `discover` check; the second
then fails with `workspace.git_inside_repo` → `git.command_failed {step:"init"}` while the first one succeeds.
(b) `init_repo` runs `git init` first and then `git add -- <every index file> .gitignore`. If a workspace file is
matched by the workspace's own `.gitignore` (for example an ignored `environments/*.env.yaml`), git adds the rest
but exits 1. If `.gitignore` is missing (a workspace opened but never saved by Sendrook), git exits 128 and adds
nothing. Both probed in `/tmp`. Either way `git_init` returns `command_failed`, `.git` exists with no commit, and
a retry fails with "already in a Git repository". Fix: take `git.ops`; skip ignored or missing paths (or
`git add -A -- <root>`); remove `.git` when a step after `git init` fails.

### F7 — P3 — Cancel sends SIGKILL to the group, so git cannot clean its lock files
`crates/git/src/cli.rs:344-352`.
`kill` sends `SIGKILL` to the process group. Git removes `index.lock` and ref `*.lock` files from its signal
handlers, which never run on SIGKILL. A pull cancelled after the fetch, during its merge or checkout, can leave
`.git/index.lock`, and every later stage, commit, switch or pull then fails until the user deletes it by hand.
A cancel during the network wait (the usual case) holds no lock. Fix: send SIGTERM to the group, then SIGKILL
after about 300 ms; that still fits the ≤ 1 s budget of AC-07.f. Confidence 0.4 (timing-dependent).

## Areas checked with no finding
- C1 and the watcher: no double `WorkspaceEvent` (`disk_changed` comes from the fingerprints the switch already
  updated), and no deadlock: `git_resolve` holds ops then session, nothing holds session then waits on ops, and
  `Engine::write` only calls the non-blocking `request_refresh`.
- `.git` routing: only batches whose paths are all under `.git` skip `reload`; `.gitignore` does not match.
  `GIT_OPTIONAL_LOCKS=0` plus gix status (which does not write the index) means no refresh feedback loop.
- Merge state: `MERGE_HEAD` read from the worktree-private `git_dir`; `theirs` is the upstream name when
  `MERGE_HEAD` is its tip; `commits` = theirs-only count.
- Error mapping `GitError` → `EngineError` is one-to-one; empty message is checked before git runs; during a
  merge a blank message goes to `--no-edit` and a typed one is used as typed (D43).
- UI store: the generation and read counter drop late answers; `sync` runs one at a time; a cancel arriving
  while the op waits for the mutex still cancels; the Git window branches/log reads drop stale answers.
- Sidebar letters: computed only in the engine and read by id in `Sidebar.svelte`.
