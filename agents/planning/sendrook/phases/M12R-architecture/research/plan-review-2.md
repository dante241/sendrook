# M12R plan-review round 2

Base `db3f0b800c60` (HEAD = base). Inputs: revised `M12R-CONTEXT.md` (D1–D31, AC-01..07), `M12R-01-PLAN.md` (T0–T33, TZ), `M12R-GATE.steps`, `M12R-SLICE.steps`, and the four `plan-review-1-*.md` reports. Checks were read-only: grep and `cargo metadata` only, no builds (the disk is tight).

**Verdict: NEEDS-FIX.** There are 2 × P1, 1 × P2 and 2 × P3 new findings. Every round-1 P0/P1/P2 is resolved, or recorded as NEEDS-CONFIRM.

## 1. Round-1 findings: resolution

| Round-1 finding | Status | Where |
|---|---|---|
| verify V1 (no-phase-codes on moved code) | resolved | GATE `git diff -M30% -U0 base`, `+` lines only. The moved/split code has no phase-code comments, except `ai/*tests.rs`, which is renamed whole. |
| verify V2 (runner `fixture` gates, filter 0 tests) | resolved | T2 removes the 44 `runner/main.rs` gates and the `support/mod.rs` gate. The engine dev-dep `sendrook-spec` gets `fixture`. Every filter has the `rg '^running [1-9]'` guard. |
| verify V3 / contracts 6 (pins broken by a task) | resolved | D26. Each pinned test is in the `[file:]` of the task that breaks it. Spot-checked: `acceptance_m1/layering.rs` is in the `[file:]` of T2/T3/T6/T8/T9/T10/T19/T20/T22/T24/T26/T30, and `ac04_c_soap…`/hyper is in T2→T24. |
| verify V4 / contracts 5 (AC-02.c users) | resolved | {mock, test-support} |
| verify V5 (bindings) | resolved | compared against base |
| verify V6 / coverage F2 (rule scopes) | resolved | `ttsr-scopes` prints `layer rules loaded: 7 (want 7) / missing: none` on today's tree |
| verify V7–V9 | resolved | T13 `--no-run` (save_faults/examples/vars). `--features acceptance` is added on check/clippy. `Cargo.lock` is in every manifest task (D23). |
| verify V10 / deps F1 (P0) / F6 | resolved | linear chain T1→T30, no worktree, T0 after T30 (D21/D22) |
| verify V11 / V12 | resolved | msrv step (toolchain 1.98 installed); disk note in the GATE header |
| contracts 1–4, 7–14 | resolved | Checked against code: 9-variant table D31 (`send.rs:413-418,1661`, `session.rs:919,1141,1590-1597,1640`, `export.rs:64`); `GitEnv` and env order; `record_run_record` async (D30); `send_options_for` async Result; `response_snapshot` Result<Arc<>>; `mute_monitor`; `data_dir::start`; `ShellPath` instance |
| contracts 10 / coverage F4 (age) | resolved | D4: age goes to platform (user decision 3) |
| coverage F1/F3/F5 | resolved | D24 L6a/L6b/dev; T33 + D29 scopes; CHANGELOG scanned, PROJECT Key Decision rows exempted |
| coverage F6 | NEEDS-CONFIRM, recorded | D3, D5, D9, D14, D17, D18 and D25 are listed in `USER-REVIEW.md` § M12R |
| deps F2–F5 | resolved | — |

## 2. New findings

### P1. T9 / T15 / T16: the storage filters match 0 tests, so the verify cannot pass

- The verifies are `cargo test -p sendrook-storage secrets`, `… cookies` and `… data_dir`. Each sits behind `2>&1 | tee /dev/stderr | rg '^running [1-9]'` under `pipefail`.
- Today `crates/store` has only `tests/history_store.rs` (+ `history_store/runs.rs`). The only near-match there is `search_does_not_find_masked_secret`, which contains "secret", not "secrets".
- Engine `secrets.rs`, `cookies.rs` and `data_dir.rs` have no `#[cfg(test)]`, no `#[test]` and no doctests, so nothing moves along with the code.
- No T9/T15/T16 contract asks for new storage tests: `[red:]` is `layering/moved.rs`, and `[file:]` lists no `tests.rs`.
- Result: every test binary prints `running 0 tests`, `rg` exits 1, and the verify fails on a correct implementation.
- Fix (either):
  - drop the filter and guard: plain `cargo test -p sendrook-storage` plus the engine `--test secrets|cookies|data_dir` binaries, which exist and have tests; or
  - name the storage unit tests in each contract (e.g. `secrets::tests::memory_store_*`, `cookies::tests::*`, `data_dir::tests::*`) and add them to `[file:]`.

### P1. T17 / AC-05.a: `cycles::ac05_a_*` cannot turn green, not even at TZ

I simulated the module graph that AC-05.a describes:
- edges are `crate::x` / `crate::{..}` references in prod code;
- `lib`/`error` are excluded, as are `#[cfg(test)] mod` blocks and `tests.rs`.

**Today:** one SCC of 26 modules contains history, send, assertions and monitor.

**After the planned cuts:**
- T17: assertions→send moves to paths; history→send (`parent_of`) is removed; history→monitor (`label_in`) is replaced by history→run.
- T18: monitor→report (`diagnostic`) is removed.
- T19–T26: monitor, report, load, mock and ai leave the crate.

What is left is still one SCC of 25 modules: `assertions, auth, chain, config, console, drafts, examples, graphql, headers, history, history_mask, leaks, oauth2, ops, plugins, response, run, scripts, secrets, send, settings, trust, undo, vars, watch`.

It still contains send, history and assertions. Direct evidence:
- `drafts.rs:11 use crate::send::find` together with `send.rs:32 use crate::drafts::current`. This is a 2-cycle that T17 makes worse by putting `parent_of` into drafts.
- `send → history` (`Sending/Seen/Ended`) together with `history → drafts / ops / vars`, while `ops → send::find`.
- `vars ↔ assertions`, and `examples`, `response`, `auth` → send (`percent_encode`).

scout-modules says the 4 named helpers "remove all four cycles". That is only true for the four direct back-edges, not for SCCs. So AC-05 / T17's red test and the TZ gate stay red.

Fix: either
- restate AC-05.a as "the 4 named back-edges are gone" (`history↛send`, `history↛monitor`, `assertions↛send`, `monitor↛history`, plus the AC-05.b fake-source check); or
- give T17 a real cut set (at least `find` → drafts or a lower module, `percent_encode` → a leaf, and splitting `send → history` event types out), re-checked with the same scanner before planning.

### P2. T19 / T22: `async fn` in a `pub trait` fails clippy `-D warnings`

- The contracts for `pub trait MonitorEngine { … async fn save_monitor … }` and `LoadEngine` (`load_plan` / `load_test` are `async` today, see `load.rs:407,503`) use bare `async fn`.
- On a publicly reachable trait, rustc's warn-by-default lint `async_fn_in_trait` fires. The T19/T22 verify clippy and the SLICE/GATE `cargo clippy … -D warnings` then fail.
- The repo has no `#[allow(async_fn_in_trait)]` and no `async_trait`.
- Fix: state in the contract either `#[allow(async_fn_in_trait)]` (with a reason) or `fn …(&self, …) -> impl Future<Output = Result<…>> + Send`.

### P3. T0 / T27–T28 contract wording does not match the code

- `Engine::create_workspace` (`lib.rs:604`), `set_globals` (`config.rs:659`), `delete_items` (`ops.rs:652`) and `restore_deleted` (`ops.rs:711`, returns `Result<WorkspaceTree, EngineError>`) are all `async`. The T0 contract writes them as sync, and `restore_deleted` has no return type.
- `SessionCmd` already lives in model (`protocol.rs:766`). Only `Row`/`Step` (`session/dialect.rs:143,160`, `pub(crate)`) move, so "SessionCmd chuyển sang model" is inaccurate.
- `closed_port`/`EchoServer` are `fixture::ai::*`, not crate-root functions (T2 "hàm gốc giữ tên").

### P3. Verify preamble / msrv target dir

- The `[verify:]` strings rely on the orchestrator to prepend `export CARGO_TARGET_DIR=… CARGO_BUILD_BUILD_DIR=…` (D27) and to run them in bash, because of `set -o pipefail`. Neither is inside the command.
- The GATE msrv step sets no target dir, so it builds a second full artifact set with 26 GB free.

## 3. Checked and OK (no new blocker)

- Runner module names exist for every filter: `mock_`, `plugins_`, `mqtt_`, `soap_`, `spec_`, `git_init`, `mcp_stdio`, `git_`, `monitor`, `load_`, `ai_`, `dialect_`, `kind_skip`, `m8b_skip`.
- Engine test binaries exist: `secrets`, `secrets_send`, `network`, `ops`, `cookies`, `data_dir`, `perf_*`, `history_*`, `i18n_codes`, `workspaces`, `codes_m4c`.
- acceptance features exist: engine `acceptance_m1/m3b/m4r` (`required-features`) and `m4b/m5a` (`cfg(feature)`); app and cli `acceptance` features exist.
- `layering.rs` pins are listed in D26, as are the `acceptance_m1::ac23_a_layering_matrix` subset matrix (T3 already adds engine→process) and the `m11b` wat pin (T2).
- `fixture` uses no `crate::` engine items, only `sendrook_soap::fixture`, so test-support needs no engine dependency.
- Mutable statics today are only those the scouts list. Prod `Command::new` exists only in engine `git.rs`, `transform.rs` and `mcp/process.rs`, git `cli.rs`, and app `shell_path.rs`. The test-only uses are covered by the T7 `[file:]`.
- The `sendrook-workspace` closure has no tokio, so storage→workspace is fine. The cookies jar I/O is separable (AC-02.d is satisfiable).
- The GATE `ac01-no-old-links` hits on today's tree are all in the T1 `[file:]`.
- No test constructs `EngineError::Mqtt*`. App/cli MQTT tests go through `build_app` or the binary, so T30 needs no test edits there.
