# Plan-review 1: lens `contracts` (Hợp đồng · Mệnh đề + luật)

Verdict: **NEEDS-FIX**. 4 P1 and 12 P2 below. Every point was checked against code at `db3f0b8`; nothing here is inferred. Line refs: CONTEXT = `M12R-CONTEXT.md`, PLAN = `M12R-01-PLAN.md`.

## P1: a contract or clause that cannot hold or contradicts the code

1. **AC-06.c and the T30 contract: "proto-mqtt không tokio (cây resolve)" cannot hold** (CONTEXT:89, PLAN:91). `rumqttc 0.25.1` declares `tokio` (rt, macros, io-util, net, time) as a non-optional dependency. Cargo.lock also lists tokio, tokio-stream and tokio-util for rumqttc, so `default-features = false` does not remove it. `FORBIDDEN_IN_PURE` only looks at direct deps (`layering.rs:231-255`), so the `("sendrook-proto-mqtt","tokio")` entry would pass. The "cây resolve" (whole resolve tree) part of AC-06.c will always be red.
   Fix: drop the transitive no-tokio clause for proto-mqtt (L3 crates grpc and mcp already use tokio). Keep "no direct tokio".
2. **AC-01.d "cùng lớp chỉ cho L1/L2" contradicts the end-of-phase `allowed()`** (CONTEXT:48 vs CONTEXT:110). `sendrook-app → sendrook-platform` and `sendrook-cli → sendrook-platform` are L6 → L6 edges. The `ac01_d_edges_point_inward` test written in T1 turns red from T6 onward, and the slice gate after T7 catches it.
   Fix: allow L6 → `platform`, or exclude composition roots from the same-layer rule.
3. **The T27 capability table does not match today's code** (PLAN:85; T28 sweep PLAN:86).
   - **Grpc/Mcp:** the contract gives them `one_shot_send` "theo send.rs:413-418". That match actually REJECTS Grpc and Mcp (Websocket/Sse/Grpc/Mcp/Socketio/Mqtt → `SendKindUnsupported`).
   - **Graphql reconnect:** the contract lists Graphql under `reconnect_default`, but `session.rs:1596` has `RequestKind::Graphql => false`. Graphql also ignores `realtime.reconnect`, which a single bool cannot express.
   - **Graphql query vs subscription:** "Graphql query" and "Graphql-sub" cannot be split by `const fn capabilities(self)` on `RequestKind`; that needs `is_subscription(&Request)`.
   - **Export:** `export.rs:64` allows Sse, unlike `send.rs:413`.
   As a result, `capabilities_match_today` cannot be written from the contract, and the T28 sweep would change behaviour.
   Fix: give the exact value of each of the 6 flags for each of the 9 variants, and name which call sites keep a per-request check.
4. **The T5 `GitCommand` cannot carry today's git environment** (PLAN:29).
   - Today `Cli::command` does: set `PATH`, then `env_remove(REMOVED_ENV)` (GIT_DIR, GIT_WORK_TREE, GIT_INDEX_FILE, …), then `FIXED_ENV`, then `env`, then `stdin(null)` (`git/src/cli.rs:98-110`).
   - `GitCommand { env: &[(String,String)], .. }` has no field for removals, `FIXED_ENV` or stdin, and the contract does not say which side applies them. If the spawner leaves them out, GIT_DIR is inherited and git operates on the wrong repository.
   Fix: list the env-op order in the contract, or pass `&[EnvOp]`.

## P2: a red test needs a name that is missing or wrong in the contract

5. **T2 / AC-02.c: the fixture uses hyper `server`.** `fixture/ai.rs:20-21` uses `hyper::service`, `hyper_util` and `http_body_util`, so `sendrook-test-support` needs a normal hyper dep with the `server` feature.
   - The existing `only_the_engine_has_a_normal_hyper_dependency_with_server` test fails at T2.
   - AC-02.c ("chỉ sendrook-mock") is false at the end of the phase.
   - The T2 dependency list also omits `rumqttc` (`fixture/mqtt.rs:17`) and `sendrook-spec/fixture`. Today the engine's `fixture` feature turns that on, and `runner/mock_*.rs`, `runner/spec_*.rs` and `acceptance_m5a/m9a|m9b/support.rs` import `sendrook_spec::fixture`.
6. **Existing tests that break as `allowed()` grows, with no task taking them on:**
   - `ac04_c_soap_in_the_layering_matrix_used_by_the_engine_only` (users of soap == [engine]) breaks at T2.
   - `m11b::ac03_b_engine_has_wat_only_as_an_optional_fixture_dependency` breaks at T2: wat leaves the engine and the feature is deleted.
   - `ac01b_only_the_engine_uses_store` breaks at T9/T10, when test-support and platform depend on storage. T8's "giữ ý" (keep the intent) contradicts CONTEXT:110.
7. **The table header differs between AC-01.b and T1.** AC-01.b (CONTEXT:46) has `| Crate | Được phép phụ thuộc |`; T1 (PLAN:15) has `| Crate | Lớp | Được phép phụ thuộc |`. The parser is not pinned to one of them.
8. **AC-01.d "khớp danh sách lớp trong AR-01" (matches the layer list in AR-01) cannot be checked mechanically.** AR-01 as written in quyết định 1 has no soap and no test-support, lists `mcp-server` (not a crate) and `monitor+schedule+report`, and has no parse format. `LAYERS` in T1 differs from it.
9. **AC-01.g, AC-01.h and AC-01.i are not machine-checked by the gate.**
   - `ac01-new-rules` only counts the AR-06/07/08 rows. AR-01/03/80 and the platform seam table go unchecked.
   - `ac01-no-old-links` leaves out `CHANGELOG.md`.
   - `ac01-ttsr` runs `omp ttsr list` and always exits 0. Nothing asserts the 7 layer rules.
10. **Luật trích (rule quotes):**
    - Quyết định 7 (a source of AC-01) is not quoted verbatim.
    - D4 (`auto`) puts `AgeFileStore`/`FallbackStore` in storage, against user quyết định 3 ("age fallback nằm ở crate platform"). The AR-80 rewrite "theo quyết định 3" would then contradict the code. D4 should be marked NEEDS-CONFIRM, or AR-80 should state D4.
11. **Signatures that do not match the code:**
    - **T17 `record_run_record`:**
      - It is declared sync, but `insert_monitor_run` is `async` (blocking pool).
      - On "history off", monitor today swallows the `Err` (`monitor.rs:141-146`), while `run_history_list` and `record_load_run` propagate it.
      - AC-05.c bans an item named `run_store`, but `run_history_list` (stays in the engine) and `record_load_run` (in `LoadEngine`, T22) use it. No facade (T21) covers that.
    - **T25 `send_options_for(&self,&UserSettings) -> SendOptions`:** the real function is `async fn send_options(..) -> Result<SendOptions, EngineError>` (`network.rs:32`).
    - **T25 `response_snapshot -> Option<ResponseSnapshot>`:** the real API returns `Result<Arc<ResponseSnapshot>, EngineError>`, and `ai/context.rs:55` passes `SnapshotMissing` up. An `Option` loses that error code.
    - **T20 names:** `write_junit` and `write_html` do not exist; the real names are `run_junit`, `run_html` and `write_run_report`. The contract also omits `call_error_json`, `run_error_json`, `load_json`, `load_html` and `default_*_path`. `ReportKind` lives in `sendrook_model`.
    - **T19 `MonitorEngine`:** omits the public `mute_monitor` (`saved.rs:92`).
    - **T24 `Mocks`:** omits `mock_start` (`mock.rs:150`), which `acceptance_m5a/m9b` uses but is not in T24's [file:] list.
    - **T16 `start(default, setting, pending: Option<&Path>, fs: &dyn DataDirFs, save)`:**
      - Today `start(&SharedOptions, &mut UserSettings)` changes the settings in place.
      - `PendingDataDir{target: None}` (move back to the default folder) cannot be expressed as `Option<&Path>`.
      - `fs` is an `Option` today.
    - **T6:** the free functions `shell::login_path_prefetch()` / `command_path()` take no arguments, but the cache is supposed to live in a `ShellPath` instance "không static". Without a static there is nowhere to keep the cache; pick one.
    - **Broken callers outside [file:]:**
      - T5 changes `Cli::new`, which breaks `acceptance_m5a/m10/{git_lib,support}.rs`. `Cli` also derives `PartialEq, Eq, Debug`, which an `Arc<dyn GitSpawner>` field breaks.
      - T14 removes the `HistoryStore` re-export, which breaks `history_api.rs`, `history_limits.rs` and `history_limits_support/mod.rs`.
12. **T15 / AC-02.d is vacuous on `std::fs::`.** `cookies.rs` contains `use std::fs;` and `fs::read`, but never the string `std::fs::`. The only hit is `write_atomic` at `cookies.rs:367` in `cookies_export`, which writes to a path the user picks and is not covered by the `CookieFiles` port. Either the red test is wrong, or the move is incomplete.
13. **The T27/T30 seam is incomplete.**
    - `LiveProtocol` has no way to supply the handshake timeout and its error. `session.rs:765` builds `MqttConnackTimeout{ms}` in engine code, yet AC-07.h and T30 require byte-identical `mqtt.*` codes.
    - The `LiveProtocol`/`SetupCx` signatures exist only in `scout-protocols §4`, not in the CONTEXT or T27 contract. The T27 red test needs a fake impl, so it needs them.
14. **APIs that the T0 black-box tests need are not named.**
    - AC-02.f/g need `Engine::secret_set(scope, key, value)` (async), a workspace with a secret global `token` and the `ws_id`. `MemoryStore::get` is the `SecretStore` trait method and returns `Result<Option<String>>`.
    - AC-04.c needs `EngineShared::new` + `Engine::with_shared`, and `delete_items` → `DeleteReceipt.undo`.
    - AC-06.f needs `Engine::open_session(tab_id, id, ctx, events, cancel)`.

## P3: lower priority

15. **AC-07.i pathspec.** The text (CONTEXT:104) lacks `:(glob)`, which the gate has. Without it, a plain git pathspec `*` also matches `/`, so the new `layering/*.rs` files would be flagged.
16. **Test-name prefixes collide.** Old `ac02_a_git_*`, `ac02_b_*`, `ac04_c_soap_*` and `m11b::ac03_*` share prefixes with the M12R clause codes. The `ac02_`/`ac03_`/`ac04_` filters and ship's clause attribution would mix them in.
17. **Visibility of `EngineShared.ids`.** `sendrook-monitor` needs it after T19 (`monitor.rs:100`); the contract does not say.
18. **T10 `stores_for_mode`** drops the injectable `os` closure that the cli unit tests use (`main.rs:999-1008`).
