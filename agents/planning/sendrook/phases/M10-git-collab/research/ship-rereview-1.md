# M10 ship: re-review of converge round 1

Range: `git diff eeb08367..HEAD -- crates app tools locales` (commits 3798140d..0658624a). Lenses: security, correctness, convention.
Read-only: no tracked file was changed. Probes used throwaway repos under `/tmp` (now deleted) and the real git CLI with the `FIXED_ENV` variables. One scratch crate called the real `sendrook_git::Repo::discover`.
Tests run (all pass):
- `cargo test -p sendrook-git` on the 12 new or changed tests (filter marker, glob, magic, `--orphan`, inherited vars, untracked-only commit, binary).
- `cargo test -p sendrook-engine --features fixture --test runner`: 4 `git_init::` tests, `resolve_keeping_a_name_that_moves_the_file_stages_the_move` and `stage_and_unstage_of_no_paths_change_nothing`.
- `vitest`: git-bar, GitWindow and fixture, 6 matching tests.

## Verdict per finding

| Finding | Verdict | Evidence |
|---|---|---|
| Sec F1 (P1) gix status runs repo filter drivers | **fixed** | `crates/git/src/repo.rs:71-87` drops the `filter`/`diff`/`merge` sections whose source kind is `Repository`. Every read goes through `open()` (`status.rs:17`, `read.rs:20,60,102,156`, `repo.rs:98`). Section lookup is case-insensitive (gix-config `section::Name` `eq_ignore_ascii_case`), so `[Filter "x"]` is also dropped. Included files keep their parent's source (`gix-config includes/mod.rs:142`), so `include.path` cannot get around it. Test `repo/tests.rs:47 reads_never_run_commands_from_the_repository_config` (clean, smudge, process, textconv, diff.command, core.fsmonitor; status, diff and conflict) passes. Matches D52. |
| Sec F2 (P2) glob pathspecs | **fixed** | `cli.rs:23` `GIT_LITERAL_PATHSPECS=1`. Tests `cli/tests.rs:207 stage_takes_a_glob_character_in_a_path_literally` and `:217 take_and_remove_leave_a_file_matching_the_path_as_a_glob_alone` pass. The AC-07.a env dumps were updated (`cli/tests.rs:131`, `m10/git_lib.rs:439`). |
| Sec F3 (P3) `:/`, `:(top)` magic | **fixed** | Same env variable. `cli/tests.rs:235 stage_does_not_read_pathspec_magic_in_a_path`: `:/outside.txt` from `api/` gives `git.command_failed` and stages nothing. `rel_path` still accepts a leading `:`, which is now harmless. |
| Sec F4 (P3) branch read as an option | **fixed** | `cli.rs:260` refuses a leading `-`. `cli.rs:269` uses `switch -q -- <branch>` (probe: `git switch -q -- feat` gives rc 0). Test `cli/tests.rs:424 ac07_e_a_branch_name_is_never_read_as_an_option` (`--orphan=x`, `--detach`, `-`; branch and tree unchanged). |
| Sec F5 (P3) `git_stage([])` stages the whole tree | **fixed** | `engine/src/git/ops.rs:39,51` return early on empty input. Test `runner/git_ops.rs:159 stage_and_unstage_of_no_paths_change_nothing`. |
| Sec F6 (P2) an ignored file leaves a half-made repo | **fixed, but the fix adds N2** | `init.rs:40` uses `add -A -- .` (honours `.gitignore`). `init.rs:57-61` removes `.git` when a step fails. Tests `runner/git_init.rs:147 init_leaves_out_what_the_gitignore_ignores` and `:165 init_that_fails_after_git_init_leaves_no_repository_behind`. |
| Sec F7 (P3) inherited `GIT_DIR`/`GIT_WORK_TREE`/`GIT_INDEX_FILE` | **partially fixed** | `Cli::command` removes `REMOVED_ENV` (`cli.rs:28,103-105`); test `cli/tests.rs:164`. Not covered: `engine/src/git.rs:265-276 run_git` (used by `init_repo` and the new `first_commit`, so both workspace creation and `git_init`) sets only `FIXED_ENV` and keeps the inherited `GIT_DIR`/`GIT_WORK_TREE`/`GIT_INDEX_FILE`. With `GIT_DIR` inherited, `gix::discover` (which ignores it) reports no repo. Then `git init`, `add` and `commit` go to that other repository and its index, and `git_init` returns Ok. Fix: make the list `pub` and `env_remove` it in `run_git` too. |
| Corr F1 (P2) a Fields resolve that renames stages a deletion | **fixed for the request and its meta file** | `conflict.rs:97,123-135,145` stage the old path, the new path and the `_folder.yaml`/`_collection.yaml` in the new directory. Test `runner/git_conflict.rs:391`: nothing unmerged, unstaged or untracked; HEAD has `place-order.req.yaml` with the merged name and url. Remaining gap (P3, [INFERENCE] from `workspace/src/lib.rs:1377-1396` `example_fits`/`example_fresh`): saved examples (`<stem>.<ex>.example.yaml` + `.example.body`) are renamed along with the request, but those paths are not staged. They stay as unstaged deletions plus untracked files after Commit Merge. Nothing is lost; the old example files stay in the tree. |
| Corr F2 (P2) untracked-only commit is `command_failed` | **fixed** | `cli.rs:63` `"nothing added to commit"`. Tests `cli/tests.rs:382 ac07_d_commit_with_only_untracked_files_is_nothing_to_commit` (real git) and the new case in `:493 ac07_e_stderr_texts_are_classified_case_by_case`. |
| Corr F6 (P3) init outside the ops mutex, half-made repo | **fixed, but the fix adds N1** | (a) `init.rs:21` takes `git.ops`. (b) see Sec F6. A missing `.gitignore` is handled: `runner/git_init.rs:128`. |
| Conv F1 (P2) New Branch sheet has no fixture or responsive entry | **fixed** | New `app/ui/src/dev/screens/git-branch.ts` (root `prompt-dialog`, long name typed). `fixture.ts` lists it. `tools/fidelity/responsive.js:93-94` adds `git-branch` and `git-branch-vi`. Tests `fixture.test.ts:837` (gate ids, no artboard pair) and `:852`. Both TABLEs (`design-fixture-screens`, `m4r/fixture`) are updated. |
| Conv F2 (P2) a failed Initialize shows nothing | **fixed** | `GitBar.svelte:24-29` calls `notify.error(gitError, {titleKey:'git-bar-init-failed'})`. `run()` keeps the error: `fail` clears `readFailed`, so the reload after it does not wipe the error. The key exists in en and vi (`locales/*/git-bar.ftl`), with no em dash. Tests `git-bar.test.ts:89` (vi title, card) and `:106` (a late answer after `resetGit` gives no card). The store's header comment is updated. |
| Conv F3 (P3) init fails without `.gitignore` | **fixed, but the fix adds N2** | `init.rs:40` no longer names `.gitignore`. Test `runner/git_init.rs:128`. |
| Test T-1 (P2) the `\|\|`→`&&` mutant survives | **fixed** | `read/tests.rs:310` (text gains a NUL byte), `:321` (untracked binary), `:331` (binary loses its NUL byte). With `&&`, the first and third tests fail. |
| Test T-3 (P3) drag regions untested | **fixed** | `GitWindow.test.ts:118`: the content `header[data-tauri-drag-region]` and the first child of the Source control side. The native part stays manual. |

Convention lens on the new code:
- No AC, task or decision ids in product comments.
- No new test binaries; the new tests are modules or lib tests.
- en and vi keys match.
- `run_git` and `first_commit` follow the engine's existing init pattern.

## New defects introduced by the diff

### N1 · P2 · `crates/engine/src/git/init.rs:57-61`. A failed Initialize deletes a `.git` that was there before, history included
The cleanup removes `root/.git` whenever it exists after a failed step. It never checks whether the folder existed before `git init`. `Repo::discover` returns `Ok(None)` for a damaged `.git` that has no `HEAD` (gix-discover `is.rs:73` "Missing HEAD"; confirmed with the real `Repo::discover`: `Ok(false)`). The bar then offers Initialize.

Reproduced in `/tmp` with the exact `first_commit` steps on a repo whose `.git/HEAD` was deleted:
- `git init` gives rc 0 and puts HEAD back (history `c1` is reachable again);
- `add` gives 0, `rm --cached` gives 0;
- `commit` gives rc 1 (`nothing to commit, working tree clean`).

So `git_init` fails and `remove_dir_all(.git)` erases every object and ref of the repository. A missing identity reaches the same path. A `.git` whose `HEAD` holds garbage behaves the same way (`git init` rc 0). Before this diff nothing was deleted, and `git init` had in fact repaired the repository.

Fix: before `first_commit`, record `root.join(".git").symlink_metadata().is_err()`, and remove only when this run created `.git`.

### N2 · P2 · `crates/engine/src/git/init.rs:38-51`. Initialize without a `.gitignore` commits the workspace `.env` secrets
`git_init` now stages `add -A -- .` and leaves out only `.sendrook`. `.env` is the workspace secrets file (`workspace/src/lib.rs:69-70` `GITIGNORE_LINES`, read by `engine/src/vars.rs:158`). It is kept out of git only by the `.gitignore` line that a save adds. If the folder has no `.gitignore` (the exact case this round fixed: `runner/git_init.rs:128`), or its `.gitignore` lacks `.env`, the first commit contains `.env`. A later Push sends it to the remote.

Probe (`/tmp`, `GIT_LITERAL_PATHSPECS=1`, the same 3 steps): `git ls-files` gives `.env`, `collections/x.req.yaml`. Before the diff, only `FileIndex` files and `.gitignore` were added, so `.env` was never committed. The new test only checks that `.sendrook/` is left out.

Fix: call `sendrook_workspace::add_gitignore_lines(&root, &[".sendrook/", ".env"])` (the save's `GITIGNORE_LINES`) before staging. That writes and commits `.gitignore` as before, and the `rm --cached .sendrook` step is then no longer needed. Add `.env` to `init_without_a_gitignore_…`.

## Summary
14 findings checked: 11 fixed, 3 fixed but with a gap or a new defect (Sec F7 partial; Corr F1 leaves the example files of a moved request unstaged, P3). New: N1 (P2, deletes an existing `.git`) and N2 (P2, commits `.env`). Both come from the `git_init` rewrite in `0658624a`. Verdict: NEEDS-FIX (N1, N2; Sec F7 `run_git` env).
