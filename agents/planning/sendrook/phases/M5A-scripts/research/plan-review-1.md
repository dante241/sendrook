**Verdict: NEEDS-FIX.** 10 P1, 6 P2 and 5 P3 findings. Every finding was checked against the code; I edited nothing.

**P1 (blocks verify or the AC)**
1. **New fields break struct literals.** PLAN:9 and T1:22-25 claim existing code keeps compiling after T1 because the new fields have a `Default`. That is false. About 180 struct literals with no `..` would break: `Collection`/`Folder`/`Request`/`ItemConfig`/`ResponseView`/`HistoryEntry`/`SendContext`, plus `SharedOptions` once `script_limits` is added. Examples: engine `ops.rs:91`, `config.rs:225`, `response.rs:572`, `history/api.rs:262`, `examples.rs:325`, `cli/src/main.rs:504`, `acceptance_m1/common.rs:31`, ~10 `SharedOptions` literals in engine tests. T1's verify (engine, app bindings, `clippy --all-targets`) cannot compile. T1 `[file:]` must list and fix every site.
2. **Old pins break and are in no `[file:]`.**
   - Raising `CURRENT_FORMAT_VERSION` to 5: `m2_model.rs:214` asserts it is 4. These tests use `format_version: 5` to mean "too new, read-only": `workspace/tests/{secrets_auth.rs:245,workspace_fs.rs:258,examples.rs:278}`, engine `acceptance_m1/engine.rs:1239`, `ops.rs:618`, `env_config.rs:721`, `acceptance_m3/{config.rs:335,storage.rs:406}`, `acceptance_m3b/secrets.rs:188`, app `acceptance_m2/examples.rs:324,368`.
   - Dependency pins: `m2_model.rs:506` (new workspace deps must be exactly the listed ones) and `app/src-tauri/tests/acceptance_m2/contract.rs:380` `LATER_RUST_DEPS` both need `rquickjs` and `sendrook-script`.
   - `engine/tests/acceptance_m1/layering.rs:116-131`: the engine's allowed-deps set lacks `sendrook-script`.
   - As a result, T1 and T2 verify (`cargo test -p sendrook-model` / `-p sendrook-workspace`) fail.
3. **Legacy `scripts:` key collides with the new typed field.** M4 files written with `scripts: [events]` will now feed the typed `Scripts` field and fail to parse; they no longer land in `extra.scripts`. This breaks the T2 migration (T2:29, D11 CONTEXT:300) and AC-02.f (CONTEXT:79). Old history rows that hold a `Request` JSON become unreadable (AC-17.b). The model contract (CONTEXT:233) needs a lenient custom `Deserialize` in T1.
4. **Verify targets that do not exist.** T6:59 `--test send`, T7:65 `--test vars`, T9:71 `--test history`. The real files are `send_m1.rs`, `vars_send.rs`, `history_api.rs`/`history_record.rs`.
5. **T6 needs `vars.rs`, but D34 gives it only to T7.** `interpolate` re-reads the stored request (`vars.rs:518`) and `scopes()` hardcodes `local: Variables::new()` (`vars.rs:307-308`). So the script-modified request and `pm.variables` locals cannot reach interpolation (AC-07.a/b, AC-09.b).
6. **T6 owns clauses that only later tasks can satisfy.**
   - AC-09.e (tests in history) needs T9's store change.
   - AC-09.f (`t-2` on the second send) needs T7's session overlay.
   - AC-27.b (`seen` in `env_values`) needs T7's env writes plus T3's typed import, and T6 has no dependency on T3.
   - Move these clauses to T9/T7 and add the T3 dependency.
7. **No task owns item-config scripts in the engine.** `set_item_config` (`config.rs:663`), `config_mut`/`item_config_of` (`:199-231`) and the IPC `item_config_set` (`commands/item.rs:147`, separate args) carry no `scripts`. `crates/engine/src/config.rs` is in no `[file:]`, so AC-16.e and AC-20 cannot be built. T12's contract `item_config_set({config:{…}})` (T12:93) does not match the real IPC shape.
8. **T3 misses test files it breaks.** `import/tests/acceptance_m4/postman.rs:201-232` pins `extra.scripts` and `import.script_kept`. `engine/tests/import.rs:318-325` and `acceptance_m4/import.rs:184-191` pin a code set that includes `import.script_kept`; `shop.postman_collection.json` has only `test` events, so that code disappears. T3's verify runs both suites.
9. **Census miscount.** The fixture blocks are 12 on requests + 2 on the collection + 1 on the folder = 15. CONTEXT:32 says "request 13" and AC-15.a (CONTEXT:156) says `total = 16`, so the AC can never pass.
10. **The core Postman pattern has no AC.** A pre-request `pm.environment.set` or `collectionVariables.set` followed by `{{x}}` in the same request is not covered. `run` reads the variable files once at start (`send.rs:206`) and secret fills are computed before the hook (`send.rs:268`); T7 applies writes "after the phase". The value would be stale. Add an AC (also for a secret row) and require a re-read after pre-request writes.

**P2**
- **Fetcher can't reach `/login`.** It calls `pm.sendRequest(<string>)`, which sends a GET, but the server only has `POST /login` (CONTEXT:31). AC-12.a/b fail. Accept GET on the test server or use the object form.
- **UI pins outside any `[file:]`.**
  - `tests/acceptance/m4r/response.test.ts:25,37` (exact response tab list) belongs to T13.
  - The same file at `:170-171` (console kinds exactly All/Requests/Errors, "no Scripts") belongs to T14.
  - `design-request-tabs.test.ts:27-29` and `design-narrow.test.ts:30,150` (tab order and overflow) belong to T12.
  - TZ:124 runs only `test:acceptance tests/acceptance/m5a`, while AC-28.a (CONTEXT:227) claims the full suite. Run it in full.
- **T9 `[file:]` lacks `crates/engine/src/history/api.rs`.** That file holds `history_get`/`history_view` (`:79`, `:88`) and the `ResponseView` literal (`:262`).
- **Secrets can leak outside logs (AR-83).** Only logs are redacted. `TestResult.name`/`error`, `ScriptError.message` and script warnings can carry a secret (e.g. `expected 's3cret' to equal …`) into the console, history and view. Add a clause and redact these.
- **Trust bypass by import.** D17 (CONTEXT:306) runs imported external scripts in an already-trusted workspace without asking. AR-82 says an imported file must ask. This needs explicit user sign-off, or reset trust on an import that brings scripts.
- **Red-test file rule (KNOWLEDGE:35).** AC-04.a and AC-24.a are asserted in `layering.rs` and `i18n_codes.rs`, which are not in T1's `[red:]`.
- **Flaky timing.** AC-04.d's [600, 900) ms window will be flaky under `cargo test --workspace` load.

**P3**
- **Dependency script errors get wrapped.** `run` wraps dependency errors into `ChainFailed` (`send.rs:233-245`), but AC-13.c expects `script.error` with the dependency's location. T6's contract should pass `Script` and `TrustRequired` through.
- **Strict mode runs too early.** The strict pre-check (`send.rs:212-220`) interpolates before any script runs, so a `{{page}}` that a script sets gets flagged.
- **Trust label paths.** The "· not trusted" label compares roots as strings, but `add_recent` stores paths as given, not canonical (`settings.rs:302`), so symlinked paths mismatch.
- **Missing sandbox AC.** Add: unbounded recursion → `script.error` with the process still alive.
- **Golden re-red not planned.** T3 blesses goldens; plan a re-red as in KNOWLEDGE:62-66.

**OK as planned:** the sandbox surface, `rquickjs` features (no `parallel` via `proxy-watch`), D26 masks (exactly 40 `M5` masks plus the M5C one), the AR-31 order, script order, and every must-test task having a `Hợp đồng:` line.