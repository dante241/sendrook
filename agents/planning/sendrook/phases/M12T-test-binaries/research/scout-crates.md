# Scout: non-engine test targets (M12T)

I couldn't write `agents/planning/sendrook/phases/M12T-test-binaries/research/scout-crates.md`: this session has no write or shell tool, so the full report is below. For the same reason I didn't run `cargo metadata` or the `codegraph` CLI, and the test counts per crate are not measured. Everything else comes from grep/read of the repo and of the `tauri-codegen-2.7.4` source.

## Summary
- **Targets outside the engine: 125.** Every one is autodiscovered. There is no `harness = false`, no `fn main`, and no `#[macro_export]`.
- **`[[test]]` entries:** only cli `acceptance_m1`/`acceptance_m3b`, app `acceptance_m1`/`acceptance_m3b`, and auth `acceptance_m3b` have `required-features`. All other acceptance dirs (import ×3, script ×1, cli ×5, app ×8) rely only on `#![cfg(feature = "acceptance")]` at the top of their `main.rs`.
- **`env::set_var` / `remove_var`:** none in these crates. The two files the brief mentions are in the engine (`engine/tests/acceptance_m5a/m10/git_lib.rs:427`, `m7b/mcp_stdio.rs:59`).
- **`set_current_dir`:** none.
- **Proposed layout: 17 binaries** (it/acceptance pairs). Adding the engine's ≤6 gives ≤23, under the limit of 30.

## Per crate: targets → proposed binaries

| crate | now | layout | proposed |
|---|---|---|---|
| import | 29 = 26 files + dirs `acceptance_m4`, `acceptance_m4c`, `acceptance_m5a` (cfg-gated) | support dirs `common/`, `bruno_support/`, `har_support/`, `har_export_support/`, `openapi_export_support/`, `postman_scripts_support/`, `swagger2_support/`, `format/` | `it` + `acceptance` (add `required-features`) |
| app (src-tauri) | 22 = 12 files + `run_ipc` + `acceptance_m1`, `m1b`, `m2`, `m3`, `m3b`, `m4`, `m4b`, `m4c`, `m5a` | `windows_support/`, `trust_ipc_support/` | `it` + `acceptance` |
| cli | 19 = 11 files + `run_cli` + `acceptance_m1`, `m3`, `m3b`, `m4`, `m4b`, `m4c`, `m5a` | `interop_cli_m4c_support/`, `send_scripts_support/` | `it` + `acceptance`, must stay separate (port 4010, below) |
| http | 14 files | `common/`, `send_transport/`, `tls_info/` | `it` + `spill_cancel` (or 1 if every spilling test takes a shared lock) |
| workspace | 11 files | `common/`, `scripts_store_support/`, `secrets_auth/`, `acceptance_extra/` | `it` |
| model | 9 files | `m2_model/`, `m3_model/`, `scripts_types_support/` | `it` |
| script | 8 = 7 files + `acceptance_m5a` (cfg-gated) | `pm_support/`, `script_support/` | `it` + `acceptance` |
| auth | 7 = 6 files + `acceptance_m3b` (required-features) | `fixtures/` | `it` + `acceptance` |
| template | 3 | — | `it` |
| i18n | 2 | — | `it` |
| storage | 1 | — | `it` |

Optional cuts: make auth and script acceptance a `#[cfg(feature = "acceptance")] mod` inside `it` (saves 2). Split app `acceptance_m2` into its own binary (adds 1). Module names don't collide within any crate.

## Things that break when a binary becomes a module
1. **`crate::` paths, in about 118 files.** Every former dir binary refers to its own root, for example `crate::support`, `crate::common`, `crate::helpers`, `crate::drop`, `crate::m5c::support`, `crate::mock_ipc`. In app `acceptance_m2`/`m3`/`m3b` it is `use crate::{harness, …}`. In http it is `stream_connect.rs:27 crate::ws_connect` and `ws_connect.rs:18 crate::ws_upgrade`. These need a per-tree rewrite to `crate::<mod>::`.
2. **Files shared between two trees, where `crate::support` means a different module in each.**
   - cli `acceptance_m5a/m5b/support.rs:20`, loaded from `run_cli/support.rs:14`.
   - cli `m6a/support.rs:33`, loaded from `run_cli/load/support.rs:9`.
   - app `acceptance_m5a/m12c/support.rs:39`, loaded from `run_ipc/ai_ipc/agent.rs:16`.
   - These need a prefix that resolves in both trees (for example `super::super::support`, where the nesting depth matches).
3. **The same file declared as a module twice in one binary.** `clippy::duplicate_mod` warns, and the gate's `-D warnings` turns that into a failure. Hoist one copy to the binary root:
   - http: `mod common;` in 12 files.
   - workspace: `mod common;` in 9 files.
   - import: `mod common;` in about 12 files, plus `#[path = "../common/mod.rs"]` in `acceptance_m4`, `acceptance_m4c` and `m5a/m9a`.
   - app: `acceptance_m4c/support.rs` is loaded by `import_ipc.rs:26`, `run_ipc/support.rs:8`, `trust_ipc_support/mod.rs:7`, `acceptance_m4c/main.rs` and `acceptance_m5a/support.rs:10`.
4. **app: `tauri::generate_context!` may expand only once per binary.** On macOS, `tauri-codegen-2.7.4/src/context.rs:284-326` emits `embed_info_plist!`. There are 13 expansions today: `cookies_ipc.rs:42`, `detach_draft.rs:85`, `history_ipc.rs:90`, `windows.rs:249`, `workspaces.rs:38`, `acceptance_m1:93`, `m1b:112`, `m2:89`, `m3:56`, `m3b:91`, `m4:204`, `m4b:62` and `m4c/support.rs:114`. Each merged binary needs one root-level `fn context()` that every module calls.
5. **Relative `#[path]` and `include_str!`.** A path written in a non-`mod.rs` file resolves from that file's directory, so it breaks if files move.
   - Cross-crate: cli `acceptance_m4c/main.rs:10` and `interop_cli_m4c_support/mod.rs:7` load `import/tests/acceptance_m4c/drop.rs`. cli `acceptance_m5a/m6a/mod.rs:26` and `run_cli/action/summary.rs:15` load `engine/tests/acceptance_m5a/m6a/reports.rs`, so this must move in step with the engine plan. app `import_ipc.rs:24` and `acceptance_m4c/main.rs:10` also load `drop.rs`, and so do engine `acceptance_m4c/common.rs:11` and `import_batch_support/mod.rs:11`.
   - Within a crate: auth `jwt.rs:23-26` uses `include_str!("fixtures/jwt/…")`.
6. **Source files referenced by path string.** These pins break if the files move:
   - app: `tests/contract.rs`, `tests/bindings.rs`, `tests/acceptance_m2/contract.rs`, `tests/run_ipc/session_ipc.rs` (bindings.rs:462-745, about 20 more `read("tests/contract.rs")` call sites).
   - app `acceptance_m2/contract.rs:651-652` pins `app/src-tauri/tests/acceptance_m1{,b}/main.rs`.
   - model `m2_model/ids.rs:80` filters out `tests/m2_model/ids.rs`.
   - engine `layering/moved/*.rs` pins `crates/model/tests/m2_model.rs` and `app/.../acceptance_m2/contract.rs`.
   - Fixture dirs: import `tests/acceptance_m4/fixtures` is used by cli `m4/main.rs:34`, app `m4/main.rs:40` and 4 engine files. `tests/fixtures/**` is used throughout. The least churn is to leave fixtures in place.
7. **A self-re-exec uses an exact test name** and needs the module prefix:
   - app `ipc.rs:253` (`--exact startup_ms_is_logged_once`).
   - `m7b/ipc.rs:313` CHILD = `"m7b::ipc::…"`.
   - `run_ipc/rpc_live.rs:548` CHILD = `"rpc_live::…"`.
8. **Inner attributes are not blockers.** `#![cfg(feature = "acceptance")]` and `#![allow(clippy::disallowed_methods)]` are legal at the top of a module file. The `#![proptest_config]` hits are inside macros, not file attributes.

## Hazards from sharing one process
- **http: keep `send_stream_cancel` out of the main binary.** It scans `temp_dir()` for new `sendrook-*` spill files and serialises only its own tests (`:23 SERIAL`, `:26`). `send_stream`, `send_body` and `send_hardening` spill to the same place, so in one binary it could pick up their files.
- **cli: port 4010.** `acceptance_m5a/m9b/mock.rs:145 PORT_LOCK` guards the fixed port 4010 (`:717`). `run_cli/mock.rs:8` compiles the same file again. If both copies land in one binary there are two separate locks and the tests race, so cli `it` and `acceptance` must stay separate.
- **app acceptance_m2: child-process counting.** `worker_children()` (`main.rs:524`) runs `ps` and counts children of this process whose command contains `--sendrook-transform-worker`. Only `m2/transform.rs` uses jq, so merging looks OK, but this is [INFERENCE]. `transform.rs:524` also counts spilled files of an exact length in `temp_dir()`. Split `m2` out if it flakes.
- **Not hazards:**
  - **cli data dirs:** `CARGO_TARGET_TMPDIR/cli-data-<old binary>` names stay unique.
  - **Binary paths:** `assert_cmd` `cargo_bin("sendrook")`, `env!("CARGO_BIN_EXE_sendrook")` and `CARGO_BIN_EXE_sendrook-app` work from any integration test of the package.
  - **pid-keyed temp files:** `bruno.rs:205`, `har_support:228` and `swagger2.rs:156` all have distinct names.
  - **Fault injection:** workspace `fail_after_writes` is a `thread_local` (`src/lib.rs:1294`).
  - **Other statics:** `parity.rs:233 OnceLock` (cargo probe), `acceptance_m2/transform.rs:59` OnceLock and `run_ipc/support.rs:214` AtomicU64 are fine.
  - **pgrep checks:** `m7b/support.rs:412` and `rpc_live.rs:199` match a per-fixture script path.
- **Nested cargo** (keep as is): `auth acceptance_m3b/purity.rs:10`, `import acceptance_m4/purity.rs:12` and `script acceptance_m5a/runtime.rs:25` run `cargo tree`. i18n `parity.rs:217` runs `cargo run --example probe` into `CARGO_TARGET_TMPDIR/i18n-added-locale`.
- **Timing and load:**
  - **Timing asserts:** http `send_transport.rs:283` (<500 ms), app `m12b/ipc.rs:532` (<1 s), `m6b/load.rs:287`, script `limits.rs:44` and workspace `watch.rs` (notify debounce).
  - **Tauri `listen` race:** KNOWLEDGE:120 notes Tauri `listen` can stay pending under load. Several mock apps already run in parallel inside `run_ipc` and `acceptance_m5a`, so MockRuntime is safe with many apps per process. Larger binaries mean more contention.
- **Rewrite at the same time:**
  - About 102 in-source `--test X` doc comments and messages, for example `bindings.rs:2,790` and `contract.rs:1839` (`UPDATE_BINDINGS=1 … --test bindings`).
  - `.omp/rules/rust-tests.md:17,21`.
  - CI only runs `--workspace`, so it needs no change.

## Decision for the planner
- **Option B (recommended): move files into `tests/it/` and `tests/acceptance/`.** This is the layout `rust-tests.md` asks for. It means hoisting `common`, rewriting `crate::`, and fixing the path and pin lists in points 5–6, while leaving fixture dirs and the shared `.rs` files in place.
- **Option A: leave files in place.** Set `autotests = false` plus explicit `[[test]]` entries whose roots load each file with `#[path]`.
  - My reading of rustc ([INFERENCE]; check with a one-file compile) is that a `#[path]`-loaded file resolves its own `mod` children from its own directory. If so, paths and pins don't change.
  - Points 1–4 and 7 still apply.
  - New `tests/*.rs` files would then be silently skipped, which needs a guard test.