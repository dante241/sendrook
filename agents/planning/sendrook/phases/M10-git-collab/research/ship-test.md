# M10 ship — test lens (ShipTester)

Scope: `### Mệnh đề` of M10-CONTEXT.md (AC-01.a … AC-30.c), code range c1c5700a..HEAD.
Product tree verified clean after every mutation (`git checkout -- <file>` + `git diff --quiet`); final `git diff --quiet -- crates app` = clean.
Unrelated pre-existing dirt (not touched): AGENTS.md, agents/planning/sendrook/STATE.md, .omp/rules/rust-tests.md.

## 1. AC → test map (non-[manual] clauses)

Abbreviations: `model` = crates/model/src/git/tests.rs; `gst` = crates/git/src/status/tests.rs; `grd` = crates/git/src/read/tests.rs;
`gcli` = crates/git/src/cli/tests.rs; `wsc` = crates/workspace/src/conflict/tests.rs; `A/` = crates/engine/tests/acceptance_m5a/m10/;
`R/` = crates/engine/tests/runner/; `AA/` = app/src-tauri/tests/acceptance_m5a/m10/; `UA/` = app/ui/tests/acceptance/m10/.

| Clause | Executable test(s) |
|---|---|
| AC-01.a | model `ac01_a_enums_use_snake_case_strings`; A/model.rs `ac01_a_enums_are_snake_case_strings` |
| AC-01.b | model `ac01_b_resolution_is_tagged_by_type`; A/model.rs `ac01_b_resolution_is_tagged_by_type` |
| AC-01.c | model `ac01_c_structs_round_trip_and_write_null_for_none`; A/model.rs `ac01_c_dtos_round_trip_and_write_none_as_null` |
| AC-01.d | model `ac01_d_log_limit_is_twenty`; A/model.rs `ac01_d_log_limit_is_20`; R/git_ops.rs `git_log_is_capped_at_the_limit` |
| AC-01.e | crates/engine/tests/i18n_codes.rs `ac01_e_m10_codes_args_and_sentences` (+ `every_error_code_has_a_key_in_en_and_vi`, `every_warning_code_…`) |
| AC-02.a | crates/engine/tests/layering.rs `ac02_a_git_in_the_layering_matrix_used_by_the_engine_only`; crates/engine/tests/acceptance_m1/layering.rs (matrix row) |
| AC-02.b | layering.rs `ac02_b_only_sendrook_git_depends_on_gix`, `ac02_b_git_reaches_only_its_listed_deps_and_no_tokio`; GATE `gix-only-in-sendrook-git`, `git-crate-deps`, `git-no-tokio` |
| AC-02.c | layering.rs `ac02_a_…` (cli/app have no sendrook-git/gix); app/src-tauri/tests/acceptance_m2/contract.rs `LATER_RUST_DEPS` (gix, sendrook-git) + its `workspace = true` check (line ~516); GATE `git-crate-users` |
| AC-02.d | GATE `deny` |
| AC-02.e | **none executable** — CONTEXT says "bằng chứng ở diff, kiểm ở review"; ARCHITECTURE.md lines 26/48 do name `sendrook-git` (review evidence present) |
| AC-03.a | gst `ac03_a_paths_are_relative_…`, `ac03_a_a_workspace_at_the_repository_root_…`; A/git_lib.rs `ac03_a_…` |
| AC-03.b | gst `ac03_b_staged_and_unstaged_follow_index_and_work_tree`; A/git_lib.rs `ac03_b_staged_and_unstaged_flags` |
| AC-03.c | gst `ac03_c_deleted_files_and_one_new_entry_per_file_in_a_new_folder`; A/git_lib.rs `ac03_c_…` |
| AC-03.d | gst `ac03_d_a_staged_move_is_one_renamed_entry_with_its_old_path`; A/git_lib.rs `ac03_d_git_mv_is_one_renamed_entry` |
| AC-03.e | gst `ac03_e_ignored_files_are_absent_and_files_are_sorted_by_path`; A/git_lib.rs `ac03_e_…` |
| AC-03.f | gst `ac03_f_a_folder_outside_any_repository_has_no_repo`, `ac03_f_a_repository_without_commits_…`; crates/git/src/repo/tests.rs `a_folder_outside_any_repository_has_none`; A/git_lib.rs `ac03_f_…` |
| AC-04.a | gst `the_upstream_and_the_distance_to_it_come_from_the_tracking_branch`; repo/tests.rs `ahead_behind_counts_each_side_since_the_merge_base`; A/git_lib.rs `ac04_a_ahead_and_behind_the_upstream` |
| AC-04.b | grd `ac04_b_a_detached_head_has_no_branch_and_a_short_head`; gst `a_detached_head_has_no_branch`; A/git_lib.rs `ac04_b_no_upstream_and_detached_head` |
| AC-04.c | grd `ac04_c_branches_are_sorted_by_name_…`, `ac04_c_the_current_branch_follows_a_switch`, `ac04_c_a_detached_head_has_no_current_branch`; A/git_lib.rs `ac04_c_…` |
| AC-04.d | grd `ac04_d_log_lists_the_newest_commits_first_…`, `ac04_d_mine_is_false_…`, `ac04_d_log_of_a_repository_without_commits_is_empty`; A/git_lib.rs `ac04_d_…` |
| AC-05.a | grd `ac05_a_worktree_diff_is_the_hunks_only`, `ac05_a_hunks_keep_three_lines_of_context`; A/git_lib.rs `ac05_a_…` |
| AC-05.b | grd `ac05_b_staged_diff_is_head_against_index_and_ignores_later_worktree_edits`; A/git_lib.rs `ac05_b_…` |
| AC-05.c | grd `ac05_c_an_untracked_file_diffs_against_empty`, `ac05_c_a_newly_staged_file_…`; A/git_lib.rs `ac05_c_untracked_file_diff` |
| AC-05.d | grd `ac05_d_a_file_with_a_nul_byte_is_binary_without_text`, `ac05_d_an_unchanged_file_has_empty_text`; A/git_lib.rs `ac05_d_binary_and_unchanged_files` (weak: see M07) |
| AC-06.a | grd `ac06_a_modify_modify_conflict_reads_the_three_stages_from_the_index`; A/git_lib.rs `ac06_a_…` |
| AC-06.b | grd `ac06_b_modify_delete_leaves_the_deleting_side_none`, `ac06_b_add_add_has_no_base`; A/git_lib.rs `ac06_b_…` |
| AC-06.c | grd `ac06_c_status_reports_the_conflicted_path_as_conflicted`, `ac06_c_a_path_that_is_not_conflicted_has_none`; A/git_lib.rs `ac06_c_…` |
| AC-07.a | gcli `ac07_a_every_command_gets_the_fixed_env_without_ssh_askpass_and_null_stdin` (+2); A/git_lib.rs `ac07_a_…` |
| AC-07.b | gcli `ac07_b_missing_program_is_not_installed`; A/git_lib.rs `ac07_b_…` |
| AC-07.c | gcli `ac07_c_fetch_to_a_401_server_is_auth_failed_within_10s` (+A/git_lib.rs) |
| AC-07.d | gcli `ac07_d_pull_…no_upstream`, `ac07_d_push_…`, `ac07_d_commit_with_nothing_staged_…`, `ac07_d_commit_without_identity_…` |
| AC-07.e | gcli `ac07_e_switch_to_a_missing_branch_…`, `ac07_e_message_is_stderr_trimmed_to_at_most_400_chars`, `ac07_e_message_falls_back_to_trimmed_stdout_…`, `ac07_e_stderr_texts_are_classified_case_by_case` |
| AC-07.f | gcli `ac07_f_fetch_to_a_hanging_…`, `ac07_f_cancel_kills_the_whole_process_group_of_the_command` |
| AC-07.g | gcli `ac07_g_*` (11 tests); A/git_lib.rs `ac07_g_stage_unstage_commit_switch` |
| AC-08.a | wsc `ac08_a_ours_takes_ours_side_of_standard_block`, `…_diff3_block`, `…keeps_lines_outside_blocks`, `…without_markers_is_none` |
| AC-08.b | wsc `ac08_b_request_conflict_opens_with_ours_and_warns`, `ac08_b_diff3_…`; A/status.rs `ac08_b_open_shows_our_side_…` |
| AC-08.c | wsc `ac08_c_folder_order_…`, `_collection_`, `_manifest_`, `_environment_`, `_example_`, `ac08_c_every_conflicted_file_warns_once` |
| AC-08.d | wsc `ac08_d_save_after_open_writes_clean_deterministic_files` |
| AC-08.e | wsc `ac08_e_unparsable_ours_side_is_parse_error`, `ac08_e_unparsable_ours_manifest_…`, `ac08_e_clean_files_open_as_before_…` |
| AC-09.a/b/c | R/git_status.rs `ac09_a_…`, `ac09_b_…`, `ac09_c_git_dir_writes_send_no_workspace_event`; A/status.rs `ac09_a/b/c_…` |
| AC-10.a…g | R/git_status.rs `ac10_a_…` … `ac10_g_renamed_request_is_marked_modified`, `ac10_g_deleted_request_marks_only_its_parents`; A/status.rs `ac10_a…g_…` |
| AC-11.a/b/d/e | R/git_status.rs `ac11_a_external_write_pushes_status`, `ac11_b_save_request_pushes_s…`, `ac11_d_…`, `ac11_e_…`; A/status.rs `ac11_*` |
| AC-11.c | R/git_ops.rs `ac11_c_stage_pushes_status`, `ac11_c_commit_pushes_status`; A/status.rs `ac11_c_stage_and_commit_of_the_engine_are_sent` |
| AC-12.a…d | R/git_ops.rs `ac12_a_stage_…`, `ac12_a_unstage_…`, `ac12_b_commit_returns_summary_mine_heads_log_and_is_one_ahead`, `ac12_c_*` (3), `ac12_d_*` (3); A/ops.rs `ac12_a…d_…` |
| AC-13.a…d | R/git_ops.rs `ac13_a_*` (2), `ac13_b_switch_back_reloads_main_version_within_2s`, `ac13_c_…`, `ac13_d_*` (2); A/ops.rs `ac13_a…d_…` |
| AC-14.a/b/c/d/f/g | R/git_sync.rs `ac14_a_push_…`, `ac14_b_fetch_…`, `ac14_b_pull_…`, `ac14_c_push/pull_without_upstream…`, `ac14_d_cancel_of_a_hanging_fetch_…`, `ac14_d_cancel_of_an_unknown_id_is_false`, `ac14_f_…`, `ac14_g_…`; A/sync.rs `ac14_*` |
| AC-15.a/b | R/git_sync.rs `ac15_a_pull_over_a_draft_reports_changed_on_disk`, `ac15_b_…`; A/sync.rs `ac15_a_b_…` |
| AC-16.a…e | A/conflict.rs `ac16_a…e_…`; R/git_conflict.rs `status_shows_the_merge_and_the_conflicted_file_and_nodes`, `conflict_has_the_three_requests_…`, `conflict_lists_the_differing_fields_in_order`, `conflict_of_a_path_without_conflict_is_refused`, `conflict_of_a_file_that_is_no_request_…`, `header_fields_compare_whole_entries_by_name_and_position` |
| AC-17.a…f | A/conflict.rs `ac17_a…f_…`; R/git_conflict.rs `resolve_by_fields_…`, `resolve_with_theirs_…`, `resolve_with_ours_…`, `resolve_with_the_side_that_deleted_…`, `committing_the_resolved_merge_ends_it`, `resolve_with_a_field_left_out_…`, `merge_abort_restores_…` |
| AC-17.g | R/git_ops.rs `ac17_g_blank_message_during_merge_commits_merge_msg`, `ac17_g_typed_message_…`, `ac17_g_blank_message_outside_merge_…`; A/conflict.rs `ac17_g_*` (2) |
| AC-18.a/b | R/git_init.rs `ac18_a_*` (2), `ac18_b_*` (2) |
| AC-19.a | app/src-tauri/tests/contract.rs `ac19_a_git_commands_have_the_contract_ts_signature_and_are_wired`; run_ipc/git_ipc.rs `ac19_a_ac19_b_*` (2); AA/ipc.rs `ac19_a_commands_registered_bound_and_thin`; tests/bindings.rs |
| AC-19.b | contract.rs `ac19_b_git_capability_is_only_git_windows_…`; git_ipc.rs `ac19_b_ac19_c_default_capability_…`, `ac19_b_git_capability_is_exactly_the_listed_set_…`; AA/ipc.rs `ac19_b_main_and_git_window_capabilities` |
| AC-19.c | contract.rs `ac07_d_capability_files_are_…_and_git`; bindings.rs (177 pin); run_ipc/mock_ipc.rs, spec_ipc.rs, acceptance_m5a/m9b/ipc.rs (`git.json` in file set) |
| AC-19.d | AA/ipc.rs `ac19_d_refused_commit_is_a_coded_ipc_error` |
| AC-20.a…d | git_ipc.rs `ac20_a_git_window_spec_is_view_git`, `ac20_a_open_returns_one_git_window_per_engine`, `ac20_c_…`, `ac20_d_…`; AA/events.rs `ac20_a…d_…` (incl. `ac20_b_git_changed_reaches_the_engines_windows_only`); tests/menu.rs |
| AC-21.a…d | UA/sidebar.test.ts `ac21_a…d_…`; app/ui/src/lib/components/sidebar/sidebar-git.test.ts |
| AC-22.a…g | UA/bar.test.ts `ac22_a…g_…`; app/ui/src/lib/components/git/git-bar.test.ts; app/ui/src/lib/stores/git.test.ts |
| AC-23.a…f | UA/window.test.ts `ac23_a…f_…`; components/git/git-sidebar.test.ts |
| AC-24.a…e | UA/window.test.ts `ac24_a…e_…` (8 tests); components/git/commit-box.test.ts |
| AC-25.a…g | UA/conflict.test.ts `ac25_a…g_…`; components/git/conflict-view.test.ts |
| AC-26.a/b/c | UA/window.test.ts `ac26_a_*` (2), `ac26_b_*` (2), `ac26_c_…`; app/ui/src/GitWindow.test.ts; app/ui/src/lib/commands.test.ts `ac26_b_*` (3); menu-bridge.test.ts |
| AC-27.a…c | UA/i18n.test.ts `ac27_a_*` (2), `ac27_b_*` (3), `ac27_c_…`; GATE `test-i18n`, `ftl-no-em-dash` |
| AC-27.d | app/ui/src/lib/styles/no-hardcoded-style.test.ts `describe('source tree components/git')` + existing ui-consistency / no-inline-svg / contrast suites |
| AC-28.a | app/ui/src/dev/fixture.test.ts `AC-28.a: git-light and git-dark score …`; GATE `fidelity`, `git-pairs-no-exempt` |
| AC-28.b | GATE `fidelity`, `no-m10-phase-masks` |
| AC-28.c | fixture.test.ts `AC-28.c: the responsive gate renders git …`; GATE `responsive`, `responsive-git-screens` |
| AC-28.d | GATE `no-m10-fixture-pin`; fixture.test.ts (`git`, `git-diff` in FIXTURE_SCREENS, lines 109-110) |
| AC-29.a/b | R/git_sync.rs `ac29_a_save_stage_commit_…`, `ac29_b_push_sends_the_edit_to_the_remote`; A/sync.rs `ac29_a_b_…` |
| AC-30.a/b/c | GATE `no-new-test-binaries`, `no-test-targets`, `format-version-10`, `npm-unchanged`, `fmt`, `clippy`, `test-workspace`, `test-i18n`, `ui-check`, `ui-test`, `ui-acceptance` |

Clauses with no executable test: **AC-02.e** only (contract itself designates review as its check; evidence present in ARCHITECTURE.md:26,48). Every other non-[manual] clause has ≥ 1 named test or gate step.

## 2. Mutation spot check (25 mutations, one at a time)

| id | file:line | mutation | AC | command | result |
|---|---|---|---|---|---|
| M01 | crates/git/src/status.rs:99 | `Change::Removed => Deleted` → `Modified` | AC-03.c | `cargo test -p sendrook-git --lib status::` | killed |
| M02 | crates/git/src/status.rs:198 | `entry.staged = true` → `false` | AC-03.b | same | killed (4 fail) |
| M03 | crates/git/src/status.rs:64 | merge `commits: ahead_behind(theirs, head).0` → `.1` | AC-16.a / AC-14.f | same | killed |
| M04 | crates/git/src/read.rs:53 | branch sort `a.cmp(b)` → `b.cmp(a)` | AC-04.c | `cargo test -p sendrook-git --lib read::` | killed |
| M05 | crates/git/src/read.rs:91 | `author.email == me` → `!=` | AC-04.d | same | killed |
| M06 | crates/git/src/read.rs:142 | `context_radius(3)` → `1` | AC-05.a | same | killed |
| M07 | crates/git/src/read.rs:134 | `old.contains(&0) \|\| new.contains(&0)` → `&&` | AC-05.d | same; also `cargo test -p sendrook-engine --features acceptance --test acceptance_m5a m10::git_lib::ac05` | **SURVIVED** (both) |
| M08 | crates/git/src/read.rs:169 | `theirs: stage(Stage::Theirs)` → `Stage::Ours` | AC-06.a | same | killed |
| M09 | crates/git/src/cli.rs:85 | `.env_remove("SSH_ASKPASS")` → removes `SSH_ASKPASS_X` | AC-07.a | `cargo test -p sendrook-git --lib cli::` | killed (`ac07_a_every_command_…`) |
| M10 | crates/git/src/cli.rs:111 | `take(MESSAGE_MAX)` → `take(usize::MAX)` | AC-07.e | same | killed (`ac07_e_message_is_stderr_trimmed_to_at_most_400_chars`) |
| M11 | crates/git/src/cli.rs:349 | `libc::kill(-pid, …)` → `kill(pid, …)` | AC-07.f | same | killed (`ac07_f_cancel_kills_the_whole_process_group…`) |
| M12 | crates/git/src/cli.rs:108 | empty stderr → `""` instead of stdout | AC-07.e / AC-14.g | same | killed (`ac07_e_message_falls_back_to_trimmed_stdout…`) |
| M13 | crates/workspace/src/conflict.rs:21 | diff3 base marker `"\|\|\|\|\|\|\| "` → never matches | AC-08.a/b | `cargo test -p sendrook-workspace --lib conflict::` | killed (6 fail) |
| M14 | crates/engine/src/git/status.rs:173 | fold `rank(mark) > rank(m)` → `<` | AC-10.c | `cargo test -p sendrook-engine --features fixture --test runner git_status::ac10_c` | killed |
| M15 | crates/engine/src/git/status.rs:132 | parent mark of item-less file `Modified` → `New` | AC-10.g | `… --test runner git_status::ac10_` | killed (`ac10_g_deleted_request_marks_only_its_parents`) |
| M16 | crates/engine/src/git/ops.rs:63 | `blank && !merging` → `blank` | AC-17.g | `… --test runner git_ops::ac17_g` | killed |
| M17 | crates/engine/src/git/sync.rs:65 | `if conflicted { Ok(()) }` → `if false` | AC-14.f | `… --test runner git_sync::ac14_f` | killed |
| M18 | crates/engine/src/git/sync.rs:29 | `git_cancel` returns `false` for a known op | AC-14.d | `… --test runner git_sync::ac14_d` | killed |
| M19 | crates/engine/src/git/conflict.rs:238 | apply `keep == Theirs` → `== Ours` | AC-17.a | `… --test runner git_conflict::resolve_by_fields` | killed |
| M20 | crates/engine/src/git/conflict.rs:198 | `strip_suffix("_ms")` → `"_zz"` (key `settings.timeout_ms`) | AC-16.c | `… --test runner git_conflict::conflict_lists` | killed |
| M21 | app/ui/src/lib/stores/git.ts:91 | drop `await loadGit()` after an operation | AC-24.c / AC-24.e | `pnpm -C app/ui exec vitest run src/lib/stores/git.test.ts` | killed (16 fail) |
| M22 | app/ui/src/lib/stores/git.ts:70 | `resetGit` keeps old status (`status.set(null)` removed) | AC-22.f | same | killed (`resetGit forgets the status …`) |
| M23 | app/ui/src/lib/components/sidebar/Sidebar.svelte:845 | `data-git={mark}` → `"new"` | AC-21.a | `… vitest run src/lib/components/sidebar/sidebar-git.test.ts` | killed (2 fail) |
| M24 | app/ui/src/lib/components/git/CommitBox.svelte:28 | `staged > 0` → `staged >= 0` | AC-24.b | `… vitest run src/lib/components/git/commit-box.test.ts` | killed |
| M25 | app/ui/src/lib/components/git/GitSidebar.svelte:141 | `mixed={f.staged && f.unstaged}` → `f.staged` | AC-23.d | `… vitest run src/lib/components/git/git-sidebar.test.ts` | killed |

Score: 24 / 25 killed. Logs: /tmp/mut-M*.log (ephemeral).

### Survivor analysis — M07 (AC-05.d)
Every AC-05.d binary test (grd `ac05_d_a_file_with_a_nul_byte_is_binary_without_text`, A/git_lib.rs `ac05_d_binary_and_unchanged_files`) changes `a\0b\n` → `a\0c\n`, i.e. NUL on **both** sides. With `&&`, a file that becomes binary (text → binary), or a newly added/untracked binary file (old side empty), would be reported `binary false` and its raw bytes put in `text` — the clause "file có byte NUL → binary true, text ''" would break, and no test notices.

## 3. [manual] clauses

| Clause | Truly native-only? | Can the browser fixture / IPC tests check part of it? |
|---|---|---|
| AC-28.e native window chrome of the Git window (traffic lights, 18 px corners, border) | **Yes.** `WindowSpec::git` (app/src-tauri/src/windows.rs:221-229) uses `traffic_light: Some(TRAFFIC_LIGHT)` → `TitleBarStyle::Overlay` + `traffic_light_position` (windows.rs:260-267): buttons, corner rounding and border are drawn by NSWindow, outside the webview. The fixture render has no such pixels; screens.json `git-light`/`git-dark` mask exactly those areas with `"phase": "native"` (traffic lights 14,14 66×26; four 18×18 corners; 1 px borders). Not observable in the browser render. | Partially at IPC level only: no test asserts `WindowSpec::git(..).traffic_light == Some(TRAFFIC_LIGHT)` (git_ipc.rs `ac20_a_git_window_spec_is_view_git` checks label/url/kind only). The visual result stays manual. |
| AC-26.d native menu Window ▸ Git placement + Git window has traffic lights and is draggable | Rendering yes; placement no | Placement is already automated (AC-20.c: tests/menu.rs, git_ipc.rs `ac20_c_…`, AA/events.rs `ac20_c_…`). Draggability is DOM-observable: `data-tauri-drag-region` on `GitSidebar.svelte:98` (`.side-top`) and `GitWindow.svelte:125` (`header.tbar`) — no test asserts it; the browser fixture could. Actual drag + native menu rendering stay manual. |
| AC-14.e push/pull to a real credentialed remote (HTTPS keychain helper / SSH agent) | Yes (needs real credentials + network); not a browser concern | No. Non-interactive env (AC-07.a) and 401 → `git.auth_failed` (AC-07.c) are the automated proxies. |

No other clause in `### Mệnh đề` carries [manual].

## Findings

| id | sev | file:line | clause | finding |
|---|---|---|---|---|
| T-1 | P2 | crates/git/src/read.rs:134 (tests: crates/git/src/read/tests.rs:299, crates/engine/tests/acceptance_m5a/m10/git_lib.rs:311) | AC-05.d | Mutation `\|\|`→`&&` in binary detection survives both suites: tests only cover NUL on both sides; text→binary or new binary file is untested. |
| T-2 | P3 | agents/planning/sendrook/ARCHITECTURE.md:26,48 | AC-02.e | Only clause without an executable test (contract designates review; evidence present). |
| T-3 | P3 | app/ui/src/lib/components/git/GitSidebar.svelte:98, app/ui/src/GitWindow.svelte:125 | AC-26.d [manual] | Drag-region attribute is checkable in the browser fixture but untested; native part remains manual. |
