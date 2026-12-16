# Plan review 1: verify lens (M12R-architecture)

Scope: every `[verify:]`, `[red:]`, `[file:]` in `M12R-01-PLAN.md`, every step of `M12R-GATE.steps` / `M12R-SLICE.steps`, checked against the repo at `db3f0b80`.
Checked and real: package names (`sendrook-app`, `sendrook-cli`, `sendrook-engine`, …), test binaries (`layering`, `runner`, `perf_transform`, `perf_load`, `network`, `ops`, `cookies`, `data_dir`, `secrets`, `secrets_send`, `i18n_codes`, `acceptance_m1/m4b/m5a`), `acceptance_m5a` modules `m6b`/`m8b`/`m12a`, pnpm scripts `check`/`test`/`test:acceptance`/`build`, `UPDATE_BINDINGS=1 cargo test -p sendrook-app --test bindings`, cargo-deny 0.20.2 (baseline `bans ok, licenses ok`), multi-`-p` with `--features acceptance` works as long as engine is selected, `ac02_a_git_*` exists, no task uses `--workspace`, and every `[red:]` file is in that task's `[file:]`.

Verdict: **NEEDS-FIX**. 4 × P1, 8 × P2, 5 × P3.

## P1

**V1: gate `no-phase-codes-in-comments` (AC-07.j) already fails at base.** `rg -n '(//|/\*).*\b(M12R|AC-0[1-7])\b' crates app/src-tauri/src` returns 895 lines in 223 files today, from older milestones (`crates/cli/tests/acceptance_m3b/main.rs:13` `AC-03.e`, `crates/store/tests/history_store.rs`, `crates/engine/src/ai/wire/tests.rs` …). As written, TZ can never pass, and D11 forbids rewriting those comments anyway. Fix: check only lines added since base, with renames detected:
`! git diff -M -U0 db3f0b800c60d06b33af80b21316fb5de82dd794 -- crates app/src-tauri/src | rg '^\+.*(//|/\*).*\b(M12R|AC-0[1-7])\b'`. Also change the wording of AC-07.j the same way. Moved files that are not detected as renames will still show their old `AC-0x` lines, so either limit the pattern to `M12R`, or tell move tasks (T19–T26) that the `git mv` has to stay detectable as a rename.

**V2: many `runner` filters run zero tests, so they pass without testing anything.** `crates/engine/tests/runner/main.rs` gates 44 modules (plus `support/mod.rs`) behind `#[cfg(feature = "fixture")]`. That covers all `git_*`, `mock_*`, `ai_*`, `dialect_*`, `mqtt_*`, `plugins_*`, `spec_*`, `soap_*`, `sio_*`, `gql_subscription` and `m8b_skip`. Every `[verify:]` runs without features, and `cargo test` exits 0 when no test matches the filter. Affected:
- T18 `runner mock_`: runs alongside T2–T7, so the `fixture` feature still exists but is not passed.
- T4 `runner git_init`.
- T5 `runner git_`.
- T23 `runner mock_`: this is T23's only behaviour check.
- T25 `runner ai_`.
- T27 `runner dialect_`.
- T28 `runner m8b_skip`.

T2 deletes the `fixture` feature but says nothing about these 45 gates. If they are left in place, rustc raises `unexpected_cfgs`. If they are switched to `cfg(feature = "acceptance")`, every later filter above stays empty.

Fix:
- T2 removes the gates, because `sendrook-test-support` is an unconditional dev-dep. Add `crates/engine/tests/runner/main.rs` and `runner/support/mod.rs` to T2's `[file:]` and state the change.
- T2 adds engine dev-dep `sendrook-spec = { workspace = true, features = ["fixture"] }`. Today `sendrook-spec/fixture` is switched on only through engine's `fixture` feature. It is used by `runner/{mock_*,spec_store,spec_sync}.rs` and `acceptance_m5a/{m9a,m9b}/support.rs`, and the T2 contract only lists model and soap.
- T17/T18 run before T2, so they need `--features fixture`.

**V3: pinned tests from earlier phases break, and no task text or `[verify:]` filter covers them.** The per-task `--test layering <filter>` skips them, so each break first shows up in a slice gate or in a later task's verify, under the wrong owner.
- T2:
  - `layering.rs::ac04_c_soap_in_the_layering_matrix_used_by_the_engine_only` asserts the soap users are `["sendrook-engine"]`; `test-support: {model, soap}` breaks it. It first runs in T13's `ac04_` filter.
  - `layering/m11b.rs::ac03_b_engine_has_wat_only_as_an_optional_fixture_dependency` asserts that engine has optional `wat` and a feature `fixture`. It first runs in T7's `ac03_` filter.
  - `layering.rs::only_the_engine_has_a_normal_hyper_dependency_with_server`: `fixture/ai.rs` runs hyper servers, so test-support needs a normal `hyper` dep with `server`.
- T8/T9/T10:
  - `layering.rs::ac01a_store_depends_only_on_model_and_reaches_no_tokio` (asserts `allowed == {model}` and no workspace crate in the closure) and `ac01b_only_the_engine_uses_store` (users = engine).
  - `acceptance_m4b/layering.rs::ac01_a_store_depends_on_model_only_and_never_on_tokio`, `ac01_b_only_the_engine_depends_on_store`, and `id_of("sendrook-store")`, which panics after the rename. These first run in T14's whole-`acceptance_m4b` verify.
- T2, T3, T6, T8, T19, T20, T22, T24, T26, T30 (every new `[workspace.dependencies]` key):
  - `crates/model/tests/m2_model.rs::ac30_d_new_rust_deps_are_exactly_the_m2_set_in_workspace_dependencies` and `app/src-tauri/tests/acceptance_m2/contract.rs::new_dependencies_are_only_the_planned_crates_and_npm_packages` pin the exact set of workspace dependency keys. Both also list `sendrook-store` (`m2_model.rs:436`, `contract.rs:458`).
  - Neither file is in T8's `[file:]`. `m2_model.rs` appears only in T30, and there only for rumqttc.

Fix:
- Every task that changes a `sendrook-*` edge or a manifest runs the whole `cargo test -p sendrook-engine --test layering` (one binary, metadata checks only; drop the filter).
- Those tasks also run `cargo test -p sendrook-engine --features acceptance --test acceptance_m1 layering::` (T2/T3/T6/T8/T9/T10/T19/T20/T22/T24/T26/T30 all edit that file and never run it).
- T8–T10 also run `--test acceptance_m4b layering::`.
- Add `crates/model/tests/m2_model.rs`, `app/src-tauri/tests/acceptance_m2/contract.rs` and `crates/engine/tests/layering/m11b.rs` to the `[file:]` of the tasks that break them, and add `cargo test -p sendrook-model --test m2_model ac30_d` to their verify.

**V4: AC-02.c contradicts the T2 contract.** AC-02.c says only `sendrook-mock` has a normal `hyper` dep with `server`. But `crates/engine/src/fixture/ai.rs:20-23` (`hyper::service`, `hyper_util::rt::TokioIo`) moves into test-support as a normal dep, per T2's "crates fixture uses today". T0 writes `ac02_c_*` black-box from the AC text, so TZ goes red. Fix: AC-02.c (and the T24 rewrite of `only_the_*`) should read "{`sendrook-mock`, `sendrook-test-support`}", or say "among crates other than test-support".

## P2

**V5: gate `bindings-unchanged` compares against the index, not the base.** `git diff --exit-code -- app/ui/src/lib/bindings.ts` passes once a task has regenerated and committed bindings. `contract.rs:1611` and the `run_ipc/*_ipc.rs` stale checks push tasks to do exactly that. Fix: `git diff --exit-code db3f0b800c60d06b33af80b21316fb5de82dd794 -- app/ui/src/lib/bindings.ts`, in both GATE and SLICE.

**V6: gate `ac01-index-covers-new-crates` (AC-01.i) always passes.** In `rg -q "crates/($c|proto-\*)/"`, the `proto-\*` alternative matches the existing row `crates/proto-*/**` (`architecture-index.md:25`) for every `$c`. Evidence that it hides real gaps: today the `rust-feature-crates` scope has ai/mock/load/monitor but not `report`, and `test-support` has no row. Fix: `rg -qF "crates/$c/" .omp/rules/architecture-index.md`, with `proto-*` accepted only when `c=proto-mqtt`. T20 should also list `.omp/rules/rust-feature-crates.md` in its `[file:]`.

**V7: T13 `[file:]` is missing the callers of `fail_after_writes`.** `crates/workspace/tests/save_faults.rs:11`, `examples.rs:14,250` and `vars.rs:16,606` call it. Once it sits behind `cfg(any(test, feature = "fault-injection"))`, `cargo test -p sendrook-workspace` (the narrow command `rust-tests.md` prescribes) fails to compile. T13's verify cannot see this: it uses `--features fault-injection` and `--all-features`, and in workspace builds the engine dev-dep switches the feature on. A whole-file `#![cfg]` would hide 30 unrelated tests. Fix: add the three files to `[file:]`, gate per test, and add `cargo test -p sendrook-workspace --no-run` (default features) to the verify.

**V8: test suites behind `required-features` are not compiled by the tasks that rewrite them.** T9 and T10 rewrite `SharedOptions`, `Engine::new()` and the secret-store imports in:
- `crates/engine/tests/acceptance_m1/common.rs`, `acceptance_m3b/{common,cookies,network,oauth2,secrets}.rs`, `acceptance_m4r/{common,model}.rs`
- `crates/cli/tests/acceptance_m1/main.rs`, `acceptance_m3b/main.rs`

All of these need `required-features = ["acceptance"]`. T9's and T10's clippy runs without `--features acceptance`, and `cargo check -p sendrook-app -p sendrook-cli --tests` has no features either (T2, T10, T20, T22, T24, T26, T30). So the first compile is the slice gate after T13. Fix: add `--features acceptance` to those clippy/check steps.

**V9: `Cargo.lock` is in no task's `[file:]`.** `engine_advance --files` (required while parallel tasks are open) stages only the listed paths. Each lock change then stays dirty or gets swept into another task's commit. Fix: add `Cargo.lock` to every task that edits a `Cargo.toml` (T2, T3, T5, T6, T8, T9, T10, T13, T19, T20, T22, T24, T26, T30). Since it is a shared file, those tasks then need ordering.

**V10: parallel tasks share one checkout and one compile unit.** T17/T18 run alongside T2–T7, T4 alongside T6, T14 alongside T27, T22 alongside T28, all in the main checkout. Each `engine_verify`/`engine_red` compiles `sendrook-engine` with the other task's half-finished edits. The slice gates after T2 and T7 also run with T17/T18 still in progress. Fix: give the second branch of each pair its own `engine_worktree` (with a worktree-local target, KNOWLEDGE M11B), or run the pairs one after the other.

**V11: there is no MSRV step.** CI's `msrv` job runs `cargo check --workspace --all-targets` on 1.98. Locally only 1.100 is installed (`rustup toolchain list`). Clippy's `incompatible_msrv` only fires for crates that declare `rust-version`. Fix:
- Add a GATE step `cargo +1.98 check --workspace --all-targets` (run `rustup toolchain install 1.98` first).
- Make the "new crate" contract require `version/edition/rust-version/license/repository.workspace = true` (SKILL recipe 1).
- Add each new crate to `[workspace.dependencies]` with `version = "0.1.0"`. `deny.toml` has `wildcards = "deny"` and no `allow-wildcard-paths`, and cargo-deny rejects crates with no license.

**V12: disk space.** `target/` is 72 GB (`build-dir` 64 GB) and only 24 GB is free (95% used). The pressure comes from several places:
- TZ adds a full `--release --all-features` workspace test build.
- Each per-task feature set (none, `acceptance`, `--all-features`, `fault-injection`) produces separate artifacts.
- The dev-dep cycles engine ↔ L5 crates (T19–T26 keep their tests in engine) compile the engine lib twice for `--lib` runs (T25).
- A worktree target costs about 22 GB (`rust-tests.md`).

Fix: add a free-space check step (for example `df -g . | awk 'NR==2{exit $4<40}'`) before the gates, and `cargo clean -p sendrook-store` after T8. Before TZ, clean the release profile or sweep `build-dir`.

## P3

**V13: `engine_red` can turn red for the wrong reason.** In T3, T6, T8, T19, T20, T22, T24, T26 and T30 the verify starts with `cargo test -p sendrook-<new>`. Before the change that fails with "package not found", so the `moved_*` red test never runs. Put `cargo test -p sendrook-engine --test layering moved_<x>` first.

**V14: `--all-features` in per-task verify** (T7, T12, T13, T27) breaks `rust-tests.md` ("Never `--workspace` or `--all-features` per task"). Name the features instead, for example `--features gen,specta`, `--features fault-injection`, `--features acceptance`.

**V15: some AC-01 parts are not checked by the gate.**
- `ac01-no-old-links` skips `CHANGELOG.md`, even though `CHANGELOG.md:131` (under `[Unreleased]`, the only `##` heading) points to the old path (AC-01.h, D15).
- `ac01-ttsr` only runs `omp ttsr list` (always exit 0) and never counts the 7 layer rules from AC-01.i.

**V16: T7's clippy run misses crates whose tests it edits.** T7 adds `#![allow(clippy::disallowed_methods)]` in `crates/{model,i18n,import,script,auth}/tests`, but its clippy `-p` list does not include those crates. Add `-p sendrook-model -p sendrook-import -p sendrook-script -p sendrook-auth`.

**V17: T0's tests are never compiled before TZ.** T0 has no `[verify:]`, and its worktree only merges at TZ, whose `[file:]` is `—`. A compile error in `layering/m12r.rs` or `acceptance_m5a/m12r` takes down the whole `layering` and `acceptance_m5a` binaries, which turns `accept-layering`, `accept-m8b`, `clippy` and `test-workspace` red together. Add a merge step before TZ with `cargo test -p sendrook-engine --features acceptance --test layering --test acceptance_m5a --no-run`, owned by a task that can edit those files.
