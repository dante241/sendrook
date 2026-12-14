# M8B plan review 1: verify lens (`[verify:]`, `M8B-GATE.steps`, technical risks)

Reviewed 2026-12-14 against `M8B-01-PLAN.md`, `M8B-GATE.steps`, `M8B-CONTEXT.md` (AC-04, AC-28, D1, D8, D17, D23), `research/scout-{mqtt,soap,kinds-ui}.md`, `.cache/ckit/m8a-gate.sh`, `M8A-01-PLAN.md`, `.omp/rules/rust-tests.md`, `agents/KNOWLEDGE.md`, and the repo at `M8B_BASE` (`d383051`, = HEAD).

**Verdict: NEEDS-FIX** (2 P1, 4 P2, 5 P3).

## What I checked and found correct

- **Package, binary, filter and feature names.** Every package (`sendrook-{model,workspace,http,engine,cli,import,app,soap,i18n}`) exists or is created by T1. Every test binary already exists: `m3_model`, `acceptance_extra`, `codes_m4c`, `layering`, `runner`, `send_transport`, `run_cli`, `run_ipc`, `bindings`, `contract`, `acceptance_m2`, `acceptance_m5a`. Every existing filter has a module: runner `dialect_seam`, `kind_skip`, `export_kinds`, `graphql_send`, `session_history`, `session_*`; run_ipc `rpc_ipc`, `session_live`. T1 adds every new module line, and the runner ones sit behind `#[cfg(feature = "fixture")]`, so `clippy --all-targets` without `fixture` (T4) still compiles. `acceptance_m5a` of engine/cli/import/app carries `#![cfg(feature = "acceptance")]`, and every acceptance command passes `--features acceptance`.
- **UI commands.** `check` = `svelte-check`, `test` = `vitest run` (`include: src/**/*.test.ts`), `test:acceptance` = `vitest run --config vitest.acceptance.config.ts`. All 21 existing UI test files and dirs named in T18–T21 exist.
- **Env.** `CARGO_TARGET_DIR`/`CARGO_BUILD_BUILD_DIR` match M8A. The i18n runs use only `CARGO_TARGET_DIR` plus `touch crates/i18n/build.rs` (KNOWLEDGE l.76). `test-workspace` clears the stale `build/sendrook-*` dirs (KNOWLEDGE l.74). The accept steps and `test-workspace` use `--no-fail-fast`. Each gate step is a fresh `bash -eo pipefail`, so env does not leak between steps.
- **rumqttc 0.25.1, probed in a scratch crate.**
  - With `default-features = false` it pulls only `fixedbitset`, `flume` (→ `spin`, `lock_api`, `scopeguard`), `tokio` (rt, macros, io-util, net, time; a subset of the workspace set), `tokio-util`, `tokio-stream`, `futures-util`, `log`, `thiserror 2`, `bytes`. Of these, only `fixedbitset`, `flume` and `rumqttc` are new to `Cargo.lock`, so the `lock-allowlist` expectation of 4 names (with `sendrook-soap`) is right.
  - All 8 `disallowed-types` paths resolve. Using `rumqttc::v5::AsyncClient` or `rumqttc::MqttOptions` is rejected. The `rumqttc::(v5::)mqttbytes::…::check` codec stays allowed. Crates that do not load rumqttc ignore the paths silently: clippy 0.1.100 warns only for unresolvable paths in loaded crates.
- **quick-xml.** 0.42.0 has `Attribute::normalized_value(&self, XmlVersion)` (`unescape_value` is deprecated) and `NsReader::read_resolved_event`, with `default = []`. The only other user is `plist`, which uses the default features, so no `async-tokio` and no tokio reaches `sendrook-soap`.
- **Licences.** `deny.toml` allows them (rumqttc Apache-2.0, flume "Apache-2.0/MIT", fixedbitset MIT OR Apache-2.0).
- **Layering.** `layering.rs::violations` skips dev edges, so a dev-dep `sendrook-soap` in cli/app does not break AC-04.c.
- **Gate vs M8A.** The gate keeps every M8A step. It splits `deps-fixture`, folds `clean-build-scripts` into `test-workspace`, and replaces `root-cargo`/`http-layering-untouched` with the rumqttc and `http-deps-unchanged` checks. `screens.json` holds exactly 6 `"phase": "M8B"` entries in the format `no-m8b-masks` greps. The base sha is HEAD.

## P1: blocks coding

### P1-1 · PLAN T1 (l.18) · `sendrook-soap = { path = "crates/soap" }` makes `cargo deny check` fail (T1 verify, `layering`, gate `deny`)

`deny.toml` has `[bans] wildcards = "deny"`, and no workspace crate sets `publish = false`. cargo-deny treats a path dependency without a version as a wildcard. That is why every other `sendrook-*` entry in `[workspace.dependencies]` carries `version = "0.1.0"`.

I reproduced it with cargo-deny 0.20.2 on a two-crate workspace using `b = { path = "b" }` + `b.workspace = true`: `error[wildcard]: found 1 wildcard dependency … bans FAILED`. The scout-mqtt deny probe missed it because it ran on a standalone spike package.

Everything that runs deny fails on that line:
- T1's `cargo deny check`;
- `layering.rs::ac22b_cargo_deny_licenses_and_bans_pass`, which runs in T1 and T12 `--test layering` and in `test-workspace`;
- gate `deny`.

**Fix.** In PLAN T1 (and CONTEXT › SOAP crate, if it quotes the line), write `sendrook-soap = { path = "crates/soap", version = "0.1.0" }`. In `crates/soap/Cargo.toml`, use `version.workspace = true` + `license.workspace = true`, like the other crates. The `license` field is AR-112, and cargo-deny also rejects an unlicensed crate.

### P1-2 · PLAN T3 (l.22) vs T18 (l.52) · T3's `pnpm -C app/ui check` cannot pass: `method.ts` `KINDS` belongs to T18

T3 regenerates `bindings.ts`, after which `RequestKind` gains `"mqtt" | "soap"`. `app/ui/src/lib/ui/method.ts:28` declares `const KINDS: Record<Exclude<RequestKind, 'http'>, …>` with 6 keys, so `svelte-check` reports missing properties `mqtt`, `soap`. T3 does not own `method.ts`: T18 does, and T18 depends on T3.

The same red hits every task between T3 and T18 that runs `pnpm check`:
- T0b (depends T1/T3/T5/T6, not T18);
- T20 (depends T3 only).

The M8A precedent put `app/ui/src/lib/ui/method.ts` in T3's `[file:]`.

**Fix.**
- Move `app/ui/src/lib/ui/method.ts` (the `KINDS` entries `mqtt: ['m-stream', 'MQTT']`, `soap: ['m-other', 'SOAP']`) from T18 to T3's `[file:]`.
- Keep the `kindLook` pins in T18's `kinds-m8b.test.ts`.
- Update the D27 ownership line in the plan header.

## P2: should fix

### P2-1 · PLAN T4 (l.24) · codec items are dead code until T7, so `clippy -D warnings` fails in T4 and in every engine clippy until T7 merges

The contract makes `read`, `write`, `PacketIds` and `MQTT_MAX_PACKET` `pub(crate)`. Nothing in the non-test lib calls them until T7: the T5 broker uses `rumqttc::mqttbytes` directly, and the T1 skeleton is "type rỗng". `cargo clippy -p sendrook-engine --all-targets -- -D warnings` builds the lib target, where rustc reports `function read is never used`.

So T4's own verify fails. After T4 merges, so do the engine clippy runs of T5, T6, T11, T14, T15 and T16, until T7 lands.

The obvious local fix creates a second trap. Putting `#[expect(dead_code)]` in `codec.rs` would make T7 red (`unfulfilled_lint_expectations`), but T7 does not own `codec.rs` (D27: T1 → T4). The same applies to any T1 seam that stays unconstructed until T7: `Dialect::Mqtt`, `WsOut::Binary`, `Kind::Mqtt`.

**Fix.**
- T4 opens `codec.rs` with `#![expect(dead_code, reason = "the MQTT dialect is the only caller")]`.
- Ownership of `session/mqtt/codec.rs` becomes T1 → T4 → T7, with T7 removing the attribute.
- Add a note to T1 that every seam not constructed before T7 carries the same `expect`, which T7 removes.

### P2-2 · PLAN T1 (l.18) · T1 edits engine and import runtime code and old acceptance pins, but its verify runs none of those suites

T1 rewrites:
- `send.rs` `prepare` (`Prepared.{mqtt, soap}`, `SendScope.get`), `session.rs`, `session/{dialect,socketio,graphql_ws}.rs`, `grpc/run.rs`, `mcp.rs`, `export.rs`, `vars.rs`, `leaks.rs`, `history_mask.rs`;
- `crates/import/src/export/har.rs`;
- the pins in `crates/engine/tests/acceptance_m5a/{m7a/workspace.rs, m7b/format.rs, m8a/format.rs}` (AC-02.g, AC-22.g).

Its verify runs only `codes_m4c m8b`, `layering`, model, workspace, `cargo check` and clippy. The acceptance pins only compile and never run (they need `--features acceptance`). A regression in `prepare` or the shared pump would surface only at TZ, in files whose owner has already finished.

**Fix.** Append to T1 `[verify:]`, one filter per command:
- `cargo test -p sendrook-engine --features acceptance --test acceptance_m5a format`
- `… --test acceptance_m5a m7a::workspace`
- `cargo test -p sendrook-engine --lib`
- `cargo test -p sendrook-engine --features fixture --test runner session_`
- `… --test runner dialect_`
- `… --test runner sio_session::`
- `cargo test -p sendrook-import`

### P2-3 · PLAN T7/T9/T10 (l.30, 34, 36) · edits to the shared session loop are verified only on MQTT plus a subset of the old dialects

All three tasks touch code that other dialects share:
- T7 changes `session.rs` (`Conn::Stream`, `pump_stream`, `WsOut::Binary` in `pump`), the code shared with WS, SIO and graphql-ws. Its verify runs `mqtt_connect`, `--lib session::mqtt::` and `dialect_seam::`, but not `session_` (ws/sse/history), `sio_session::` or `gql_subscription::`. M8A's seam task ran `dialect_seam::` + `session_`.
- T9 changes the reconnect and keep-alive path in `session.rs`. It runs `session_` but neither `dialect_seam::` nor `sio_session::` (SIO reconnect). It also owns `session/mqtt/tests.rs` (in `[file:]`), yet never runs `--lib session::mqtt::`, so its own unit tests are not part of its verify.
- T10 changes `session/history.rs`, which every dialect uses. It runs `session_history` but not `dialect_history::` (M8A T8 ran both).

**Fix.**
- T7 add `… --test runner session_`, `… --test runner sio_session::`, `… --test runner gql_subscription::`.
- T9 add `cargo test -p sendrook-engine --lib session::mqtt::`, `… --test runner dialect_seam::`, `… --test runner sio_session::`.
- T10 add `… --test runner dialect_history::`.

### P2-4 · PLAN T0a/T0b (l.14, 16) · the acceptance writers' verify skips half of what they write

- **T0a.** Clippy runs only `-p sendrook-engine`. M8A T0a ran `cargo clippy -p sendrook-engine -p sendrook-cli -p sendrook-import --features acceptance --tests -- -D warnings`, so the cli/import `m8b/` files reach clippy first at gate `clippy`.
- **T0b.** `pnpm -C app/ui check` does not cover `app/ui/tests/acceptance` at all: `tsconfig.json` `exclude: ["tests/acceptance"]`. The 5 UI files T0b writes are never loaded before TZ.

**Fix.**
- T0a: restore the 3-package clippy line from M8A.
- T0b: add `pnpm -C app/ui exec vitest list --config vitest.acceptance.config.ts tests/acceptance/m8b` (vitest 5 collects each file, so imports and syntax fail fast, without running the red tests).

## P3: nits

- **P3-1 · GATE `rumqttc-client-banned` (l.79–80).** `rg -c` counts lines, so a valid `clippy.toml` with the 8 paths in a one-line array, or 4 lines with two paths each, fails, while 8 lines that repeat one path pass. **Fix:** `test "$(rg -o 'rumqttc::(v5::)?(EventLoop|MqttOptions|AsyncClient|Client)\b' clippy.toml | sort -u | wc -l)" -eq 8`.
- **P3-2 · GATE `rumqttc-features-off` (l.71–73).** `! cargo tree … | rg -q …` passes vacuously when `cargo tree` itself errors, because the pipeline status is rg's 1. `rumqttc-engine-only` catches that today, but the step is not self-sufficient. **Fix:** `out=$(cargo tree -e features -i rumqttc) && ! printf '%s' "$out" | rg -q 'rumqttc feature "(default|use-rustls|use-native-tls|websocket|proxy|url)"'`. The same shape fits `deps-fixture-*` and `deps-tls`.
- **P3-3 · GATE `test-i18n` (l.37–40).** It relies on the caller not having `CARGO_BUILD_BUILD_DIR` exported; M8A used `env -u`. **Fix:** add `unset CARGO_BUILD_BUILD_DIR` as the step's first line.
- **P3-4 · PLAN T1 `[file:]` (l.18).** D23 requires `mqtt: None, soap: None` in every `Request {…}` literal, but `[file:]` omits about 45 files listed by `rg -l 'socketio: None' crates app/src-tauri`. Examples:
  - `crates/import/src/{curl,har,insomnia,openapi,postman,bruno/map}.rs`;
  - `crates/engine/src/assertions.rs`;
  - the `crates/cli/tests/**` files;
  - `app/src-tauri/tests/run_ipc/dialect_ipc.rs`, `trust_ipc_support/team.rs`;
  - `crates/template/tests/*`;
  - `crates/model/tests/{edit_scripts,m1_logic,m3b_model,model_serde}.rs`;
  - `crates/engine/tests/acceptance_m5a/{m7a,m7b}/model.rs` (these also hold `op_id: None` `SessionMessage` literals).

  This is the same class as M8A P1-1. **Fix:** list them, or write "+ every file from `rg -l 'socketio: None|op_id: None' crates app/src-tauri`" in `[file:]`.
- **P3-5 · PLAN T11/T16/T18 verify.**
  - T11 changes `skipped_kind`/`run_scoped` and `export.rs`, which existing `rpc_skip::`/`dialect_skip::` pin; add both filters.
  - T16 changes `export.rs`/`export_collection.rs`; add `… --test runner export_kinds::`.
  - T18 lists `sio-kinds.test.ts` in `[file:]` but never runs it; add `pnpm -C app/ui exec vitest run src/lib/components/protocols/sio-kinds.test.ts`.

## Not findings (risks checked)

- **Stack depth.** T14 boxes the WSDL loop, and the header trap covers `open_session`/`prepare`. Every verify runs in debug, where the overflow shows.
- **Test-binary count rule (AC-28.c).** The only new target is `sendrook-soap`'s lib-test/doctest target, which AC-28.c explicitly allows. No `tests/*.rs`, `tests/*/main.rs` or `[[test]]` is added, and the gate pathspecs catch a new `crates/soap/tests/*.rs`.
- **Specta.** T1 changes specta types (`RequestKind`, `Request`, `SessionMessage`), so `--test bindings` is red from T1 until T3 regenerates the bindings. No task between them runs `--test bindings`. New optional fields come out as `?:`, so existing TS literals stay valid; only `KINDS` breaks (P1-2).
- **macOS.** The rcgen `localhost` TLS and `127.0.0.1` fixtures follow the existing `fixture::Server` precedent. Nothing in rumqttc's no-default build is platform-specific.
