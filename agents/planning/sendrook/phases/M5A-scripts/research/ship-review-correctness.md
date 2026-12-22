# M5A ship review: correctness

Scope: `git diff 4e56214^..9cef220`. Method: read the engine send pipeline (`crates/engine/src/{send,scripts,trust,vars,config,history,console,settings}.rs`), `crates/script/src/{runtime,pm,pool,console}.rs` + `prelude.js`, model `scripts.rs`, workspace v5 save/load, store migration, Tauri commands/windows, UI stores (`trust.ts`, `responses.ts`, console/history/viewer/workspaces components), CLI `send`. Two throwaway probes (deleted): a YAML round-trip probe through `sendrook_model::{to_yaml,from_yaml}` (11 edge cases incl. trailing blank lines, leading blank line, indented first line, trailing spaces, tab, CRLF, `"`/`\`, BOM, `# comment`: all byte-exact), and a `sendrook_script::run` probe for `pm.variables.get` after `pm.environment.unset`. No repo files edited, no cargo test suite run (quality gate AC-28 is the main agent's).

## Findings

### F1 - P1 - AC-23.c, AC-23.d (also AC-16 "capability ... Workspaces")
Trust buttons in Workspace Settings never reach the open workspace.
- `app/ui/src/lib/components/workspaces/WorkspaceDetail.svelte:63-75` calls `workspace_trust_set({decision})` / `workspace_trust_get()` from the **workspaces** window.
- `app/src-tauri/src/commands/trust.rs:12-28` resolves the engine with `engine(&window)`; the workspaces window is bound to `state.idle` (`app/src-tauri/src/windows.rs:812-818`, `open_single`), the engine with no session, so `set_workspace_trust`/`workspace_trust` fail with `engine.no_workspace` (`crates/engine/src/lib.rs:512-515`). `Trust...` shows an error toast instead of the Alert; `Revoke Trust` errors out.
- Not caught: `app/src-tauri/tests/trust_ipc.rs` and `acceptance_m5a/main.rs` call the commands only from `h.main`; UI tests (`app/ui/tests/acceptance/m5a/helpers.ts:239`, `workspaces` component tests) mock IPC.
- Fix: resolve the engine of the workspace the row describes. Either give `workspace_trust_get/set` an optional `path`, which the workspaces window passes and the command looks up in `state.registry` (the open workspace's engine), or have the workspaces window ask the main window bound to that path. Add an IPC test that opens the workspaces window (`window_open_workspaces`) and calls `workspace_trust_set` from it.

### F2 - P2 - AC-23.e
Trust marks don't refresh after a trust change in the real app.
- Switcher, Welcome and WorkspacesWindow re-query `workspace_trust_roots` only when `$settings.trusted_workspaces` changes (`WorkspaceSwitcher.svelte:40`, `Welcome.svelte:30`, `WorkspacesWindow.svelte:40`). That store changes only on `settings_get` or the `settings://changed` event, which only `settings_set` emits (`app/src-tauri/src/commands/settings.rs:60`).
- `workspace_trust_set` (`commands/trust.rs:20-28`) and `import_commit`'s untrust (`crates/engine/src/import.rs` `self.untrust`) write `trusted_workspaces` through `edit_recent` without emitting anything. The ` · not trusted` suffix and Trusted/Not trusted therefore stay stale until something else saves settings.
- Not caught: the UI tests make their mock `workspace_trust_set` emit `settings://changed` (`tests/acceptance/m5a/helpers.ts:226-257`, `components/workspace/trust-status.test.ts:83-90`), which is behaviour the backend doesn't have.
- Fix: after `set_workspace_trust` (and after an `import_commit` that drops trust), emit `settings://changed` with the engine's current `SettingsSnapshot` from the Tauri command, the same way `settings_set` does. Pin it in `trust_ipc.rs` with a listener on `settings://changed`.

### F3 - P3 - AC-06
`pm.variables.get` returns the stale pre-job value after a scope `unset`.
- `crates/script/src/prelude.js:50-61` `resolve()` skips a touched scope whose value is `undefined` and falls back to `data.vars.resolved`.
- Probe: env `x=env1`, collection `x=coll1`, resolved `x=env1`. After `pm.environment.unset("x")`, `pm.environment.get("x")` is `undefined` but `pm.variables.get("x")` is still `env1`. Postman (and the AC-06 rule "a layer's write is visible to the next `get`") gives `coll1`.
- `ac06_c` only checks `pm.environment.get` after the unset.
- Fix: when the scope that gave the starting value (`resolved === s.initial[key]`) is unset, continue to the lower scopes' current values (`collection.get`, `globals.get`) instead of returning `resolved`. Add an assertion to `ac06_c`.

No other defects found in the areas asked about. These were checked and look correct:
- Pipeline order: collection->folder->request pre, then interpolate, auth, cookies, send, post. History is written after post (`ac09_e`).
- Pre-request writes are applied before `scopes`/`secret_fills` are re-read, and strict runs after pre (D79).
- Chained dependencies run their own scripts, are trust-checked before any network, and keep their tests out of the parent.
- Cancel during scripts and during `pm.sendRequest` (`ac12_f`). The deadline clock pauses while the host waits (`ac05_e`).
- Variable writes: env -> `local.yaml` only; secret rows -> `SecretStore`; `no_environment` warns and writes nothing; one `vars_revision` bump and one event per phase with writes; collection/global overlays last for the session; a failed pre applies no writes (`ac29_d`).
- Format v5 is lazy and v6 opens read-only. Unchanged files keep their bytes (`0ba5809`).
- History `user_version` 2 migration (ALTER ... DEFAULT '[]'); old rows read empty, old event-array `request.scripts` read typed.
- en/vi codes (`i18n_codes`, `ac24_*`).
- IPC/bindings types (`bindings.rs`, `ac16_f`).
- `sendWithTrust` resends once and throws on a second refusal; `responses.send` rethrows `workspace.trust_required` without marking the tab failed.
- CLI: `Skip` policy, exit 0 on failed tests, settings under `SENDROOK_DATA_DIR` (`ac_15_h_init_keeps_settings_in_the_data_dir`).

## AC verdicts

"Code" = whether the code satisfies the AC. "Test" = whether a test really measures it.

| AC | Code | Test that measures it | Note |
|---|---|---|---|
| AC-01 | yes | `crates/model/tests/scripts_types.rs` ac01_b; `crates/workspace/tests/scripts_store.rs` literal_block_per_line, empty_blocks_not_written, round_trip_exact, container_scripts, format_version_lazy, newer_format_read_only; engine `acceptance_m5a` ac01_a-f | probe confirmed byte-exact on edge cases |
| AC-02 | yes | `scripts_store.rs` AC-02.a-g; `scripts_types.rs` ac02_*; acceptance ac02_a-g | |
| AC-03 | yes | `crates/import/tests/postman_scripts.rs` ac_03_a-h; acceptance ac03_d | |
| AC-04 | yes | `crates/script/tests/runtime.rs` ac04_c/d; `crates/engine/tests/layering.rs:500` (+ `cargo deny`) | |
| AC-05 | yes | `crates/script/tests/limits.rs` ac05_a-d,f,g; `pm_api.rs` ac05_e | |
| AC-06 | partly | `crates/script/tests/pm_api.rs` ac06_a-g; `script/tests/acceptance_m5a/pm.rs` | F3: no test for `pm.variables.get` after an unset |
| AC-07 | yes | `crates/engine/tests/scripts_pipeline.rs` (url/method/body, headers, saved file + draft unchanged); acceptance ac07_a-e | |
| AC-08 | yes | `script/tests/acceptance_m5a/pm.rs` ac08_a-c,f,g,h; `script/tests/expect.rs` ac08_d_e | |
| AC-09 | yes | `scripts_pipeline.rs` (run order, shared locals, GUI==execute); `scripts_vars.rs` ac09_f; `history_scripts.rs` ac09_e; acceptance ac09_a-h | |
| AC-10 | yes | `crates/engine/tests/scripts_vars.rs` ac10_a-i | |
| AC-11 | yes | `crates/engine/tests/scripts_errors.rs`; acceptance ac11_a-f | |
| AC-12 | yes | `crates/engine/tests/scripts_send_request.rs` ac12_a-f | |
| AC-13 | yes | `crates/engine/tests/scripts_chain.rs`; acceptance ac13_a-d | |
| AC-14 | yes | `crates/engine/tests/trust.rs` ac_14_a-h | |
| AC-15 | yes | `scripts_errors.rs` ask/dependency/deny/skip/no-scripts; `trust.rs` ac_15_f; `crates/cli/tests/send_scripts.rs` ac_15_g/h | |
| AC-16 | partly | `app/src-tauri/tests/trust_ipc.rs`; `acceptance_m5a/main.rs` ac16_a-g; `contract`, `bindings` | registration/capability are fine, but the commands fail from the Workspaces window they are granted to (F1); untested from that window |
| AC-17 | yes | `crates/engine/tests/history_scripts.rs` ac17_a,b,c,e; UI `history-tests.test.ts` | |
| AC-18 | yes | `scripts_pipeline.rs` console_entry_holds_the_redacted_script_log; `script/tests/runtime.rs` ac18_b; `engine/tests/console_scripts.rs`; UI `console-scripts.test.ts` | |
| AC-19 | yes | UI `editor/request-tabs.test.ts`, `scripts/scripts-panel.test.ts`, `src/lib/cm` | |
| AC-20 | yes | `crates/engine/tests/item_scripts.rs` ac_20_e; UI `config/config-scripts.test.ts`; `trust_ipc.rs` item_scripts_set | |
| AC-21 | yes | UI `viewer/tests-panel.test.ts` | |
| AC-22 | yes | UI `trust/trust-alert.test.ts`, `src/app-trust.test.ts`, `tests/acceptance/m5a/trust.test.ts` | |
| AC-23 | **no (c, d, e in the real app)** | `trust.rs` ac_23_f (engine roots); UI workspace/workspaces tests with mocked IPC | F1 (c/d), F2 (e): the mocks emit an event and accept calls that the backend rejects or never emits |
| AC-24 | yes | `crates/engine/tests/i18n_codes.rs` ac24_a*; acceptance ac24_a/b; `cli/tests/send_scripts.rs` ac_24_b | |
| AC-25 | yes (evidence) | `evidence/fidelity/REPORT.md`: scripts-tests-light 99.08/0.977 PASS, workspace-trust-light 98.12/0.955 PASS; `screens.json` has 0 `phase: "M5"` masks, 1 `M5C` | not re-run here |
| AC-26 | yes (evidence) | `evidence/responsive/REPORT.md`: 6 captures, 0 findings, src_hash recorded | not re-run here |
| AC-27 | yes (engine) | `crates/engine/tests/acceptance_m5a/import.rs` ac27 (trust_required -> Trust -> `seen`; Deny -> skipped, no `seen`) | the "real app Alert -> Tests 1/1" part is only measured with mocked IPC (UI acceptance) |
| AC-28 | n/a | gate commands of TZ | not run in this review |
| AC-29 | yes | `crates/engine/tests/scripts_same_send.rs` ac29_a-d | |

ACs the code does NOT fully satisfy: **AC-23** (c, d, e - F1, F2) and AC-16 for the Workspaces window (F1). AC-06 has the edge defect in F3.
ACs that no test truly measures end to end: AC-23.c/d/e (backend path untested, UI tests mock behaviour the backend lacks); AC-16 from the Workspaces window; AC-27's "on the real app" clause (mocked IPC only).
