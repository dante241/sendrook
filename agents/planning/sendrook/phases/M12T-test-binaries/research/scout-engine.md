# Scout: engine test targets (M12T)

I couldn't write the output file `agents/planning/sendrook/phases/M12T-test-binaries/research/scout-engine.md`. This session is read-only and has no write tool and no shell. So the full findings are below, and the planner needs to save them to that path.

I also couldn't count tests per target: that needs a shell (`rg -c '#\[(tokio::)?test'`). The planner should get the before and after totals with `cargo test -p sendrook-engine --all-features -- --list`.

# Engine test targets — research (M12T)

## 1. Targets (80 = 70 files + 10 directories with `main.rs`)

- **Top-level files (70 binaries), `crates/engine/tests/*.rs`:**
  - layering, i18n_codes, leaks, data_dir
  - history_record, history_api, history_limits, history_scripts
  - ops, workspaces, window_local, watch, snapshots, settings, settings_revision, sessions
  - send_m1, secrets, secrets_send, response_store, response_files, response_history_id
  - perf_response, perf_load, perf_transform, transform
  - path_outside, execute, examples, docs, console, console_scripts
  - body_diff_headers, async_open, acceptance_extra, network, trash, trash_history
  - env_extras, env_config, cookies, auth, oauth2, app_prefs, app_identifier
  - import, import_batch, import_batch_commit, import_batch_walk, import_walk_hardening
  - export, export_auth, export_collection, export_collection_m4c, export_collection_ship
  - codes_m4c, trust, item_scripts, vars_send, ship_m4, chain, headers
  - scripts_pipeline, scripts_pipeline_edges, scripts_secrets, scripts_send_request, scripts_vars, scripts_same_send, scripts_errors, scripts_chain
- **Directory binaries (10):**
  - `runner/main.rs`: about 100 `mod`s.
  - `assertions/main.rs`: 6 `mod`s.
  - `acceptance_m1`, `acceptance_m3b`, `acceptance_m4r`: these have `required-features = ["acceptance"]` in `crates/engine/Cargo.toml:73-86`.
  - `acceptance_m3`, `acceptance_m4`, `acceptance_m4b`, `acceptance_m4c`, `acceptance_m5a`: these have **only** `#![cfg(feature = "acceptance")]` at `main.rs:1` and no `[[test]]` entry. Without the feature they still compile and link as empty binaries, which is wasted work.
- **No** `harness = false`, `fn main`, `extern crate`, `#[macro_export]`, `#[macro_use]` or `$crate` anywhere in the tests.
- **Support folders that are not targets** (all included through `#[path]` or a plain `mod`):

| Folder | Included from |
|---|---|
| `layering/` (+ `moved/`) | `layering.rs:8-29`, `layering/moved.rs:3-21` |
| `i18n_codes/` | `i18n_codes.rs:1161-1171` |
| `codes_m4c/` | `codes_m4c.rs:13-24` |
| `ops/` | `ops.rs:16-17` |
| `history_limits_support/` | `history_limits.rs:5-6` |
| `import_batch_support/` | `import_batch*.rs`, `import_walk_hardening.rs:23-25` |
| `trust_support/` | `trust.rs:8`, `item_scripts.rs:5` |
| `watch_support/` | `watch.rs:18` |
| `scripts_support/` | `console_scripts.rs:10`, `scripts_chain/errors/pipeline.rs` |
| `scripts_vars_support/` | `scripts_vars/pipeline_edges/same_send/send_request.rs` |
| `history_scripts_support/` | `history_scripts.rs:15`, `scripts_secrets.rs:5` |
| `export_collection_m4c_support/` | `export_collection_m4c.rs:19` |
| `fixtures/`, `proptest-regressions/` | data only |

- **Shared helpers included many times through `#[path]`:**
  - `acceptance_m3/common.rs` is included by about 10 top-level files (`app_prefs.rs:5`, `auth.rs:8`, `chain.rs:7`, `leaks.rs:6` and others) and by `acceptance_m3b/common.rs:9`.
  - `acceptance_m3b/common.rs` is included by about 10 top-level files, by `acceptance_m4/common.rs:7`, `acceptance_m4c/common.rs:7`, `acceptance_m5a/support.rs:11`, and by the `*_support/mod.rs` files.
  - `assertions/support.rs:8` includes `../acceptance_m5a/support.rs`.
  - `acceptance_m4c/common.rs:11` and `import_batch_support/mod.rs:11` include `../../../import/tests/acceptance_m4c/drop.rs`, a file in another crate.

## 2. What breaks when a file becomes a module

- **Inner attributes are not a problem.** Only `#![allow(...)]`, `#![cfg(feature="acceptance")]` and `#![cfg(unix)]` (`import_walk_hardening.rs:20`) are used. All are valid on a module. There is no `#![recursion_limit]` or other crate-only attribute.
- **Paths are safe as long as files stay where they are.**
  - A `#[path]` on a `mod x;` is resolved from the directory of the file that contains it, so none of them break.
  - A file loaded through `#[path]` is treated by rustc like a `mod.rs`, so its plain `mod x;` children are looked up next to it. Examples: `console_scripts.rs:10` `mod scripts_support;`, `trust.rs:8`, `history_limits.rs:6`.
  - Recommendation: **don't move any file**. Add a new aggregator, e.g. `tests/it/main.rs` containing `#[path = "../auth.rs"] mod auth;` and so on, and likewise `#[path = "../runner/main.rs"] mod runner;`.
  - If files are moved instead, every plain `mod` and `#[path]` must be fixed, plus `include_str!` (`auth.rs:43`, `history_record.rs:929`, `export_collection_m4c_support/mod.rs:32-38`) and the proptest regression file paths.
- **`crate::` assumptions (168 files)** break when a directory binary is nested:
  - runner: about 85 files, e.g. `use crate::support::…`, `crate::ai_support`, `crate::git_support`.
  - assertions: 5 files, `assertions/eval.rs:6` and others.
  - acceptance_m1 / m3 / m3b: `crate::common`, `crate::secrets` (`acceptance_m3b/network.rs:20`), `crate::engine` (`acceptance_m1/perf.rs:11`).
  - acceptance_m5a: 24 files, e.g. `crate::support`, `crate::m6a::support` (`m6b/support.rs:24`).
  - layering: `crate::cycles` in `layering/ratchet.rs:19`, `spawns.rs:148`, `statics.rs:75,107`.
  - `import_batch_support/hardening.rs:11`: `crate::import_batch_support`.
  - Fix with a mechanical per-directory rewrite `crate::` → `crate::<mod>::`. **Leave string literals alone**: the fixtures in `layering/cycles.rs:461-487` and `moved/secret_ports.rs:32` contain `crate::` inside strings.
- **Duplicate names are not a problem.** A file next to a folder of the same name (`X.rs` + `X/`, as with layering, i18n_codes, codes_m4c, ops) is fine because the folders have no `mod.rs` and use explicit `#[path]`. Top-level file names are unique. `runner` and `assertions` both have a `support` module, so nest each under its old binary name.
- **The same helper gets compiled many times.** m3 and m3b `common.rs` would be compiled about 12× inside one `it` binary. That works but costs compile time. Deduplicating is optional and needs an edit to each file.
- **Source-text tests read test files at fixed paths**, so those files must not move:
  - `crates/engine/tests/layering.rs` is read by `acceptance_m3/layering.rs:89`, `acceptance_m3b/layering.rs:106` and `layering/moved/mock.rs:162`.
  - `tests/acceptance_m1/layering.rs` is read by `layering/m12c.rs:54`.
  - Files in other crates — `crates/model/tests/m2_model.rs` and `app/src-tauri/tests/acceptance_m2/contract.rs` — are read by `layering/moved/{ai,load,mock,platform,proto_mqtt,report}.rs`. **The model and app scouts must coordinate with this.**
  - The fixtures under `tests/acceptance_m5a/fixtures/history-v1.sqlite` are read by `acceptance_m5a/history.rs:73`, `m6b/store.rs:81,222` and `history_scripts_support/mod.rs:74`.

## 3. Things that only worked because each binary had its own process

- **`tempfile::env::override_temp_dir` (BLOCKER).**
  - It is called in `history_record.rs:39` and `response_files.rs:20`. It can be set only once per process, so the second call's `.unwrap()` panics if both files share a binary.
  - It also redirects the temp files of every other test in the binary. `response_files.rs:27` counts `sendrook-*` files in that folder and `history_record.rs:1293` counts spilled files, so other tests' files would break those counts.
- **Tests that scan the system temp folder for new files** would see sibling tests' spill files:
  - `response_store.rs:210` (its `SERIAL` lock at line 189 only covers that file)
  - `snapshots.rs:205`
  - `acceptance_m1/engine.rs:926` (exact size 12_582_919, low risk)
- **Counting worker processes.** `transform.rs:338-377` counts the processes this test process has spawned with `--sendrook-transform-worker`, using `ps`. `perf_transform.rs:90` also spawns those workers. If no worker path is set, the engine falls back to `current_exe()` (`crates/engine/src/transform.rs:385-389`). So transform and perf_transform must share one lock or live in separate binaries.
- **Timing and memory:**
  - perf_response, perf_load and perf_transform measure time; budgets are checked in release builds only unless `SENDROOK_PERF_BUDGET_MS` is set.
  - perf_transform holds two 50 MB statics in a `OnceLock` (`perf_transform.rs:40-41`), and response_store and perf_response also build 50 MB bodies. Peak memory would rise when these run alongside other tests.
  - About 30 acceptance tests assert deadlines with `elapsed() <`. Examples: `acceptance_m1/engine.rs:723`, `m5a/m10/git_lib.rs:481,551`, `m7a/session_ws.rs:204`. They are already in multi-module binaries, so the risk is low.
- **`std::env::set_var` (2 places, both in acceptance_m5a):**
  - `m10/git_lib.rs:427` sets `SSH_ASKPASS` inside a `Once`.
  - `m7b/mcp_stdio.rs:59` sets `SECRET_FROM_PARENT` inside a `Once`.
  - Either change affects every test in the binary. This is acceptable as-is.
  - Related: `vars_send.rs:711,869` and `acceptance_m3/sources.rs:108` assert that `API_KEY` is unset. Nobody sets it.
- **The test binary re-runs itself:** `runner/git_init.rs:210-216` calls `current_exe()` with the filter `"git_init::init_ignores_inherited_variables_naming_another_repository" --exact`. If runner is nested, this filter must become `runner::git_init::…`. Otherwise the child process runs 0 tests and the test passes without checking anything.
- **Tests that spawn cargo** — `metadata`, `tree` and `deny`:
  - `layering.rs:327,566,640-650`
  - `trash.rs:707`
  - `codes_m4c/m7a.rs:180`, `m7b.rs:161,266`
  - `layering/m11b.rs:151`
  - `acceptance_{m1,m3,m3b,m4b,m4r}/layering.rs`
  - The i18n probe in `acceptance_m1/i18n.rs:283-297` runs `cargo run` with `CARGO_TARGET_DIR=target/acceptance-i18n-probe`.

  None of these depend on which binary they are in, so they keep working.
- **Things that work anywhere:**
  - `env!("CARGO_BIN_EXE_sendrook-transform-worker")` in `transform.rs:155` and `perf_transform.rs:90`.
  - `CARGO_MANIFEST_DIR` in 55 files.
- **None found:** tracing or log init, panic hooks, `process::exit`, `set_current_dir`, `thread_local!` state, file locks, fixed listening ports (all use `127.0.0.1:0`; the `:3000`/`:8080` hits are only strings).
- **Fixed temp file names:** `runner/git_support.rs:18` and `m5a/m10/support.rs:77` use fixed names, but only on Windows and the content is always empty. Harmless.

## 4. Proposed binaries (5 for engine, 1 spare)

| Binary | `required-features` | Contents (module = old binary or file name) |
|---|---|---|
| `runner` | — | Unchanged, keeps its 312 references. Fold in `assertions` as a nested `assertions::` with its `crate::` rewritten. |
| `it` | — | The 70 top-level files **minus** the layering and `spill` groups, each as `#[path = "../<f>.rs"] mod <f>;`. Test names become `<f>::<test>`. No collisions. |
| `layering` | — | Unchanged. It spawns cargo, has 108 references, and its file path is read by other tests. |
| `acceptance` | `acceptance` | `m1`, `m3`, `m3b`, `m4`, `m4b`, `m4c`, `m4r`, `m5a`, each as `#[path = "../acceptance_<x>/main.rs"] mod <x>;` with `crate::` rewritten to `crate::<x>::`. Names don't collide with m5a's existing `m5b…m12r`. Remove the three old `[[test]]` entries. |
| `spill` | — | response_store, response_files, history_record, snapshots, transform, perf_transform, perf_response, perf_load. Needs one shared `private_temp_dir()` (a single override) and one shared serial lock (merging transform's `worker_lock` and response_store's `SERIAL`), taken by the tests that scan temp or count workers. |

- **Alternative:** fold `runner` into `it` as `it::runner::…`. That gives 4 binaries but 312 references to update, plus the `crate::` rewrite in about 85 files and the `git_init` filter fix.
- **Updating references:**
  - `--test acceptance_m5a` → `--test acceptance m5a::`
  - `--test acceptance_m1` → `--test acceptance m1::` (same pattern for the other acceptance binaries)
  - `--test i18n_codes` → `--test it i18n_codes::`
- **Cleanup:** the `#![cfg(feature="acceptance")]` lines can stay as they are, or be dropped once `required-features` covers them.