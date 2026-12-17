# Plan review 1: verify lens (M12B-mcp-server)

Scope: every `[verify:]` / `[red:]` / `[file:]` in `M12B-01-PLAN.md` and every step of `M12B-GATE.steps`, checked against the repo at `31b03e9d` (= HEAD, so `M12B_BASE` is right). Probes were cargo feature/argument resolution only (`cargo tree`, `cargo test -p no-such-pkg …`), tiny `rustc` lint checks in `/tmp`, and reads. No builds.

Checked and real: package names (`sendrook-model/-storage/-engine/-ai/-mcp/-app/-cli/-i18n`); test binaries `runner`, `leaks`, `layering`, `i18n_codes`, `codes_m4c`, `acceptance_m1` (engine `[[test]]`, `required-features = ["acceptance"]`), `acceptance_m5a` (engine/app/cli, `#![cfg(feature = "acceptance")]`), `m2_model`, `acceptance_m2` (app, cfg acceptance), `run_ipc`, `contract`, `bindings`, `run_cli`. Filters that match tests today: `m2_model ac30_d` (6 tests), `acceptance_m2 new_dependencies`/`contract::`, `codes_m4c m7b::`, `acceptance_m5a m7b::`/`m9b::`/`m12a::` (engine + app), `m7b::` (cli), `m7b::mcp_eras::ac13_j`, `run_ipc settings`. Features: `acceptance` exists on engine/app/cli, `fixture` exists on `sendrook-mcp`. `--features acceptance` across `-p mcp-server -p cli -p app` resolves (at least one package has it). pnpm scripts `check`, `test`, `test:acceptance`, `build` exist. The vitest dirs (`src/lib/{components/assistant,components/settings,stores,i18n}`, `src/dev`) exist, and so do the acceptance files `m4r/{settings,fixture}.test.ts`, `m12a/`, `m12a/settings.test.ts`. Fidelity: `compare.py --evidence/--screens/--hash`, `responsive.js --check/--evidence/--self-test` exist, and the `assistant*`/`settings-assistant*` responsive ids exist. The three steps match the M12A gate. The GATE has no `&&` chains, and every cargo test step uses `--no-fail-fast`. Toolchain `1.98` and `cargo-deny` are installed. `gate_run.py` runs each step with `bash -eo pipefail`.

Technical risks checked, no finding:
- Locked versions: hyper 1.12 / hyper-util 0.1.21 (`http1` + `TokioTimer` + `header_read_timeout` available), ring 0.17.14, base64 0.22, tokio 1.54.
- No new external dependency. `ring` is already in the tree (`http`, `auth`), so licences and bans are unchanged. The workspace key carries `version = "0.1.0"`, so `wildcards = "deny"` is satisfied.
- `ring::constant_time` is `#[deprecated]` in 0.17.14, so under `-D warnings` the local xor-fold helper of D5 is the right choice.
- The hyper features `server`/`http1` are crate-level, as in mock and test-support, so `no-new-workspace-deps` holds.
- `EchoServer`, `MemoryStore`, `OneStore`, `UnavailableStore` and `pub mod leaks` exist.
- `layering/spawns.rs` only bans child processes.

Verdict: **NEEDS-FIX**. 3 × P0, 2 × P1, 5 × P2, 5 × P3.

## P0

**V1: PLAN T1 (line 15) uses `--features fixture` on `sendrook-engine`, which has no such feature.** M12R T2 (`49debeff`) removed it. Probe: `cargo tree -p sendrook-engine --features fixture` → `error: the package 'sendrook-engine' does not contain this feature: fixture`. `cargo … -p sendrook-model -p sendrook-storage -p sendrook-engine --features fixture` → `none of the selected packages contains this feature`. Both the `runner mcp_settings::` test and the `clippy` command of T1 fail before compiling. `engine_red` would then see a "red" that only comes from the CLI error, and verify can never pass. Fix: `cargo test -p sendrook-engine --test runner mcp_settings::`. For clippy, use `cargo clippy -p sendrook-model -p sendrook-storage -p sendrook-engine --all-targets -- -D warnings`.

**V2: PLAN T2 (line 17) has the same problem.** `cargo test -p sendrook-engine --features fixture --test runner masked_read::` and `cargo clippy -p sendrook-engine -p sendrook-ai --all-targets --features fixture` both error out (ai has no features). Fix: drop `--features fixture` from both commands.

**V3: GATE `accept-engine-runner` (line 32) breaks twice.**
- It uses `--features fixture` (see V1).
- It passes two positional filters (`… mcp_settings:: masked_read::`). Probe: `error: unexpected argument 'masked_read::' found`, because cargo takes one `[TESTNAME]`.

Fix: `cargo test -p sendrook-engine --test runner --no-fail-fast -- mcp_settings:: masked_read::` (libtest accepts several filters after `--`).

## P1

**V4: PLAN T2 verify `! rg -q '\bmask_leaks\b' crates` and GATE `no-mask-leaks-left` (line 127) fail on a file T2 does not own.** `crates/engine/tests/acceptance_m5a/m12a/mod.rs:36` has the doc line ``(`context::mask_leaks` is crate-private: lib test)``. That file is not in T2's `[file:]` and has no owner. Fix: add `crates/engine/tests/acceptance_m5a/m12a/mod.rs` to T2 `[file:]` with "rewrite the AC-09.f row to `leaks::mask_text` (engine test `leaks.rs`)". Side note: `crates/ai/src/context/tests.rs` has 5 `ac09_f_*` tests (lines 10/18/24/33/42), not the 4 that PLAN T2 and AC-32.c state. Move all 5, or name the one that is dropped.

**V5: GATE `no-cors-in-mcp-server` (line 149) will be red on the phase's own tests.** AC-08.c ("no response has a header starting `access-control-`") is a clause of T6, whose red tests live in `crates/mcp-server/src/listen/tests.rs`. T4 may assert the same on `answer_http` in `crates/mcp/src/server/tests.rs`. The literal `access-control-` in those tests matches `rg -qi 'access-control-' crates/mcp-server/src …`. Fix: `! rg -qi -g '!**/tests.rs' -g '!**/tests/**' 'access-control-' crates/mcp-server/src crates/mcp/src/server.rs crates/mcp/src/server`.

## P2

**V6: PLAN T12 (line 37) and T13 (line 39) verify T0's files without depending on T0.** T12 runs `tests/acceptance/m12b/{card,activity,ask}.test.ts`. T13 runs `m12b/{settings,i18n}.test.ts`. Both have `[depends: T10]` / `[depends: T12]`. If T0 is not done, vitest reports "No test files found" and the task burns its 3 verify attempts. Today the ordering only works implicitly: T10's `[file: app/src-tauri/tests/]` overlaps T0's `app/src-tauri/tests/acceptance_m5a/m12b/`, so `engine_ready` holds T10 while T0 is in progress. Fix: add `T0` to the `[depends:]` of T12 and T13, and narrow T10's `app/src-tauri/tests/` to the files it edits, or keep the overlap on purpose and state it.

**V7: PLAN T15 (line 43) does not depend on T9, which edits `locales/{en,vi}/cli.ftl`.** The fidelity source hash covers `app/ui/src` + `locales` (`compare.py --hash`, `src_hash`). T9 runs alongside T10 and is not an ancestor of T15 (chain T8→T10→T12→T13→T14→T15). If T9 lands or is re-fixed after T15 captures, the gate steps `fidelity`, `responsive` and `responsive-assistant-screens` go red as "stale capture". The PLAN line itself says "sau nó không task nào sửa … locales". Fix: `T15 [depends: T14, T9]`. T11 does not edit `app/ui/src`, so it is fine.

**V8: `tokio::time::pause` with a live hyper listener risks flaky T6 tests (AC-20.d, CONTEXT line 180).** Under paused time the runtime auto-advances to the next timer whenever it waits on real socket I/O. hyper's `header_read_timeout` (30 s, `TokioTimer`) and keep-alive timers can then fire at once and drop the test's connection. That is the same shape as the known `m7b::mcp_eras::ac13_j` timing flake. Fix (add to the T6 Hợp đồng / clause):
- `CLIENT_SEEN_MS` is measured with `tokio::time::Instant`.
- The test does every HTTP exchange first, with connections closed, then `pause()` + `advance(600 s)`, then reads `status()`.
- Alternative: the clock is a field of `McpServer`, settable in tests.

**V9: the `touch crates/i18n/build.rs` in the verify of T1, T9, T12, T13 and in GATE `test-i18n` (line 167) forces a rebuild of engine and everything downstream.** `sendrook-engine` depends on `sendrook-i18n`. After every touch, the next cargo call in `target/build-dir` reruns the i18n build script and recompiles engine, ai, mcp-server, app and cli. This hits T11, which runs alongside T12, and the later GATE steps `test-release` / `bindings-unchanged`. KNOWLEDGE needs the touch only after squash-merging engine worktrees. This phase uses no worktree (D20), and `build.rs` already emits `rerun-if-changed` on `locales/` and each `locales/<lang>/`. Fix: drop the `touch` from the task verifies and keep it only in GATE `test-i18n`, moved after `bindings-unchanged`. Alternatively, run the i18n tests with their own build dir (already the case through `unset CARGO_BUILD_BUILD_DIR`) without touching the shared source file.

**V10: T0's app `ipc.rs` (AC-23–AC-25) cannot compile on the T3 skeleton, but T0's rule says files are only `mod`-ed once they compile on the T3 skeleton (PLAN line 14).** The fixture needs `AppOptions.mcp = McpAppOptions {…}` (CONTEXT line 33), which T10 creates. Either the app ipc suite never gets wired (AC-23–AC-25 lose their acceptance tests), or T0 stays blocked until T10. Fix: state in T0 that `app/…/m12b/ipc.rs` (and any `support.rs` part that builds `AppOptions`) is `mod`-ed after T10, and give T10's verify the compile check (`cargo clippy -p sendrook-app --all-targets --features acceptance` already compiles it).

## P3

**V11: T3 skeleton vs `clippy -D warnings` (PLAN line 19).** A `todo!()` body with named parameters raises `unused_variables`. Probe on rustc 1.100: `pub fn a(&self, x: u8) -> u8 { todo!() }` gives `warning: unused variable: x`, including in async fns. Private fields that are stored but not yet read raise `dead_code`. M12A's skeleton used a module-level `#![expect(unused_variables, reason = "skeleton: …")]` that each implementing task removes. Fix: say so in T3; T4–T9 remove the `expect` per module.

**V12: GATE `no-phase-codes-in-comments` (line 235) scans `crates/*/tests`.** The M12A acceptance suites carry clause tables in `//!` (`| AC-15.a | … |`, e.g. `acceptance_m5a/m12a/artifacts.rs:8`). If T0 copies that style, or T2 carries the `//! - AC-09.f:` doc line into `leaks.rs`, the gate goes red. Fix: in the T0 and T2 text, state "no AC/phase codes in comments; clause ↔ test mapping lives in the test names".

**V13: GATE `ai-not-on-mcp-server` (line 77) can pass when it should fail.** `! cargo tree … | rg -q '^sendrook-mcp-server '` passes if `cargo tree` errors. It also passes if `rg -q` exits early on a match and cargo then dies on a closed pipe: under `pipefail` the non-zero pipeline status gets negated to 0. Fix: `out=$(cargo tree -p sendrook-ai -e normal --prefix none)` then `! rg -q '^sendrook-mcp-server ' <<<"$out"`.

**V14: PLAN T1 verify uses `--all-features` per task (`cargo test -p sendrook-model --all-features --lib`).** `.omp/rules/rust-tests.md` says "Never `--workspace` or `--all-features` per task", and PLAN line 3 says the same. Fix: `--features specta,gen` (the set the app uses), or no features if the tests need none. The same applies to GATE `accept-model`, which is optional there.

**V15: cold build and timing.** `target/` does not exist (`ls target` → missing), so T1's first verify is a cold build of model, storage and engine. GATE `msrv` (`target/msrv`, "kept between runs") is cold as well. There is 119 GB free, which is enough. Plan the first engine verify and TZ with that in mind.

AC-24 (`ask_timeout 300 ms`) and AC-07.d/f (free port picked, then re-bound) can be timing-sensitive under parallel `run_ipc`. `stop()` must await the accept task before returning, so the port is free when the test re-binds. If a flake appears, run it alone first, as with `ac13_j`.
