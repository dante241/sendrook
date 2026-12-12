# Ship test B: script runtime + engine pipeline (M5A)

Tester: TestM5A_B · worktree `.cache/ckit/ship/wt-m5a-b` @ `9cef220` · 2026-12-12
Scope: AC-05, AC-06, AC-07, AC-08, AC-09, AC-10, AC-11, AC-12, AC-13, AC-16, AC-17 (engine/history), AC-18 (engine), AC-29.
Cargo: private target `/tmp/testm5ab-target` (`CARGO_INCREMENTAL=0`), deleted at the end.

## Summary

| AC | Verdict |
|---|---|
| AC-05 | PASS (after the new test `host_wait.rs`: the old AC-05.e test let a D21 mutation through) |
| AC-06 | PASS (+ new engine-level precedence test) |
| AC-07 | PASS (after the new test `post_request_read_only.rs`: the old AC-07.e test let a mutation through) |
| AC-08 | PASS (+ new engine-level `/big` test) |
| AC-09 | PASS |
| AC-10 | PASS |
| AC-11 | PASS |
| AC-12 | PASS (+ new engine-level object-form test) |
| AC-13 | PASS |
| AC-16 | PASS |
| AC-17 (engine/history: .a .b .c .e) | PASS |
| AC-18 (engine: .a .b) | PASS (+ new engine-level 500-line test) |
| AC-29 | PASS |

Product code: unchanged. Every mutation ran on a clean file and was reverted with `git checkout -- <file>`; `git status --short` then showed the file clean (all 31 mutations: `clean: True`).

## New test files (untracked in the worktree, not committed)

- `crates/script/tests/host_wait.rs`: AC-05.e. A 1.5 s host wait followed by ~200 ms of JS stays under a 1000 ms deadline. Control: ~1200 ms of JS after the same wait times out.
- `crates/script/tests/post_request_read_only.rs`: AC-07.e. In post-response, edits to `pm.request` (url, `url.update`, method, `body.raw`, `headers.add`) are ignored. This holds for the script that makes them and for a later script in the chain. Control: the same edits apply in pre-request.
- `crates/engine/tests/scripts_pipeline_edges.rs` (real engine send, fixture server). It covers:
  - AC-06.b: `pm.variables.get` precedence over the scopes the engine builds (folder > collection, env > folder, `--var` > env, local set > all).
  - AC-08.h: `GET /big` gives `text().length` = 8388608 plus 1 `script.body_truncated`.
  - AC-12.d: `pm.sendRequest({url: "{{baseUrl}}/echo?s=1", method: "POST", header, body: {mode: raw}})` reaches the server with that method, header and body, and `{{baseUrl}}` is resolved.
  - AC-18.a/b: 600 logs leave 500 in the result and in the console entry, plus `script.logs_truncated`.

All three files pass `rustfmt --check` (edition 2024) and `cargo clippy … -- -D warnings`.

## Commands run (all green on HEAD + new tests)

- `cargo test -p sendrook-script --test limits --test pm_api --test expect --test host_wait --test post_request_read_only` gives limits 6/6, pm_api 17/17, expect 2/2, host_wait 2/2, post_request_read_only 2/2.
- `cargo test -p sendrook-engine --test scripts_pipeline --test scripts_vars --test history_scripts --test scripts_errors --test scripts_send_request --test scripts_chain --test scripts_same_send --test history_api --test scripts_pipeline_edges` gives 9/9, 12/12, 7/7, 10/10, 7/7, 5/5, 4/4, 41/41, 4/4.
- `cargo test -p sendrook-app --test trust_ipc --test contract --test bindings` gives trust_ipc 8/8, contract 36/36, bindings 1/1.
- Timing robustness: six parallel copies each of `limits`, `host_wait` and `scripts_send_request ac12_f` all passed (bounds: ≥300 ms/<3 s, <2 s after the flag, 200 ms JS vs a 1000 ms limit, <1500 ms vs a 1.5 s server delay).

## Per AC

### AC-05 — limits and sandbox · PASS
Clauses → tests (`crates/script/tests/`):
- .a `limits.rs::ac05_a_loop_times_out_not_before_the_limit` (code `script.timeout`, ≥300 ms, <3 s)
- .b `limits.rs::ac05_b_hog_hits_the_memory_limit_and_the_next_job_runs`
- .c `limits.rs::ac05_c_cancel_mid_run_stops_within_two_seconds`
- .d `limits.rs::ac05_d_system_apis_are_absent`
- .e `pm_api.rs::ac05_e_host_wait_is_not_counted_toward_the_deadline` + NEW `host_wait.rs::ac05_e_host_wait_is_left_out_when_js_runs_after_the_call` (+ control)
- .f `limits.rs::ac05_f_default_limits_are_five_seconds_and_64_mib`
- .g `limits.rs::ac05_g_infinite_recursion_is_a_script_error_and_the_next_job_runs`

Output: limits `6 passed`, pm_api `17 passed`, host_wait `2 passed`.

Mutations:
- `crates/script/src/runtime.rs:74`: `Clock::expired` compared against `limit / 2`, so the timeout came early. `ac05_a` FAILED ✓
- `crates/script/src/runtime.rs:241`: the out-of-memory code was changed to `script.error`. `ac05_b` FAILED ✓
- `crates/script/src/runtime.rs:125`: the interrupt handler ignores `cancelled()`. `ac05_c` FAILED ✓ (the run timed out at the 60 s limit instead)
- `crates/script/src/prelude.js:6`: added `globalThis.require`. `ac05_d` FAILED ✓
- `crates/script/src/pm.rs:165,169`: removed `clock.pause()`/`clock.resume()` around `Host::send_request`, so the host wait counts toward the deadline.
  - The existing `pm_api` test still passed (17 passed). It runs no JS after the call, so the interrupt handler never fires again.
  - The NEW `host_wait::ac05_e_host_wait_is_left_out_when_js_runs_after_the_call` FAILED ✓ (`script.timeout` "Script ran longer than 1000 ms").

### AC-06 — variable API · PASS
- .a `pm_api.rs::ac06_a_environment_set_is_seen_by_variables_get`
- .b `pm_api.rs::ac06_b_variables_get_follows_precedence` (ScriptJob level) + NEW `scripts_pipeline_edges.rs::ac06_b_variables_get_follows_the_scope_order_of_a_send` (engine `script_vars` → logs `f l`, `e l`, `o l`)
- .c `ac06_c_set_is_seen_by_a_later_script_and_unset_clears`
- .d `ac06_d_collection_and_global_scopes`
- .e `ac06_e_variables_set_coerces_to_string`
- .f `ac06_f_info_describes_the_run`
- .g `ac06_g_unknown_environment_variable_is_undefined`

Output: pm_api `17 passed`, scripts_pipeline_edges `4 passed`.

Mutations:
- `crates/script/src/prelude.js:52`: removed `if (local.has(key)) return local.get(key);`. `ac06_b_variables_get_follows_precedence` and `ac06_e` FAILED ✓
- `crates/script/src/prelude.js:28`: removed `value = String(value);`. `ac06_e` FAILED ✓
- `crates/engine/src/vars.rs:585`: dropped `&scopes.overrides` from `resolved`. The NEW `ac06_b_variables_get_follows_the_scope_order_of_a_send` FAILED ✓ (`pm_api` cannot see this layer)

### AC-07 — `pm.request` edits · PASS
- .a `crates/engine/tests/scripts_pipeline.rs::pre_scripts_shape_the_wire_and_the_server_request` (`x-trace: t-1`, `page=2`, wire + server)
- .b `scripts_pipeline.rs::script_changes_url_method_and_raw_body`
- .c `scripts_pipeline.rs::headers_upsert_remove_and_interpolated_add`
- .d `scripts_pipeline.rs::saved_file_and_tab_draft_unchanged_by_a_send` (file bytes + tab draft equal)
- .e `pm_support/api_http.rs::ac07_e_request_is_read_only_after_the_response` + NEW `post_request_read_only.rs::ac07_e_post_response_edits_are_ignored_by_every_script` (+ pre control)

Output: scripts_pipeline `9 passed`, post_request_read_only `2 passed`.

Mutations:
- `crates/engine/src/scripts.rs:97`: removed `request.headers = after.headers;`. `pre_scripts_shape_the_wire_and_the_server_request`, `headers_upsert_remove_and_interpolated_add` and `saved_file_and_tab_draft_unchanged_by_a_send` FAILED ✓
- `crates/script/src/runtime.rs:156`: removed the `phase != PreRequest → Ok(None)` guard. `ac07_e_request_is_read_only_after_the_response` FAILED ✓
- `crates/script/src/prelude.js:6`: `editable = true`, so post-response edits are applied inside the job.
  - The existing `pm_api` test still passed (17 passed). It only checks `outcome.request`.
  - The NEW `ac07_e_post_response_edits_are_ignored_by_every_script` FAILED ✓

### AC-08 — `pm.response`, `pm.test`, `pm.expect` · PASS
- .a `api_http.rs::ac08_a_response_fields`
- .b `ac08_b_json_on_a_non_json_body_fails_the_test`
- .c `ac08_c_f_missing_records_one_pass_and_one_status_failure`
- .d `expect.rs::ac08_d_e_every_assertion_passes_and_fails_with_its_message`. Every assertion in the contract table has an ok case and a fail case: equal/eq/equals, eql, a/an, include/contain/includes/contains, property(±value), above/gt, below/lt, least/gte, most/lte, lengthOf, match, oneOf, ok, true, false, null, undefined, empty, exist, plus chain words.
- .e the same test, with the `not …` cases
- .f `ac08_c_f_…` (source Script, owner, elapsed_us > 0)
- .g `ac08_g_header_and_ok_assertions`
- .h `ac08_h_body_over_8_mib_is_cut_with_a_warning` (fake host) + NEW `scripts_pipeline_edges.rs::ac08_h_a_9_mib_body_is_cut_to_8_mib_with_a_warning` (real `/big`)
- expect failing outside `pm.test`: `expect.rs::a_failing_expect_outside_a_test_is_a_script_error`

Output: pm_api `17 passed`, expect `2 passed`.

Mutations:
- `crates/script/src/prelude.js:140`: changed the status failure message. `ac08_c_f_missing_records_one_pass_and_one_status_failure` FAILED ✓
- `crates/script/src/expect.js:75`: `.not` no longer flips. `ac08_d_e_every_assertion_passes_and_fails_with_its_message` FAILED ✓
- `crates/script/src/pm.rs:17`: `BODY_LIMIT` set to 9 MiB. `ac08_h_body_over_8_mib_is_cut_with_a_warning` FAILED ✓
- `crates/engine/src/send.rs:574`: the engine read only a 1024-byte head for post scripts. The NEW `ac08_h_a_9_mib_body_is_cut_to_8_mib_with_a_warning` FAILED ✓

### AC-09 — pipeline order, tests, logs · PASS
- .a/.b `scripts_pipeline.rs::scripts_run_from_collection_to_request_sharing_locals`
- .c `echo_user_tests_in_run_order` (owners checked too)
- .d `crates/script/tests/runtime.rs::ac09_d_console_levels_and_argument_formatting` + `ac09_d_a_value_json_cannot_encode_logs_as_string`; engine text `lastUser = "Sendrook"` in `console_entry_holds_the_redacted_script_log` / `history_scripts.rs::ac17_a_history_get_has_tests_and_logs`
- .e `history_scripts.rs::ac09_e_history_entry_is_written_after_the_post_scripts`
- .f `scripts_vars.rs::ac09_f_second_send_sees_the_collection_counter`
- .g `scripts_pipeline.rs::request_without_scripts_runs_no_job`. The test uses an observable form: under starved 1 KiB limits a scripted control fails, while `Ping` still returns 200 with no tests, logs or warnings.
- .h `gui_and_execute_agree_on_wire_tests_and_logs`

Output: scripts_pipeline `9 passed`, scripts_vars `12 passed`, history_scripts `7 passed`.

Mutations:
- `crates/engine/src/scripts.rs:36,40`: the collection blocks are pushed after the request. `echo_user_tests_in_run_order`, `scripts_run_from_collection_to_request_sharing_locals` and 2 more FAILED ✓
- `crates/engine/src/send.rs:357,864`: no-script requests now get blocks, and the pre-request job runs even when empty. `request_without_scripts_runs_no_job` FAILED ✓
- `crates/engine/src/send.rs:357` alone (the filter removed) is an equivalent mutant: the empty-block early return still starts no job, so all 9 tests passed, as expected.

### AC-10 — where writes go · PASS
- .a `scripts_vars.rs::ac10_a_environment_write_lands_in_local_yaml_only`
- .b `ac10_b_new_environment_key_reaches_the_next_send`
- .c `ac10_c_secret_row_goes_to_the_secret_store`
- .d `ac10_d_unset_drops_the_machine_value`
- .e `ac10_e_no_environment_writes_nothing_and_warns`
- .f `ac10_f_collection_variables_live_for_the_session` (including a reopen giving `t-1`)
- .g `ac10_g_globals_live_for_the_session`
- .h `ac10_h_local_variables_end_with_the_send`
- .i `ac10_i_one_revision_and_one_event_for_a_phase_with_writes` + `ac10_i_pre_and_post_writes_bump_once_per_phase`

Output: `12 passed`.

Mutations:
- `crates/engine/src/scripts.rs:336`: removed `write_local`. `ac10_a`, `ac10_b`, `ac10_d` and `ac27_b` FAILED ✓
- `crates/engine/src/scripts.rs:309`: secret rows no longer partitioned to the secret store. `ac10_c` FAILED ✓
- `crates/engine/src/scripts.rs:343`: `vars_revision += 2`. Both `ac10_i` tests FAILED ✓

### AC-11 — script errors · PASS
- .a `scripts_errors.rs::pre_request_error_carries_phase_line_message_location`
- .b `failed_pre_request_sends_nothing_and_fails_the_console_entry`
- .c `post_response_error_keeps_response_and_earlier_tests`
- .d `pre_request_limits_report_their_limit` (limit_ms 300, limit_mb 64, en/vi render)
- .e `post_response_timeout_keeps_the_response`
- .f `secrets_masked_in_tests_errors_and_messages` (ExecutionResult, console, ResponseView, EngineError args)

Output: `10 passed`.

Mutations:
- `crates/engine/src/scripts.rs:149`: dropped the `line` arg. `pre_request_error_carries_phase_line_message_location` FAILED ✓
- `crates/engine/src/scripts.rs:188`: the error message is no longer scrubbed. `secrets_masked_in_tests_errors_and_messages` FAILED ✓

### AC-12 — `pm.sendRequest` · PASS
- .a `scripts_send_request.rs::ac12_a_fetcher_sends_object_and_string_forms_first` + `ac12_a_callback_response_has_status_headers_body_and_time`
- .b `ac12_b_cookie_from_a_script_request_lands_in_the_jar`
- .c `ac12_c_script_requests_get_console_entries_but_no_history_or_scripts` + `ac12_c_a_saved_request_hit_by_send_request_runs_none_of_its_scripts`
- .d `pm_api.rs` `api_http::ac12_d_send_request_takes_the_postman_object_and_calls_back_first` (fake host) + NEW `scripts_pipeline_edges.rs::ac12_d_send_request_object_form_reaches_the_server` (real server)
- .e `ac12_e_unreachable_url_reaches_the_callback_as_an_error`
- .f `ac12_f_cancelling_the_parent_stops_the_script_request_too`

Output: scripts_send_request `7 passed`.

Mutations:
- `crates/engine/src/scripts.rs:241`: the child send gets a fresh token instead of the parent's cancel. `ac12_f` FAILED ✓
- `crates/engine/src/send.rs:690`: `body_raw: None` for script sends. The NEW `ac12_d_send_request_object_form_reaches_the_server` FAILED ✓ (the old script-level test cannot see this)

### AC-13 — dependencies · PASS
- .a `scripts_chain.rs::dependency_tests_stay_out_of_the_parent_result`
- .b `dependency_logs_go_to_its_own_console_entry`
- .c `dependency_pre_request_error_passes_through_unwrapped`
- .d `cached_dependency_is_neither_sent_nor_run_again`

Output: `5 passed`.

Mutation:
- `crates/engine/src/send.rs:315`: removed `EngineError::Script` from the pass-through set, so the error gets wrapped as `template.chain_failed`. `dependency_pre_request_error_passes_through_unwrapped` FAILED ✓

### AC-16 — IPC · PASS
`app/src-tauri/tests/trust_ipc.rs`:
- .a `registered_bound_permitted` (collect_commands!, build.rs, contract.rs, capability)
- .b `trust_set_and_get_with_census` + `trust_roots_by_path`
- .c `untrusted_send_is_coded_error_with_census_detail` (code, message, detail, no `response://` event, 0 hits)
- .d `trusted_send_event_has_tests_and_logs`
- .e `item_scripts_set_writes_and_config_set_keeps_scripts` (file written, revision raised, stale gives `vars.stale_revision`, `item_config_set` keeps scripts)
- .f `bindings_carry_script_and_trust_types` + `bindings.rs::generated_bindings_equal_committed_file`
- .g `no_fs_or_shell_permission`

Per-window permissions are pinned by `contract.rs::the_settings_and_workspaces_windows_have_only_the_commands_they_use` and `ac16_a_*`.

Output: trust_ipc `8 passed`, contract `36 passed`, bindings `1 passed`.

Mutation:
- `app/src-tauri/src/commands/request.rs:190`: `UntrustedScripts::Ask` changed to `Skip`. `untrusted_send_is_coded_error_with_census_detail` FAILED ✓ ("must ask: Null")

### AC-17 (engine/history part) · PASS
`crates/engine/tests/history_scripts.rs`:
- .a `ac17_a_history_get_has_tests_and_logs` + `ac17_a_history_view_restores_tests_and_logs`
- .b `ac17_b_old_database_opens_with_empty_tests_and_typed_scripts` + `ac17_b_old_database_records_new_tests_after_opening`
- .c `ac17_c_logged_secret_is_stored_masked`
- .e `ac17_e_secret_in_test_name_and_error_is_stored_masked` (the DB bytes do not contain `s3cret`)

Clause .d (tab `Tests 3/3`) is UI and outside this scope.

Output: history_scripts `7 passed`, history_api `41 passed`.

Mutations:
- `crates/engine/src/send.rs:626`: history records `tests: Vec::new()`. `ac09_e`, `ac17_a` (×2), `ac17_b_old_database_records_new_tests_after_opening` and `ac17_e` FAILED ✓
- `crates/engine/src/scripts.rs:179`: test names are no longer scrubbed. `ac17_e_secret_in_test_name_and_error_is_stored_masked` FAILED ✓

### AC-18 (engine part: .a, .b) · PASS
- .a `scripts_pipeline.rs::console_entry_holds_the_redacted_script_log` (1 line `lastUser = "Sendrook"`, and `tok ***`)
- .b `crates/script/tests/runtime.rs::ac18_b_more_than_500_lines_keeps_500_and_warns` + `ac18_b_a_long_line_is_cut_to_4_kib` + NEW `scripts_pipeline_edges.rs::ac18_b_more_than_500_log_lines_keep_500_in_the_result_and_console`
  - The AC's verify command (`scripts_pipeline`) had no .b test until now.

Clauses .c–.g (segmented console UI) are outside this scope.

Output: scripts_pipeline `9 passed`, edges `4 passed`.

Mutation:
- `crates/engine/src/send.rs:591`: removed `console.scripts(entry_id, &out.logs)` in the post phase. `console_entry_holds_the_redacted_script_log` FAILED ✓

### AC-29 — pre-request writes in the same send · PASS
`crates/engine/tests/scripts_same_send.rs`:
- .a `ac29_a_pre_request_writes_resolve_in_the_same_send`
- .b `ac29_b_secret_changed_before_the_send_is_used_and_masked` (server `s3-new`, store `s3-new`, Sent keeps the wire value, history and console `***`)
- .c `ac29_c_strict_checks_after_the_pre_request_scripts`
- .d `ac29_d_failed_pre_request_applies_no_write`

Output: `4 passed`.

Mutation:
- `crates/engine/src/send.rs:383`: scopes are no longer refreshed after pre-request writes (`filter(|r| r.wrote && false)`). `ac29_a` and `ac29_b` FAILED ✓

## Findings worth noting (no product defect found)

1. The old AC-05.e test (`pm_api::ac05_e_…`) could not catch the host wait being counted toward the deadline. No JS ran after the call, so the interrupt never fired again. `host_wait.rs` closes this gap.
2. The old AC-07.e test checked only `outcome.request == None`. Making `pm.request` editable in post-response went unnoticed, even though a later script in the same job would read the changed values. `post_request_read_only.rs` closes this gap.
3. Some clauses were measured only at the script-crate level with a fake host: AC-06.b (engine `resolved`), AC-08.h (engine head read), AC-12.d (spec → wire), AC-18.b (engine/console). Engine mutations in those spots went unseen until `scripts_pipeline_edges.rs` covered them.
4. The AC-09.g test asserts "no job" in an observable form (a starved-limits control). One mutation shape (removing the `!b.is_empty()` filter alone) is equivalent, because the empty-block early return still starts no job.
