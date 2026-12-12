**Summary**

Script support is mostly unbuilt. The model has no typed `scripts` field. Postman scripts survive import and export but never run. Nothing in the code has a concept of workspace trust. The CLI has no `run` command and no `--format`. Some pieces already exist and should be reused:
- a JSONPath crate (`serde_json_path`)
- a jq worker that runs as a child process and can be killed
- `VarScopes.data` and `VarScopes.local` placeholder layers
- a `ConsoleEntry.script_logs` placeholder
- `rquickjs` 0.14, already in `Cargo.lock` as a transitive dependency

**Findings**

1. **Scripts in the model today**
   - `Collection`, `Folder` and `Request` (`crates/model/src/lib.rs:229-306`) have no `scripts` field. The diagram in `ARCHITECTURE.md:53-55` lists one, but it was never implemented.
   - Postman `event[]` is stored as-is in `extra.scripts` and raises the `import.script_kept` warning ("kept but not run"). This happens at collection, folder and request level: `crates/import/src/postman.rs:42,168,186,225-238`.
   - Export writes it back as `event` (`crates/import/src/export/postman.rs:196-203,247-248,783-787`). So YAML today holds the raw Postman shape: `scripts: [{listen: prerequest|test, script: {exec: [...]}}]`.
   - Bruno keeps scripts and tests as text in `extra.bruno.<block>` (`crates/import/src/bruno/map.rs:230-250`).
   - Insomnia: no script handling found. [INFERENCE] its `preRequestScript`/`afterResponseScript` are dropped or end up in unknown keys.
   - The count `ImportSource.scripts` is in `crates/model/src/interop.rs:51-62` and `crates/engine/src/import.rs:386-399`.

2. **Send pipeline and script hook points**
   - `execute` (`send.rs:184`) and `send_for_tab` (`response.rs:530`) both go through `Engine::run` (`send.rs:197-253`).
   - `run` calls `chain::plan`, does a strict pre-pass, sends each dependency in `plan.sends` with `send_one` (child cancel token), then sends the target.
   - `send_one` (`send.rs:256-466`) does, in order:
     1. `secret_fills`
     2. `resolve(...)` (`send.rs:276`, function at `:636`), which interpolates
     3. `check_files` and `check_cert`
     4. `apply_auth` (`:335`)
     5. `console.begin`
     6. `network::send_options`, the cookie jar, and `sendrook_http::send`
     7. `cookies::after_send`
     8. on Completed: `console.finish`, the chain cache insert, then `Sending::record` to history (`:437-449`)
   - **Pre-request hook:** inside `send_one`, before `resolve` at line 276 (the diagram says resolve happens after the pre-script). Run collection → folders → request. That order is available from `ancestry` in `vars.rs:192`. Script edits to `pm.request` must go into a working copy of the `Request` that `resolve` reads, so `resolve` needs to accept a request override.
   - **Post-response hook:** in the `Outcome::Completed` branch, after `console.finish` and the chain insert, and **before** `s.record` (the diagram puts history after post-response). It needs the response body; reuse the prefix and file read at `:392-410`.
   - **Result shape:** `ExecutionResult::Completed {response, sent, warnings}` (`send.rs:44-52`) is missing the `tests` and `console` fields the diagram expects.
   - **Console:** `ConsoleStore::begin` sets `script_logs: vec![]` (`console.rs` ~line 150); the type is `ConsoleScriptLog {level, text, elapsed_us}` (`crates/model/src/console.rs:39-43,74`). Add a `ConsoleStore::scripts(entry_id, logs)` setter modelled on `warn` (`console.rs` ~250).
   - **Variable layers:** `scopes()` (`vars.rs:279-311`) hard-codes `data: Variables::new(), local: Variables::new()`. `SendContext` (`crates/model/src/vars.rs:108-114`) has no data/local fields, so it needs `data` (the runner's iteration row) plus a script overlay.
   - **Where script writes could live:**
     - Shared env files are not a good target: `environments/*.env.yaml` is tracked in git.
     - `LocalState.env_values`, i.e. `.sendrook/local.yaml` (`crates/model/src/tree.rs:162-165`), already overrides non-secret env rows through `with_local` (`vars.rs:315-325`). It is cached in the engine session at `engine/src/lib.rs:276-311`, and `vars_revision` triggers `vars_event` (`config.rs:99`). This fits Postman's "current value".
     - Collection and global writes have no runtime store today.
   - **Chained dependencies** in `plan.sends` also go through `send_one`, so they would run scripts as well unless a flag stops it.

3. **Trust and CLI**
   - No trust concept exists: grep for "trust" finds only TLS-related hits.
   - `UserSettings` (`crates/model/src/user.rs:10-50`) is the natural per-machine home for a trust list.
   - `local.yaml` must not hold trust: it lives inside the checkout, so a repo could ship it.
   - CLI subcommands are `Init`, `Send`, `Import`, `Export` (`crates/cli/src/main.rs:36-44`).
   - `SendArgs` (`:69-89`): `file`, `-i`, `--timing`, `--env`, `--var`, `--env-file`, `--strict`, `--cookie-jar`, `--cacert`.
   - Output: the raw body goes to stdout (`write_response`, `:647`), with headers if `-i`. Timing and warnings (`[code] msg`) go to stderr (`:639-691`).
   - Exit codes (`:121-157`): 0 on success; 1 for an engine, I/O or cookie-jar error or an incomplete import, with `error[code]: msg` on stderr; 130 on Ctrl-C (ctrlc handler → CancellationToken, `:517-519`).
   - [INFERENCE] An HTTP 4xx/5xx still exits 0: `send()` never checks the status.
   - `run <workspace>` can use `engine.open_workspace` (`:305`); `send` uses `open_request_file` (`:477`).
   - The CLI is not recorded to history (`send.rs:283`).

4. **Dependencies**
   - `rquickjs` 0.14.0 plus `-core` and `-sys` are already in the lock, pulled in by `proxy-watch` (PAC): `Cargo.lock:4722,4985-5010`. It is MIT and builds QuickJS C through `cc`, so it brings no new licence.
   - `deny.toml` allows MIT, Apache-2.0, BSD, ISC, MPL-2.0, Zlib, CC0 and Unicode; it denies wildcards and `aws-lc-rs`.
   - Not in the lock: `jsonschema`, `boon`, `csv`, `quick-junit`. `csv` is "Unlicense OR MIT", which passes through MIT.
   - [INFERENCE] `jsonschema` default features pull `reqwest` (http resolve), which clashes with AR-40's spirit, so it needs `default-features=false`. `boon` (MIT/Apache-2.0) is lighter.
   - JSONPath: `serde_json_path` 0.7 (`Cargo.toml:73`) is used in `chain.rs:12` and `transform.rs:590`. Reuse it for assertions.
   - jq: `jaq` runs in a worker subprocess (`transform.rs:1-10`, flag `--sendrook-transform-worker`). Too heavy for each assertion.

5. **History**
   - Only sends from a tab are recorded: `send.rs:283-295`, where `tab.and_then(history_state)`. Dependencies and the CLI are skipped.
   - `Sending` (`history.rs:283-299`) has no test results, and the store schema has no tests column.
   - A runner that calls `run` with no tab records nothing today.

6. **Cancellation and timeouts**
   - Cancellation uses `CancellationToken` throughout `run` (child tokens for dependencies) and in `ExecutionResult::Cancelled`.
   - The HTTP timeout is `tokio::time::timeout` around the whole exchange (`crates/http/src/lib.rs:147-161`, `timeout_ms` 0 = no limit, `settings.rs:52-93`).
   - `Engine::blocking` is `spawn_blocking` on the engine runtime (`lib.rs:512`, `workspaces.rs:394`). There is no dedicated pool yet.
   - Pattern to copy: the jq worker is killed through a poll every 5 ms (`transform.rs` `POLL`).
   - AR-51 calls for a dedicated script thread pool, `Runtime::set_interrupt_handler` (deadline of 5 s plus the cancel token) and `set_memory_limit(64 MB)`.
   - [INFERENCE] `pm.sendRequest` from a script thread can block on a oneshot channel while the engine runtime runs the send. Script threads are plain std threads, not runtime threads, so `Handle::block_on` is allowed there.

**Architecture fit**
- Add a new crate `sendrook-script` (depends on model and rquickjs, no tokio). It would be pure under AR-02. `pm.sendRequest` and `console` go through a `Host` trait implemented by the engine.
- Register it in `crates/engine/tests/layering.rs:8-40` (engine allowed) and in the no-tokio list (`:47-54`).
- OpenAPI validation (UC47) is blocked by missing data: the OpenAPI importer (`crates/import/src/openapi.rs:50`) does not keep the spec, and no collection field points to one.

**Size and proposed split** (my estimate is about 55–65 acceptance criteria, well over the ~40 limit)
- **M5A scripts core (UC18, UC19, UC48)**, about 22 criteria:
  - the `sendrook-script` crate and script pool (timeout, memory, cancel)
  - the subset of `pm.*`, with `expect` written as a small chai subset
  - pre and post hooks in `send_one`
  - variable write-back
  - typed `scripts` model and YAML, plus migration of `extra.scripts`
  - trust in `UserSettings`, the trust dialog, and the skip-script warning
  - test results and script logs in `ExecutionResult`, the console, the GUI tests tab and history
- **M5B runner engine + CLI (UC20 engine side, UC21, UC49)**, about 20 criteria:
  - `Engine::run_collection` (order, iterations, CSV/JSON data into `VarScopes.data`, delay, cancel, progress over mpsc)
  - `sendrook run`, `--trust`, `--format json` for `send` and `run`, `--reporter junit,json`
  - exit codes 0 = all pass, 1 = test fail, 2 = error, 130 = cancelled
- **M5C GUI runner + no-code assertions (UC20 GUI, UC47)**, about 18 criteria:
  - runner window
  - assertion table model and evaluation (status, header, time, JSONPath with `== != > < contains matches`)
  - JSON Schema and OpenAPI validation via a spec path in the workspace (AR-86)
  - optional mapping of the Bruno `assert` block

**Files and symbols the plan must touch**
- `crates/model/src/lib.rs:229-306`: add a `scripts` field to `Collection`, `Folder` and `Request`, plus `assertions` on `Request`.
- `crates/model/src/vars.rs:62-114`: wire `VarScopes.data/local`; add `data`/`local` or a script overlay to `SendContext`.
- `crates/model/src/console.rs:39-74`: fill `ConsoleScriptLog`; add `TestResult`.
- `crates/model/src/user.rs:10`: add `UserSettings.trusted_workspaces`.
- `crates/model/src/tree.rs:152-165`: write script env sets into `LocalState.env_values`.
- `crates/engine/src/send.rs:44-52,197-466,636`: extend `ExecutionResult` and add the hooks in `run`, `send_one` and `resolve`.
- `crates/engine/src/vars.rs:279-325`: `scopes` and `with_local`.
- `crates/engine/src/console.rs` (`begin`/`finish`/`warn`): add a script-log setter.
- `crates/engine/src/history.rs:283-320` and `crates/store/src/schema.rs`: store tests in history.
- `crates/engine/src/lib.rs:276-311,512`: session `env_values`, `vars_revision`, the script pool.
- `crates/engine/src/chain.rs:101-114`: the dependency script policy.
- `crates/engine/tests/layering.rs:8-54`: register the new crate.
- `crates/import/src/postman.rs:225-238`, `crates/import/src/export/postman.rs:196-248`, `crates/import/src/bruno/map.rs:230-250`: map scripts to the typed field; change `import.script_kept`.
- `crates/import/src/openapi.rs`: keep the spec reference.
- `crates/cli/src/main.rs:36-157,463-533,647`: `Run`, `--trust`, `--format`, exit codes.
- `app/src-tauri/src/commands/request.rs:157-251`: tests and logs in `ResponseView` (`crates/engine/src/response.rs:530-580`), plus new runner and trust commands.
- `Cargo.toml`: workspace deps `rquickjs`, `csv`, a JSON Schema crate; i18n `cli.ftl`.

**Open decisions** (each with my recommendation)
1. **Script storage.** Recommend a typed `scripts: {pre_request, post_response}` field written as YAML `|` blocks. Migrate `extra.scripts` on load (Postman `exec` joined with `\n`) and export back to `event`. Keep Bruno's `extra.bruno` until a converter exists.
2. **Where `pm.environment.set` persists.** Recommend `local.yaml` `env_values` (machine-only "current value") in the GUI. For CLI `run`, keep it in memory for the run only; add an opt-in `--export-environment <file>` later. Keep `collectionVariables` and `globals` as a session overlay that is not written to YAML. `pm.variables` stays local for the whole run, as in Postman.
3. **Where trust is stored.** Recommend `UserSettings`, keyed by workspace id plus canonical root. Never `local.yaml`. Workspaces created locally are trusted automatically; clone and import ask.
4. **Scripts on chained dependencies.** Recommend running the dependency's pre/post scripts (one pipeline, AR-30) but leaving its tests out of the parent's results.
5. **Runner history.** Recommend not adding per-send history entries (they would flood the 5,000 cap). Keep the last N run reports in the data dir.
6. **JSON Schema crate.** Recommend `jsonschema` with `default-features=false`, or `boon`. Pick after a `cargo deny` check on either.
7. **JUnit XML.** Recommend writing it by hand (escaping plus about 50 lines) rather than adding `quick-junit`.
8. **`pm.expect`.** Recommend a chai-style subset implemented in a JS prelude bundled in the crate, rather than vendoring chai (about 100 KB per context).
9. **Script thread pool.** Recommend N = CPU count dedicated std threads, each creating a new `Runtime` and `Context` per run, with an interrupt handler that checks deadline and cancel. Do not use rquickjs's `parallel` feature.