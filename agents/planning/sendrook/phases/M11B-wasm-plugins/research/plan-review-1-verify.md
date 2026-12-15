# M11B plan review 1: lens verify + risk

Scope: every `[verify:]` in `M11B-01-PLAN.md`, every step of `M11B-GATE.steps`, and the technical risks (wasmtime 51 pin, MSRV, `deny.toml`, build/CI cost, `.wat` at test time, epoch vs fuel, macOS JIT).
Checked against HEAD `f8f0374f` (tree read-only), the local cargo registry (`wasmtime-51.0.1`, `wasmparser-0.263.0`, `cranelift-*-0.138.1` are cached; `wat`/`wast` 1.263 are **not** cached), rustc/cargo 1.100, cargo-deny 0.20.2, `.github/workflows/ci.yml`.

**Verdict: NEEDS-FIX.** Two P1s: a gate step that can never pass, and a set of cross-phase pins that T1 breaks but neither lists nor runs. Several P2s concern verify scoping and the T3 runtime contract.

## What checks out (no action)

- Every test target and filter the plan names exists or is created by a named task. `--test acceptance_m5a`, `runner`, `i18n_codes`, `layering`, `secrets_auth`, `template`, `run_ipc`, `contract`, `bindings` all exist. The runner modules sit behind `#[cfg(feature = "fixture")]` as planned. The filters (`plugin::`, `manifest::`, `module::`, `grants::`, `runtime::`, `plugin_auth::`, `functions::`, `plugins_*::`, `examples_tests::`, `m11b::`) don't collide with existing test paths.
- The pnpm scripts `check`, `test` and `test:acceptance` exist (the acceptance config includes `tests/acceptance/**`). `compare.py` accepts `--self-test`, `--evidence` and `--screens`, and the screen names are known. `responsive.js` accepts `--check`, `--port`, `--screens`, `--evidence` and `--self-test`. The REPORT row regex in `responsive-plugin-screens` matches the M11A report format. `build.rs` lists one command per line, so `rg -c` counts correctly.
- Every gate `cargo test` step has `--no-fail-fast` except `test-i18n` (see F9).
- **MSRV:** wasmtime 51.0.1 and cranelift-codegen 0.138.1 declare `rust-version = "1.97.0"`; wasmparser 0.263 declares 1.88. All are ≤ 1.98, so the CI `msrv` job (`dtolnay/rust-toolchain@1.98`, `cargo check --workspace --all-targets`) stays green. Headroom is one release: wasmtime 52+ will need ≥ 1.98/1.99. The `"51.0.1"` caret only allows 51.x patches.
- **Licences:** an offline `cargo metadata` of `wasmtime =51.0.1 {default-features=false, features=[runtime, cranelift, std]}` plus `wasmparser 0.263` in a scratch crate resolves 104 packages. Every licence is in `deny.toml` `allow`: Apache-2.0 WITH LLVM-exception ×27, MIT/Apache variants, Zlib (`foldhash`), `(MIT OR Apache-2.0) AND Unicode-3.0`, `BSD-2-Clause OR MIT OR Apache-2.0` (`mach2`), `Unlicense OR MIT`. There is no `tokio`, no `*wasi*`, no `aws-lc-rs`/`openssl-sys`/`rsa`, and no `zstd`/`ittapi`/`rayon` (those come only with default features). The `runtime` feature adds the `cc` build dependency, a small C helper that needs MSVC on the Windows CI runner. The `wat` closure is unverified offline; T1 must fetch it.
- **Feature set:** `epoch_interruption`, `max_wasm_stack`, `epoch_deadline_callback` and `StoreLimitsBuilder::trap_on_grow_failure` are available with `runtime,cranelift,std`. `Config::wasm_gc` exists; with the crate feature off, GC/threads/exceptions are masked out of the default wasm features (wasmtime `config.rs:2643-2747`).
- **`.wat` at test time:** the plugin crate uses dev-dep `wat`. The engine uses `wat` as an optional dependency in `fixture`, and `fixture.rs`'s inner `#![allow(clippy::panic, expect_used…)]` covers `fixture/plugins.rs`. App and CLI get it through their `sendrook-engine {features=["fixture"]}` dev-dep. `.gitattributes` is `* text=auto eol=lf`, so the committed `.wasm` stays binary. There is no root `[package]`, so cargo won't auto-discover `examples/`.
- **Epoch vs fuel:** epoch is the right choice. The budget is wall clock minus host time, which fuel cannot express (`store.rs:1184-1187` says so).

## Findings

### F1 (P1) GATE `plugin-no-wasi` can never pass (`M11B-GATE.steps:138-142`)
`src=$(rg -n 'wasmtime_wasi|WasiCtx|wasi_snapshot' crates/plugin/src …)`. AC-05.c (CONTEXT:110) requires T2's `crates/plugin/src/module/tests.rs` to assert `ImportUnknown {import: "wasi_snapshot_preview1.fd_write"}`, so `wasi_snapshot` is always present under `crates/plugin/src` and the step is always red.
**Fix:** exclude test modules: `rg -n 'wasmtime_wasi|WasiCtx|wasi_snapshot' crates/plugin/src -g '!tests.rs' -g '!**/tests/**' -g '!examples_tests.rs'`. Alternatively drop `wasi_snapshot` and keep `wasmtime_wasi|WasiCtx` plus the `cargo tree` check.

### F2 (P1) T1 breaks cross-phase pins it neither lists nor runs (PLAN:18 `[file:]`, PLAN:10 rg trap, PLAN:73 checklist)
T1 runs only `acceptance_m5a m8b::`. Everything below goes red at TZ `test-workspace`, and that step has no route in TZ's routing table.
- a) `assert_eq!(CURRENT_FORMAT_VERSION, 10)` in files outside T1's `[file:]`: `crates/model/tests/m3_model/m7a.rs:47`, `m3_model/m7b.rs:57`, `crates/workspace/tests/acceptance_extra/format_dialects.rs:152`, `format_mqtt_soap.rs:161`, `format_rpc.rs:71`.
- b) The invariant "newest request kind == `CURRENT_FORMAT_VERSION`" breaks because 11 comes from an auth type, not a kind. The plan's rg pattern does not match it. Sites: `crates/model/tests/m2_model.rs:225-228`, `crates/model/tests/scripts_types.rs:27-31`, `crates/engine/tests/acceptance_m5a/m8b/format.rs:183`, `crates/workspace/tests/acceptance_extra/format_dialects.rs:197,202`.
- c) `crates/workspace/src/templates/tests.rs:69` sets `format_version = CURRENT_FORMAT_VERSION` and line 351 expects the line `format_version: 10`. This is a lib unit test, outside the rg scope `crates/*/tests`.
- d) New-dependency allowlists: `crates/model/tests/m2_model.rs:558-588` (`ac30_d_new_rust_deps_are_exactly_the_m2_set…`; add e.g. `PLUGIN_RUST_DEPS = ["wasmtime", "wasmparser", "wat", "sendrook-plugin"]`) and `app/src-tauri/tests/acceptance_m2/contract.rs` `LATER_RUST_DEPS` (`new_dependencies_are_only_the_planned_crates_and_npm_packages`).
- e) `crates/engine/tests/acceptance_m1/layering.rs:107-147` `ac23_a_layering_matrix`: the engine's allowed set lacks `sendrook-plugin`, so the `is_subset` assert fails.
**Fix:** add these files to T1 `[file:]`, to the ownership block, and to the PLAN:73 pin checklist, with the replacement clauses: a) `>= 10`, or `== 11` where it is the M11B constant; b) `Mqtt.min_format_version() == Some(MQTT_SOAP_FORMAT_VERSION)` and `CURRENT == PLUGIN_FORMAT_VERSION`. Add to T1 verify:
`cargo test -p sendrook-model --test m2_model --test scripts_types --test m3_model && cargo test -p sendrook-workspace --test acceptance_extra format_ && cargo test -p sendrook-workspace --lib templates:: && cargo test -p sendrook-engine --features acceptance --test acceptance_m1 layering:: && cargo test -p sendrook-engine --features acceptance --test acceptance_m5a format:: && cargo test -p sendrook-app --features acceptance --test acceptance_m2 contract::`
`format::` replaces `m8b::`: it covers m7b, m8a and m8b, and is much cheaper than the whole m8b protocol suite. Widen the PLAN:10 rg to `rg -n 'CURRENT_FORMAT_VERSION' crates app/src-tauri` and review every hit.

### F3 (P2) T1 `[file:]` misses struct-literal sites; two are owned by other tasks (PLAN:18 vs the ownership block PLAN:7)
These literals have no `..` spread, so the new fields break them:
- `ImportSource`: `crates/engine/src/import.rs:122,406`. The ownership block says `crates/engine/src/import.rs` is "chỉ T13" (T13 only).
- `TemplateValues`: `crates/engine/src/vars.rs:724,1109`. `VariableContext`: `vars.rs:1117`. T12 owns `vars.rs`.
- `TemplateValues` in tests: `crates/template/tests/auth_fields.rs:71`, `crates/engine/tests/acceptance_m3/{interpolate.rs:42, precedence.rs:20, sources.rs:226}`.
T1's `cargo clippy --workspace --all-targets --all-features` cannot pass without editing them.
**Fix:** list them in T1 `[file:]` and change the ownership lines to "T1 (field only) → T12/T13".

### F4 (P2) T3 timeout/cancel mechanism cannot meet AC-15.b as written (PLAN:22; CONTEXT:282)
PLAN:22 says to "reset the deadline to the remaining time after each host call" and to classify `Trap::Interrupt` by the `cancelled` flag. With `Limits::default()` (5000 ms) the interrupt fires only at the deadline. A cancel at 50 ms would surface at about 5 s, beyond AC-15.b's ≤ 1 s. `discuss.md:38` intended an epoch *callback*.
**Fix** (T3 contract): `set_epoch_deadline(1)` plus an `epoch_deadline_callback` that runs every 10 ms tick:
- `cancelled()` true → flag `Cancelled`, return `UpdateDeadline::Interrupt`;
- wall clock minus accumulated host time (kept in store data) ≥ `timeout_ms` → flag `Timeout`, return `Interrupt`;
- otherwise return `Continue(1)`.
Also state the lifetime constraint: wasmtime 51 has `Store<T: 'static>` (`store.rs:197`) and requires `'static + Send + Sync` for `epoch_deadline_callback` (`store.rs:1192`) and for linker closures. The frozen signature `host: &mut dyn Host, cancelled: &(dyn Fn() -> bool + Sync)` therefore needs lifetime erasure with a SAFETY comment, as in `crates/script/src/runtime.rs:116-122`. Say this in T3 so the implementer does not change the frozen contract mid-red.

### F5 (P2) T2 validator features ≠ T3 runtime features (PLAN:21-22, CONTEXT:278)
`wasmparser::Validator::new()` accepts GC, threads, exceptions and similar proposals. The runtime, built with `runtime,cranelift,std` (no `gc`, no `threads`), rejects them at `Module::new` (`config.rs:2739-2747`). Such a module installs and approves cleanly, then every call fails with an error that has no `PluginError` mapping.
**Fix:** T2 validates with `Validator::new_with_features(<the WasmFeatures the Runtime's Engine uses>)`. Name that set once in `lib.rs` in T1, or use `wasmtime::Module::validate`. Also: `Config::wasm_threads` does not exist without the `threads` feature (`config.rs:1039`). "No threads" follows from the feature set; T3 must not call it.

### F6 (P3) AC-14 memory classification needs a custom `ResourceLimiter` (PLAN:22)
`StoreLimits` failures are untyped errors: "forcing trap when growing memory…" when growing, and "memory minimum size of N pages exceeds memory limits" at instantiation (`vm/memory.rs:275`).
**Fix:** T3 states a `ResourceLimiter` that wraps `StoreLimits` and sets a `memory_exceeded` flag in store data. Classification reads the flag, not the message.

### F7 (P2) T1 verify filters skip suites the new crate can break (PLAN:18)
- `--test layering m11b::` skips `crate_dependencies_follow_layering` (an unknown crate gives "crate not in the layering matrix") and `ac22b_cargo_deny_licenses_and_bans_pass`.
- `--test i18n_codes m11b::` skips `every_error_code_has_a_key_in_en_and_vi` and `every_warning_code_has_a_key_in_en_and_vi`.
Both binaries are cheap: `cargo metadata` plus file reads.
**Fix:** run `cargo test -p sendrook-engine --test layering` and `--test i18n_codes` unfiltered in T1. Add `cargo deny check licenses bans`, which works offline after the fetch: AC-03.d requires "deny xanh" (deny green) and the gate routes `deny` to T1.

### F8 (P3) `deny.toml` `bans.wildcards = "deny"` vs the new path dependency (CONTEXT:103 AC-03.d)
AC-03.d spells out only the third-party lines. `sendrook-plugin` in `[workspace.dependencies]` must carry `version = "0.1.0"`, as every other path crate does (`Cargo.toml:13-27`); otherwise cargo-deny reports a wildcard path dependency.
**Fix:** add `sendrook-plugin = { path = "crates/plugin", version = "0.1.0" }` to AC-03.d.

### F9 (P3) GATE `test-i18n` lacks `--no-fail-fast` (`M11B-GATE.steps:80-84`)
**Fix:** `cargo test -p sendrook-i18n --no-fail-fast`.

### F10 (P3) T6 clippy does not lint its own test file (PLAN:28)
`runner/plugins_export.rs` sits behind `#[cfg(feature = "fixture")]`, so `cargo clippy -p sendrook-import -p sendrook-engine --all-targets` without `--features fixture` never lints it. T7–T13 pass the flag.
**Fix:** add `--features fixture`.

### F11 (P2) T16 boot IPC call without unit-test default handlers (PLAN:46)
`App.svelte` gains `loadPlugins` at boot. The unit IPC mock throws `engine.internal` for unmocked commands (`app/ui/src/test/ipc-mock.ts:53-55`). The shared `appBackend` (`src/test/app-backend.ts`, used by about 13 test files) and the App-mounting tests (`app-commands`, `layout`, `foundation`, `app-env`, `history-view`, …) have no `plugin_list`. T16 `[file:]` lacks `src/test/app-backend.ts`, and its verify runs only four paths. This is the M11A lesson: new boot IPC calls need harness default handlers.
**Fix:** add `app/ui/src/test/app-backend.ts` (`plugin_list` → empty catalog) to T16 `[file:]`. Run `pnpm -C app/ui test` (full unit suite) in T16 verify, or at least every file that mounts `App.svelte`.

### F12 (P3) vitest file filters silently skip missing files (PLAN:46, 48)
`vitest run a b c` fails only when *no* filter matches. Exposed paths: T16 `src/lib/stores/plugins.test.ts`; T17 `src/lib/template-complete.test.ts`, which does not exist today; and the T0b files `tests/acceptance/m11b/*.test.ts`. If one is misnamed or never written, verify still passes.
**Fix:** prefix the verify with `test -f <file> && …` for each new test file.

### F13 (P3) T18 edits `responsive.js` but does not self-test it (PLAN:50)
**Fix:** add `node tools/fidelity/responsive.js --self-test` (flag at `responsive.js:600`).

### F14 (P3) T15 never runs the app acceptance for AC-30 (PLAN:44)
TZ routes `accept-app` to T15, but T15's verify does not run `--features acceptance --test acceptance_m5a m11b::`.
**Fix:** mirror T11: add `[depends: T0a]` and that command.

### F15 (P3) No test for the engine's `fixture::plugin_wasm` in T1 (PLAN:18)
Every engine, app and CLI test builds plugins through `plugin_wasm` (placeholder substitution, defaults, panic on leftover). T1 tests only the plugin crate's separate `fixture_wasm`. A wrong default shows up in T7 as a confusing red.
**Fix:** add a case to the existing `crates/engine/src/fixture/tests.rs` and run `cargo test -p sendrook-engine --features fixture --lib fixture::` in T1.

## Risks (no plan change required unless noted)

- **macOS JIT / hardened runtime** (CONTEXT:321, 365, 373, 422; T20 "Cranelift + M13 trap"): wasmtime 51 does not use `MAP_JIT`; there is no `MAP_JIT` or `pthread_jit_write_protect` in `wasmtime-51.0.1/src`. So `com.apple.security.cs.allow-jit` alone is very likely insufficient for a signed hardened build; it needs `com.apple.security.cs.allow-unsigned-executable-memory`. The Pulley alternative needs the wasmtime `pulley` feature, which changes AC-03.d's exact feature list. Correct this sentence in the M13 export line and in T20's docs. The app has no signing config today (`tauri.conf.json` bundle), so dev builds, tests and AC-37.c are unaffected `[INFERENCE]`.
- **Build and CI cost:** the CI matrix (ubuntu/macos/windows) builds cranelift and wasmtime three times per OS: clippy all-features, debug `cargo test --workspace`, and `--release --all-features`. Every engine, app and CLI test binary now links wasmtime and cranelift, which adds disk on top of the known 71 GB `target/`. Recommend creating the `Runtime`/`wasmtime::Engine` lazily (`OnceLock` on first plugin call), not in `EngineShared::new`. The hundreds of tests that build an `EngineShared` would then never construct a wasmtime Engine. The plan only says "`EngineShared::new` does not compile".
- **Timing clauses in debug CI:** AC-13.a crate test ([200 ms, 2 s]) and AC-15.b (≤ 1 s) run in CI debug `cargo test --workspace` on three OS with unoptimized Cranelift. The measured window includes the first-call `Module::new`. Suggest warming the module (one prior call) or starting the clock after compile.
- **Advisories:** gate `deny` runs the full `cargo deny check`, advisories included. wasmtime ships monthly security patches, so a new RUSTSEC on 51.x would turn the gate red independently of this phase's code (already noted at CONTEXT:422). Routing to T1 is right; the remedy is `cargo update -p wasmtime` within 51.x.
