# M9A plan review 1: verify lens (`[verify:]`, `M9A-GATE.steps`, deps/licences)

Reviewed 2026-12-15 against `M9A-01-PLAN.md`, `M9A-GATE.steps`, `M9A-CONTEXT.md`, `research/scout-{engine,ui}.md`, the M8B precedent (`plan-review-1-verify.md`, `M8B-VERIFICATION.md` › Converge rounds), `.omp/rules/rust-tests.md`, `ARCHITECTURE.md`, and the repo at `M9A_BASE` (`cee25eeb`, = HEAD). Spikes are in `/tmp/m9a-review/` (`pn/`: pnpm lockfile-only add; `deny/`: cargo-deny on an unlicensed member).

**Verdict: NEEDS-FIX** (5 P1, 6 P2, 8 P3).

## What I checked and found correct

- **Test binaries, features, filters.** These targets all exist: `m3_model`, `m2_model`, `codes_m4c` (+ dir), engine `layering`, `acceptance_m1` (module `layering`), `runner` (modules behind `#[cfg(feature = "fixture")]`), `watch`, `import`, `import_batch_commit`, `ops`; workspace `workspace_fs`; import `openapi`, `swagger2`, `acceptance_m5a`; app `contract`, `menu`, `bindings`, `windows` (`#[path = "windows_support/runner.rs"] mod runner;` is the pattern T1 copies), `run_ipc` (`rpc_ipc`), `acceptance_m2` (`contract`), `acceptance_m5a` (`m8a`). The `acceptance_m5a` binaries of engine, import and app carry `#![cfg(feature = "acceptance")]`.
- **Filters against the planned layout.** `specs::`, `map::`, `schema::`, `lint::`, `perf::`, `doc::`, `sync::`, `spec_store::`, `spec_sync::`, `spec_ipc::`, `apidesign` and `m9a` each select the module that the owning task writes. `hash::` is the exception (P2-1). The engine runner modules need `--features fixture`, and every task that runs them passes it.
- **Lock.** `boon 0.6.1` (already in `[workspace.dependencies]`, used by the engine) and `granit-parser 2.1.0` (through `serde-saphyr`) are already in `Cargo.lock`. granit's deps are `arraydeque` and `smallvec`, both already locked. So `lock-allowlist` = `+name = "sendrook-spec"` is right, and `--offline` works.
- **pnpm spike** (`/tmp/m9a-review/pn`). `pnpm add -E @codemirror/lang-yaml@6.1.4 --lockfile-only` on a copy of `app/ui` changes only `importers` plus the `@codemirror/lang-yaml@6.1.4` and `@lezer/yaml@1.1.0` packages/snapshots. Every transitive dependency is already locked at the existing versions. The `pnpm-lock-allowlist` regex prints exactly `@codemirror/lang-yaml@6.1.4 @lezer/yaml@1.1.0 `, and `lang-yaml-pinned` matches the resulting `package.json`.
- **Licences.**
  - The new crates pass `deny.toml`: granit-parser and boon are `MIT OR Apache-2.0`, arraydeque is `MIT/Apache-2.0`, and the only exception (`borrow-or-share` MIT-0) is already there.
  - cargo-deny judges only the crate `license` metadata, so the Apache-2.0 OAS schema files embedded with `include_str!` do not change its result. The root `LICENSE-APACHE` plus `crates/spec/schemas/SOURCE.txt` (URL, date, licence) carry the attribution, in the same form as `crates/import/tests/fixtures/openapi/SOURCE.txt`. [INFERENCE] The OAI repo ships no NOTICE file to reproduce.
- **Fidelity tooling.**
  - `render-refs.sh` reads its artboards from `screens.json`, so T4 must add the pairs before it renders, as planned. `ApiDesign.dc.html` is in `canvas.json` at 1440×900 and has a `dark` data-prop, the export `docs/design/sendrook-ui/screens/ApiDesign.png` exists for the sanity line, and the `VARIANTS` tuple form matches `LoadTestDark`.
  - `compare.py` accepts `--screens` and `--evidence`. `responsive.js` accepts `--check` and `--evidence`. `capture.js` is a Bun eval API, not a CLI.
  - Every screen in the `fidelity` step except `apidesign` already exists in `screens.json`.
- **UI.** Every UI test path named in T12–T17 exists. Vitest is 5.1.0, so `vitest list` works. A `vitest run <path>` that matches no file exits 1, so no UI step can pass vacuously.
- **Gate shape.** `gate_run.py` runs each step as `bash -eo pipefail`. Every cargo test step that runs several tests uses `--no-fail-fast`. `test-i18n` unsets `CARGO_BUILD_BUILD_DIR`. `spec-no-tokio` uses the `out=$(…) && !` form, so a failing `cargo tree` fails the step. `sendrook-import`'s normal deps are model, serde, serde_json and thiserror, with no tokio.
- **Flake classes from M8B converge.** The listener-alive probe and `eventually(..)` are in the plan's known traps. The watcher budget (recv ≤ 5 s, event ≤ 2 s) matches `crates/engine/tests/watch.rs` `BUDGET`.

## P1: a task's verify or the gate fails as written

### P1-1 · PLAN T1 (l.18) · `--test layering` fails: an M6-era pin says only the engine may depend on `boon`

`crates/engine/tests/layering.rs:33` `ac32_c_boon_is_a_direct_dependency_of_the_engine_only` asserts that the packages with a normal `boon` dependency are exactly `["sendrook-engine"]`. T1 gives `sendrook-spec` a normal `boon` dependency, so T1's own `cargo test -p sendrook-engine --test layering` is red, and later `test-workspace` is too. The plan's list of old pins that M9A replaces ("Kiểm tra phủ", l.67) names `LATER_RUST_DEPS` and the layering matrix, not this pin.

**Fix.** In T1 (the file is already in its `[file:]`), change the assertion to a sorted set: `{"sendrook-engine", "sendrook-spec"}`. Keep the test name or rename it to "engine and spec only". Add the pin to the "Pin phase cũ" bullet and to AC-34.c.

### P1-2 · PLAN T1 (l.18) · `m2_model` pins the exact set of new `[workspace.dependencies]` keys; `granit-parser` and `sendrook-spec` break it

`crates/model/tests/m2_model.rs:552` `ac30_d_new_rust_deps_are_exactly_the_m2_set_in_workspace_dependencies` compares the keys added since the M2 baseline with the chained consts `M2_RUST_DEPS … MQTT_SOAP_RUST_DEPS` (l.450–473). T1 adds two keys and owns no part of `m2_model.rs`. T1 verify runs only `m3_model m9a`, so the red first shows at gate `test-workspace`, after T1 has finished.

**Fix.**
- Add `crates/model/tests/m2_model.rs` to T1 `[file:]`, with a new `const SPEC_RUST_DEPS: [&str; 2] = ["granit-parser", "sendrook-spec"];` chained into `expected`.
- Append to T1 `[verify:]`: `cargo test -p sendrook-model --test m2_model ac30_d`.

### P1-3 · PLAN T13 (l.42) · two old pins on the exact set of npm dependencies break when T13 adds `@codemirror/lang-yaml`

- `crates/model/tests/m2_model.rs:724` `ac30_d_new_npm_deps_are_exact_and_exactly_the_m2_set` asserts that the added `dependencies` are exactly `{dompurify, marked} ∪ M4R_NPM_DEPS ∪ PROTOCOL_NPM_DEPS`. It also checks the exact pin and the lock `specifier`/`version`.
- `app/src-tauri/tests/acceptance_m2/contract.rs:515–567` `new_dependencies_are_only_the_planned_crates_and_npm_packages` asserts that the added `dependencies` outside its `prior_deps` list are exactly `{dompurify, marked}`.

Neither file is in T13's `[file:]`, and neither runs in T13's verify (which runs only UI commands), so both turn red only at TZ `test-workspace`. The contract rule "không ai ngoài T13 sửa `package.json`" also leaves nobody else able to fix them.

**Fix.**
- T13 `[file:]` += `crates/model/tests/m2_model.rs` (add `const SPEC_NPM_DEPS: [&str; 1] = ["@codemirror/lang-yaml"];` and chain it into the `dependencies` set) and `app/src-tauri/tests/acceptance_m2/contract.rs` (add `"@codemirror/lang-yaml"` to `prior_deps`).
- Ownership becomes `m2_model.rs` T1 → T13 and `acceptance_m2/contract.rs` T1 → T11 → T13.
- T13 `[verify:]` += `cargo test -p sendrook-model --test m2_model ac30_d_new_npm` and `cargo test -p sendrook-app --features acceptance --test acceptance_m2 contract`.
- Alternative for the second file: T1 adds the name to `prior_deps` ahead of time. That list is a filter, so the entry is harmless before the install.

### P1-4 · PLAN T11 (l.38) · `acceptance_m5a/m8b/ipc.rs` pins `default.json` at 173 permissions; T11 makes it 174

`app/src-tauri/tests/acceptance_m5a/m8b/ipc.rs:226` asserts `assert_eq!(perms.len(), 173, "permission count")` in `ac15_g_capability_adds_the_five_permissions_and_the_contracts_list_them`.

T11 owns `bindings.rs` (which also pins 173) and `m8a/ipc.rs`. It does not own `m8b/ipc.rs`, and its verify runs `acceptance_m5a m8a::` but not `m8b::`. The plan's pin list says "tổng quyền `default.json` 173 → 174" but names only `rpc_ipc.rs`/`m8a/ipc.rs`. The red shows only at gate `test-workspace`.

**Fix.**
- T11 `[file:]` += `app/src-tauri/tests/acceptance_m5a/m8b/ipc.rs` (173 → 174).
- T11 `[verify:]` += `cargo test -p sendrook-app --features acceptance --test acceptance_m5a m8b::ipc::`.
- Add the file to the "Pin phase cũ" bullet.

### P1-5 · GATE `apidesign-mock-exempt` (l.78–79) · the check reads `exempt` inside regions; `compare.py` reads it on the pair

`tools/fidelity/compare.py:216–222` (`region_gaps`) and its self-test (l.463) take `exempt` as a **pair-level** list of `{name, app: [[x,y,w,h]…], ref: [[…]…], reason}`. The gate step iterates `p[i].get("regions", [])` and then `r.get("exempt", [])`. No region in today's `screens.json` has that key: the region keys are `app`, `cause`, `name`, `reason`, `ref`. So:

- If T17 writes the shape that `compare.py` honours, the step prints `0` and fails.
- If T17 shapes the file for the gate, `compare.py` ignores those boxes, the mock areas count as "px outside every region and not exempt", and `fidelity` fails.

Either way AC-32.c and the gate cannot both pass.

**Fix.** Replace the step body with:
`python3 -c 'import json; p = {x["id"]: x for x in json.load(open("tools/fidelity/screens.json"))}; e = [x for i in ("apidesign-light", "apidesign-dark") for x in p[i].get("exempt", []) if "M9B (UC51)" in x.get("reason", "")]; print(len(e)); assert len(e) >= 6, "three M9B (UC51) exempt areas in each pair"'`

Also add the same line to T17 `[verify:]`, so a shape mistake shows in T17 and not first at TZ.

## P2: should fix

### P2-1 · PLAN T1 (l.18), T8 (l.32) · `--lib hash::` matches zero tests and passes vacuously

T1 creates every module's `tests.rs` empty, `hash.rs` included, and no task owns `crates/spec/src/hash/tests.rs`: AC-19.f lives in `sync/tests.rs` (T8). So the `cargo test -p sendrook-spec --all-features --lib hash::` line in T1's and T8's verify runs 0 tests and exits 0. That is the M8B trap of a filter matching nothing. The two FNV values in T1's contract are therefore unchecked until T8.

**Fix.** T1 writes `crates/spec/src/hash/tests.rs` (both `fnv1a64` constants plus `group_hash` matching `^[0-9a-f]{16}$`) and adds it to `[red:]`. Otherwise, drop the `hash::` line from both verifies.

### P2-2 · GATE `accept-spec-lib` (l.18–20), `test-workspace` (l.40–43) · the 500 ms release budget also runs in debug

`perf.rs` is a `#[cfg(test)]` module of the lib. Both steps run every lib test of `sendrook-spec` in debug with `--all-features`, so `perf::` runs there too. The scout measured 86–100 ms in release and estimated 5–10× slower in debug (`scout-engine.md` l.46), which puts `lint(big_spec(1600))` around 0.4–1 s against a 500 ms assert. The step will be red or flaky. Gate `perf-lint-release` is the intended check (D27).

**Fix.** In T6's contract: `perf.rs` returns early with an `eprintln!` skip line when `cfg!(debug_assertions)`, as `crates/engine/tests/perf_load.rs:27` and `perf_response.rs:71` do. Do not use `#[ignore]`: the `--release … perf::` run would then select nothing.

### P2-3 · CONTEXT › Crate (l.435), GATE `spec-crate-deps` (l.94–98) · AR-70 requires `thiserror`, but the dependency set excludes it

AR-70: "Crate thư viện: lỗi bằng `thiserror`". Every library crate depends on it (`crates/*/Cargo.toml`, including `sendrook-soap`). The contract lists normal deps {model, import, boon, granit-parser, serde, serde_json}, and the gate demands exactly that string. A T1 that follows AR-70 for `SpecError` turns `spec-crate-deps` red at TZ, and nothing in T1's verify notices.

**Fix.** Add `thiserror` to › Crate, AC-34/AC-34.c and both alternatives of the gate string. Otherwise, write "`SpecError` implements `Display`/`Error` by hand, exempt from AR-70" into the contract.

### P2-4 · PLAN T1 (l.18) · engine fields added in T1 are never read until T9/T10, so T1's clippy fails, and the obvious fix makes T9/T10 fail

T1 adds `spec_seen` and `Session.spec_sync` in `crates/engine/src/lib.rs`, and its skeleton `spec_*` bodies just return `spec.not_found`. rustc reports `field … is never read` on the lib target, so T1's `cargo clippy -p sendrook-engine --all-features --all-targets -- -D warnings` fails.

The local fix, `#[expect(dead_code)]` in `lib.rs`, turns into `unfulfilled_lint_expectations` in T9 and T10. Only T1 may edit `lib.rs`. This is the same class as M8B P2-1.

**Fix.** Write into T1: the skeleton `spec.rs`/`spec_sync.rs` bodies (owned T1 → T9/T10) read the fields, e.g. lock the session and touch `spec_seen`/`spec_sync` before returning `spec.not_found`. No lint attribute goes into `lib.rs`.

### P2-5 · PLAN T3 (l.22), T0a (l.14) · import-crate tests cannot reach `sendrook_spec::fixture`

`PETS_V1` lives in `sendrook_spec::fixture` ("Fixture chung"). `sendrook-import` cannot depend on `sendrook-spec`: the layering forbids it, `[dev-dependencies]` has only proptest and soap, and only T1 may edit `Cargo.toml`. Yet T3's tests (`operations(PETS_V1)`, `generate(PETS_V1)`) and T0a `crates/import/tests/acceptance_m5a/m9a/resolver.rs` (AC-10.b–d) need that text. A writer who follows "Fixture chung" gets an unresolved import.

**Fix.** Say in T3 and T0a: the import tests hold a verbatim copy of `PETS_V1` as a `const` in the test file (T0a: in `m9a/mod.rs`). It must not go under `crates/import/tests/fixtures/`: gate `import-goldens-unchanged` fails on an added file there.

### P2-6 · PLAN T3/T9/T10 (l.22, 34, 36) · refactors of shared code are verified on a subset of their callers

- **T3** rewrites the importer's `$ref` resolver and `from_value`. AC-10.b requires all of `cargo test -p sendrook-import` to stay green, but the verify runs only `--test openapi`, `--test swagger2` and `--lib`. That skips `acceptance_m4/openapi.rs` (feature `acceptance`), `import_limits.rs`, `detect.rs`, `ship_m4.rs` and `format/*`. **Fix:** replace the three test lines with one `cargo test -p sendrook-import --features acceptance`.
- **T9** changes `crates/engine/src/watch.rs` `start` (path split, reload gating). Watcher-driven reloads are also pinned by `env_config.rs` (5 uses), `acceptance_m1/engine.rs` (7) and `acceptance_m3/config.rs`. **Fix:** add `cargo test -p sendrook-engine --test env_config` and `… --features acceptance --test acceptance_m1 engine::`.
- **T10** changes `undo.rs`, `ops.rs` (delete/duplicate) and the examples write in `import.rs`. **Fix:** add `--test trash`, `--test examples` and `--test import_batch`.

## P3: nits

- **P3-1 · PLAN T1 (l.18).** Say that `crates/spec/Cargo.toml` uses `version.workspace = true` and `license.workspace = true`, as `crates/soap` does. The spike (cargo-deny 0.20.2, this `deny.toml`) gives `error[unlicensed]: b = 0.1.0 is unlicensed … licenses FAILED` for a member without a licence. T1 verify would catch it through `layering::ac22b`; AR-112 asks for it anyway.
- **P3-2 · PLAN T1 (l.18).** Say where the five OAS schema files come from, because "không cần mạng cho Rust" leaves no source. Copies exist only in `/tmp/m9a-scout/schemas/` (`3.0_schema_2024-10-18.json`, `3.1_{schema-base,schema}_2025-09-15.json`, `3.1_{dialect,meta}_2024-11-10.json`), which may be wiped. Name that path, or the `spec.openapis.org` URLs (network), and record a sha256 per file in `SOURCE.txt`. Note too that the plan never names the 3.0 date (2024-10-18).
- **P3-3 · PLAN header (l.10) vs `.omp/rules/rust-tests.md`.** The rule says "Never `--workspace` or `--all-features` per task". For `sendrook-spec`, `--features fixture` selects the same set. For engine clippy (T1, T9, T10), `--features acceptance` already implies `fixture`. Using those keeps per-task feature sets aligned with the rule.
- **P3-4 · GATE `layering-knows-spec` (l.108–109).** Two checks chained with `&&`: if the first fails, the second never reports. **Fix:** `test "$(rg -l 'sendrook-spec' crates/engine/tests/layering.rs crates/engine/tests/acceptance_m1/layering.rs | wc -l)" -eq 2`.
- **P3-5 · PLAN T0a (l.15).** "Không có sự kiện" is checked over a 2 s window, which equals the event budget. The existing `watch.rs` uses `QUIET = 2500 ms` ("longer than the budget"), so a late event would slip past a 2 s window. Use 2.5 s.
- **P3-6 · PLAN "Kiểm tra phủ" (l.67).** It names `MENU_COMMANDS`, which does not exist anywhere. The real pins are `COMMAND_IDS` and the Window list `["native", "native", "detach-tab", "open-window"]` in `app/src-tauri/tests/menu.rs:30, 341`.
- **P3-7 · PLAN T1 (l.18).** T1 edits `crates/model/src`, `crates/workspace/src/lib.rs` and `crates/import/src/openapi.rs`, but clippy runs only on spec, engine and workspace. In a `-p sendrook-engine` run, rustc warnings from path dependencies are shown but not denied, so a skeleton `unused_variables` in import or model surfaces only at gate `clippy`. **Fix:** add `cargo clippy -p sendrook-import -p sendrook-model --all-targets -- -D warnings`.
- **P3-8 · PLAN T8 (l.32).** "Test thuộc tính" in `sync/tests.rs`: if it means proptest, T1 must add `[dev-dependencies] proptest.workspace = true` to `crates/spec/Cargo.toml`, because T8 cannot edit it. Say which it is in T1.
