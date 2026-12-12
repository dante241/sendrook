# M5A ship review: security

Scope: `git diff 4e56214^..9cef220`. Covered: the QuickJS sandbox (`crates/script`), the engine send pipeline (`crates/engine/src/{send,scripts,trust,vars,import,console,history}.rs`), the CLI (`crates/cli/src/main.rs`), Tauri commands and capabilities, the Svelte trust, tests and console UI, and the Postman/YAML handling of scripts. Checked against AC-05, AC-11, AC-14..16, AC-22, AC-23, AC-29, AR-03/04/30/51/62/81..84 and D3/D12..D22/D28/D83/D84/D88/D92/D93.
How: static review only. The reviewer role forbids builds, so no test was run. Each claim below comes from reading the code at the cited line. Claims marked [INFERENCE] were not executed.

Verdict: **incorrect**. Nothing blocks at P0/P1. Three P2 issues need fixing before merge: secret masking in pre-request output and in script-set collection/global values, and the Trust/Revoke action in Workspace Settings, which fails in the real app (AC-23.c/d). There are also four P3 issues.

## Findings

### P2-1: Pre-request script output is masked with store secrets only (prompt answers and values the script itself wrote stay in clear, in console, ResponseView and the history DB)
- Where: `crates/engine/src/send.rs:843-844` (`known = Secrets::of(fill_values(fills))`), `:885` (`scripts::redact(&mut out, &known)`), `:473` (`console.scripts(rec.id(), &r.logs)` with no further scrub), and history `crates/engine/src/history.rs` `Ended::Completed { script_logs }`, which stores the logs as given.
- Problem: the pre-request redaction set holds only the secret-store values read before the job. The scripts can also read the prompt answers and the `.env`/`--var` layers through `pm.variables.get` (`vars.rs:582-589` puts them in `ScriptVars.resolved`). They can also write a new value into a secret environment row (`apply_writes` → SecretStore). The console entry of the same send masks all of these: `Resolved.secrets` = process-env + prompt answers + refreshed fills (`vars.rs:698-701`). The `[script]` lines of the pre phase are not re-scrubbed with that set. They reach `ConsoleEntry.script_logs`, `ExecutionResult.script_logs`/`ResponseView` and `HistoryEntry.script_logs`, so they are persisted in SQLite. Example: `pm.environment.set("token","s3-new"); console.log(pm.environment.get("token"))`. The SentRequest shows `***` (AC-29.b), but the log line beside it shows `s3-new`. Same with `console.log(pm.variables.get("<prompt var>"))`. A pre-request `throw new Error(<prompt answer>)` also leaves the IPC error/console `message` unmasked.
- AC: AR-83, D83, AC-17.c ("log in giá trị secret → lưu ***"), AC-18.a ("đã redact"), AC-11.f (spirit: the error `message`).
- Fix: in `send_one`, scrub `r.logs` and `r.warnings` once more with `rec.secrets()` just before `console.scripts(rec.id(), &r.logs)` (line 473): `scripts::redact_logs(&mut logs, rec.secrets())`. This set already holds the refreshed fills and prompt/env values. In `pre_request`, build `known` from `fill_values(fills)` + `ctx.prompt_answers` values + `vars.resolved` values of the `.env`/override layers, so the error path (`EngineError::Script.message`, failed console entry) is covered too. For post-response: after `apply_writes`, add the values written to secret rows to `known` before `redact` (line 590).

### P2-2: `pm.collectionVariables.set` / `pm.globals.set` on a secret row demotes it to a plain row, so its value is no longer masked
- Where: `crates/engine/src/vars.rs:365-375` (`overlaid`: `rows.retain(|r| &r.key != key)` then `plain_row(..)` with `secret: false`), and `vars.rs:378-404` (`secret_rows` then no longer lists the key).
- Problem: take a typical login script, `pm.collectionVariables.set("token", res.token)`, where `token` is a **secret** collection or global variable (kept out of git). For the rest of the session the overlay replaces the row with a non-secret one. So the value is not in `Interpolated.secrets`, and every later send that uses `{{token}}` records it unmasked in console entries, the history `SentRequest`/URL/body (except header and query names on the `sensitive::` lists), variable previews and snippet export. Environment rows keep their secret status: D18 routes them to the SecretStore. Collection and global rows lose it.
- AC: AR-83 (history/export mask secret values), D83.
- Fix: in `overlaid`, keep a secret row's `secret: true` and remember the overlay value. In `fill_secrets`/`secret_rows`, prefer the overlay value over the store fill for that key and push it into the returned `values`, so it lands in `Interpolated.secrets` and in the script redaction set.

### P2-3: Workspace Settings Trust…/Revoke Trust always fail in the app: the Workspaces window is bound to the idle engine
- Where: `app/ui/src/lib/components/workspaces/WorkspaceDetail.svelte:63-82,288-290` calls `workspace_trust_get`/`workspace_trust_set`. `app/src-tauri/src/commands/trust.rs:15,25` resolves `engine(&window)`. The Workspaces window is bound to `state.idle` (`app/src-tauri/src/windows.rs:812-818` `open_single`), and that engine never holds a session. So `session()` fails with `engine.no_workspace`, even when the selected row is `open`.
- Impact: in the real app, Trust… does not open the Alert (the `workspace_trust_get` toast is an error), and Revoke Trust cannot revoke. The only revoke control shipped in M5A does not work, so a user cannot withdraw trust except through a new import (D84). The UI tests mock IPC and `trust_ipc.rs` tests only the main window, so neither catches this.
- AC: AC-23.c, AC-23.d (and the D93 intent "only for the open workspace").
- Fix: resolve the engine from the row's path, not from the window. For example, give `workspace_trust_get/set` an optional `path` (or add `workspaces_trust_set(path, decision)`) that looks up the open engine through `state.registry`/`labels_of` (as `show_workspace` does) and calls `set_workspace_trust`. Then add an IPC test that calls it from the `workspaces` label.

### P3-1: The trust gate's `Run` also means "no scripts found", and `send_one` re-reads the scripts afterwards
- Where: `crates/engine/src/trust.rs:102-104` (`chain_blocks == 0 → ScriptGate::Run`), `crates/engine/src/send.rs:258` (gate in `run`) and `:353-357` (`send_one` recomputes `Blocks::of` from the live session under `Run`).
- Problem: the gate runs in `run()` before the dependency sends, which await the network. `send_one` then loads the blocks again. Suppose an untrusted (`Unknown`) workspace with no scripts in the chain gets scripts in that window: a file-watcher reload after `git pull`/checkout, or an edit. The main request then runs them without asking. The window is narrow [INFERENCE: not reproduced].
- AC: AC-15 / AR-82 (no script runs before the trust answer).
- Fix: add `ScriptGate::None` for `chain_blocks == 0` and treat it like `Skip { count: 0 }` in `send_one`. Alternatively, call `self.gate(..)` again in `send_one` when the recomputed blocks are non-empty.

### P3-2: Import drops trust only after the files are written; a settings-write failure leaves the imported scripts trusted
- Where: `crates/engine/src/import.rs:217` (`write_vars` writes the collections) then `:300-302` (`self.untrust(&s)?`).
- Problem: if `edit_recent` → `save_user_settings` fails (I/O), `import_commit` returns `Err` although the files are already on disk. In-memory settings stay unchanged (edit_recent updates state only after a successful save), so the workspace stays `Trusted` with the imported scripts. This fails open.
- AC: AC-14.h, D84, AR-82.
- Fix: run `if brings_scripts { self.untrust(&s)?; }` before `self.write_vars(..)` (line 217), so a failure aborts the import before any file is written.

### P3-3: Host-side buffers are not covered by the 64 MiB limit (`pm.test` / variable writes)
- Where: `crates/script/src/pm.rs:104-118` (`native.write` pushes a `VarWrite` per call) and `:123-140` (`native.test` copies `name`/`error` into a Rust `Vec<TestResult>`), with no count or size cap.
- Problem: `const s = "x".repeat(16e6); for(;;) pm.test(s, () => {})` copies 16 MB into the Rust heap per iteration until the 5 s deadline, which is GBs outside `set_memory_limit`. The app process can be OOM-killed instead of getting `script.memory` [INFERENCE: not executed]. These vectors are then cloned into ExecutionResult, history, IPC and console.
- AC: AC-05 ("quá bộ nhớ → script.memory, tiến trình không chết"), AR-51.
- Fix: cap on the host side like the console does (500 × 4 KiB). Truncate test `name`/`error` to 4 KiB, cap the tests and writes per job (e.g. 10 000) and the total bytes of written values (e.g. `limits.memory_bytes`). Past the cap, throw a JS error, which ends as `script.error`, or count it as `script.memory`.

### P3-4: `pm.sendRequest` console entries mask only the parent request's secrets
- Where: `crates/engine/src/send.rs:670` (`secret_fills(id, &ctx, &files, false)` in `script_send`).
- Problem: the scripts saw every secret in scope (`send_one` uses `true`). A Postman-style `pm.sendRequest({url, header: {"X-Key": pm.environment.get("apiKey")}})` puts the value in literally, or as `{{apiKey}}`. Unless the parent request itself references `apiKey`, that value is missing from the entry's redaction set, so it shows in the sendRequest console entry (except under masked header/query names). A `{{apiKey}}` token also stays unfilled.
- AC: D83 (console masking), AR-81/D22 (sendRequest behaves like a normal send).
- Fix: use `secret_fills(id, &ctx, &files, true)` in `script_send`.

### P3-5 (outside the lens, decision compliance): CLI `send` persists script variable writes
- Where: `crates/engine/src/scripts.rs` `apply_writes` (always runs `write_local` + `store.set`); the CLI path `crates/cli/src/main.rs:538-553` has no switch.
- Problem: under D3/D28, CLI `send` keeps script writes in memory for the run. In fact, a trusted script run from the CLI (e.g. in CI) rewrites `.sendrook/local.yaml` and the keychain or age secret file.
- Fix: add an option (e.g. `SendContext`/`SharedOptions` `persist_script_writes`) that the CLI turns off; there, apply environment writes to an in-memory overlay like collection/global writes.

## Checked and found sound
- Sandbox (AC-05, AR-81): `Context::full` without the quickjs-libc `std`/`os`, no module loader (`import()` throws), no fetch/XHR/require/process. Each job gets a new `Runtime` + `Context` (`runtime.rs`). `set_memory_limit`; OOM maps to `script.memory`. The interrupt handler covers both the deadline and cancel; the clock pauses during `Host::send_request` (D21). The vendored quickjs-ng (`rquickjs-sys 0.14`) also polls interrupts inside the array builtins (`includes/indexOf/lastIndexOf`) and regexp (`lre_check_timeout`), so native loops cannot outlast the deadline. Stack overflow uses the default 1 MiB limit (`JS_DEFAULT_STACK_SIZE`) on 2 MiB pool threads. The `transmute`d `host`/`cancelled` lifetimes are sound: everything that holds them is dropped inside `run_scripts`, and the `Persistent` is dropped before the runtime. The `native` object handed to the prelude grants nothing a script lacks already (write vars, record tests, send through the engine). No `RefCell` borrow is held across a JS call. A worker-thread panic shows up as "the script stopped unexpectedly".
- `pm.sendRequest` goes through the engine (`script_send`): user and container settings, proxy (`network::send_options`), cookie jar, TLS verify and the client-cert root check; no auth, scripts, trust prompt or history (D22); cancel reaches the child token (AC-12.f).
- Trust storage (AC-14): only `UserSettings.trusted_workspaces` (id + canonical root via `root_of` = `canonicalize`); nothing is read from `local.yaml`/`sendrook.yaml`. Moving or copying the root → `Unknown` (fails closed). `trusted_roots` canonicalizes and treats errors as untrusted (AC-23.f, D88). Deny is kept in the session only.
- Gate before any network (AC-15/16): `run()` counts the blocks of every dependency plus the request and errors with `TrustRequired` before the first send. Dependencies get `Skip { count: 0 }`. `request_send` passes `Ask` and pre-checks with `check_send_trust`. The CLI passes `Skip`. `script_send` never runs scripts. The only `SendContext` built elsewhere is `export_snippet` (default `Skip`, preview only, no scripts — D33).
- Import (AC-14.h): any non-empty block in the imported collections → `untrust` (but see P3-2). Postman events of other kinds are kept but never run. HAR/OpenAPI export drops scripts with `export.field_dropped`.
- YAML: scripts are written through `serde-saphyr`'s literal block, which emits an indentation indicator when a script starts with spaces; no hand-written YAML, so a script cannot inject keys. An invalid `scripts:` value makes the file a `workspace.parse` warning that is left untouched.
- Masking of store secrets (AC-11.f, AC-17.e, AC-29.b): test names and errors, logs, `ScriptError.message` and `script.*` warning args are scrubbed before ExecutionResult, console, ResponseView and history (`scripts::redact`). The post phase uses the full `rec.secrets()`. The gaps are P2-1, P2-2 and P3-4.
- UI (AR-04, AC-19.g, AC-22): test names, log lines, the workspace name and census are rendered as Svelte text (no `{@html}`, `innerHTML` or `eval` in the diff). The trust Alert's Esc means deny. The resend after Trust or Deny happens at most once (`sendWithTrust`).
- Capabilities (AC-16.g, AR-84): only `allow-workspace-trust-*` and `allow-item-scripts-set` were added; no `fs:` or `shell:`.

## AC / clause status (security-relevant)
| AC | Status | Note |
|---|---|---|
| AC-05 | met (code) | P3-3: host-side memory not bounded |
| AC-11 | met for store secrets | P2-1: prompt answers and values written in the pre phase are not masked in error `message` or logs |
| AC-14 | met | P3-2: ordering of the import trust reset |
| AC-15 | met | P3-1: TOCTOU between gate and run |
| AC-16 | met | |
| AC-22 | met | |
| AC-23 | **not met for c/d in the real app** | P2-3 |
| AC-29 | met (SentRequest masked) | P2-1: the log line of the same send is not masked |
| AR-83 / D83 | partially | P2-1, P2-2, P3-4 |
| D28 | not met | P3-5 |
