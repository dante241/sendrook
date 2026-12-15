# Plan-review round 2: lenses contracts + deps

Scope: the round-1 findings in `plan-review-1-contracts.md` and `plan-review-1-deps.md`, checked against the current `M11B-CONTEXT.md`, `M11B-01-PLAN.md`, `M11B-GATE.steps` and the code at HEAD `f8f0374f`.

**Verdict: NEEDS-FIX.** There are 2 P1 and 2 P2 findings, all new. Most were introduced by the round-1 rewrites. Every round-1 P1/P2 in these two lenses is fixed or reduced to stale wording (P3).

---

## Round-1 status

### contracts
| Item | Status | Evidence |
|---|---|---|
| P1-1 ABI answer path | fixed | CONTEXT › ABI v1: unsigned packing, `sr_alloc` call, re-entrant answer, `len 0`, OOB → `Abi`, log UTF-8 lossy, trap in `sr_alloc` → `Trap` |
| P1-2 AC-17.f unobservable | fixed | Answer key order is now `status, truncated, headers, body`. AC-17.f reads `original_bytes` from the plugin's console entry. `ConsolePreview.original_bytes` exists (model/console.rs:32) |
| P1-3 CLI syntax | fixed, but see **N1** | `send <W>/collections/shop/get-me.req.yaml` matches `SendArgs.file`. `--reporter json --reporter-json-export` and `iterations[].items[].{name,status,error}` match `RunArgs` and `RunItem` (model/run.rs:91) |
| P1-4 `args()` + re-export | fixed | `PluginError::args()` added. The › Engine — plugins re-export and T1 now include `glob_valid, Export, PluginError`. T0a's wording is stale (P3-c) |
| P1-5 M11A UI pins | fixed | Owned by T16 (`[file:]` + AC-31.h). The peer lens reports a separate wording issue (coverage-verify N1) |
| P1-6 T1 breaks `pnpm check` | fixed | `auth-fields.ts` added to T1. D28 serde-skip makes the new fields optional in TS. I verified this against the existing specta output: `UserSettings_Serialize.trusted_workspaces?:`. No other `Record<AuthType…>` or exhaustive TS switch exists |
| P2-1 `plugin_wasm` keys / defaults | fixed | Key form `("__URL__", url)`. Placeholders without a default must be passed. `__PARSE__` default given |
| P2-2 importer output / ULID | fixed | Literal default output with valid 26-character ULIDs. The rule "id phải là ULID hợp lệ" is now in the contract |
| P2-3 install order + arg values | fixed | Full order is written down. `file` = last path component; `path` = the path as given. Preview runs every check except `exists` |
| P2-4 `widens` / `replaces.version` | fixed | Defined in › Model. AC-08.b now covers all three ways to widen, plus "only `reason` changed" |
| P2-5 overlay secret in a later send | fixed, with a wrong type name (P3-a) | The "khoá prefix là secret khi nội suy" rule is present |
| P2-6 mask before cap | fixed | › Log says "TRƯỚC, rồi `cap_logs`". AC-20.d added |
| P2-7 which console entry | fixed | "entry của gửi R" and the plugin entry `request_name "<id>: <METHOD> <host>"` are defined under Thao tác chuẩn |
| P2-8 missing-files row | fixed | › Model `PluginCatalog` rule. AC-08.d, AC-10.d and AC-23.e added |
| P2-9 URL parser | fixed, but see **N2** | `url` added to the plugin deps. `url::Url::parse` is mandatory. AC-16.e added |
| P2-10 en strings | fixed | Every key the tests pin has an en string, select variants included |
| P2-11 separator + GUI labels | fixed | Separator `<option disabled value="plugin:-">`. `PopUp` already supports `disabled` (ui/PopUp.svelte:9). Fixture GUI field labels given |

### deps
| Item | Status | Evidence |
|---|---|---|
| P1-1 T1 misses forced edits | fixed | I re-scanned every struct literal without `..` for `UserSettings`, `SharedOptions`, `ImportSource`, `VariableContext` and `TemplateValues`, and every exhaustive `Auth`/`ImportFormat` match. All hits are in T1's `[file:]`: engine `lib.rs:167`, `import.rs`, `vars.rs`, `leaks.rs`, `auth.rs`; import `lib.rs`, `postman.rs`, `export/**`; template `lib.rs`; cli `main.rs`; and the listed test files, including `secrets_auth.rs:538` (exhaustive match) and `template.rs`. Every format-10 pin found by `rg CURRENT_FORMAT_VERSION` is listed. T1's clippy `--workspace --all-targets` catches anything left over |
| P1-2 `call.rs` writers T10 ‖ T11 | fixed | T11 `[depends: T9, T10, T0a]`, T12 `[depends: T5, T9, T10]`. Recomputed layers `2·6·1·2·2·3·3·2·1·1` match the header. The Dispatch line is stale (P3-c). The bridge contract has a new gap (**N3**) |
| P2-1 startup hook / theme helper | fixed, signature nit P3-b | `plugins::load` is a real no-op from T1. `ThemeRegistry::register_external_sync`/`unregister_external_sync` are real in T1 (`themes.rs` added to T1) |
| P2-2 registry accessors | fixed | `installed`/`enabled`/`wasm` + `InstalledEntry` are pinned in CONTEXT and in T7. `plugins.rs` is closed after T8 |
| P2-3 T13 `import/walk.rs` | fixed | `crates/engine/src/import/` is in T13 `[file:]` |
| P2-4 T20 edges | fixed | T20 depends on T4, T6, T8, T10–T13, T15–T17 and T21 |

---

## New findings

### N1 (P1): AC-24.b pins exit 2; `sendrook send` exits 1 on every engine error
- **Where:** CONTEXT AC-24 row and AC-24.b ("không cài → exit 2"); PLAN T11 Hợp đồng.
- **Code:** in `crates/cli/src/main.rs:151-181`, `Failure::Engine` and `Failure::Reported` (the JSON-format error document) both return `ExitCode::from(1)`. The existing pin `crates/cli/tests/acceptance_m5a/m5b/send.rs` `ac20_e_engine_error_exits_1` requires 1. The docs agree: `flows/send-request.md` says `template.prompt_required`, exit 1. Exit 2 is clap's usage-error code.
- **Impact:** T0a's CLI test expects 2. T11 then has two choices. It can leave the CLI as is, and `accept-cli` stays red. Or it can special-case `plugin.*` to exit 2 ("CLI chỉ sửa nếu mã thoát … chưa đúng"), which breaks the existing exit-code contract for one error family.
- **Fix:** AC-24.b → "exit 1 (như mọi lỗi engine của `send`, `ac20_e`)". Drop the "mã thoát" half of T11's "CLI chỉ sửa nếu …".

### N2 (P1): AC-16.e expects `false` for a URL whose host, under the mandated parser, is `127.0.0.1`
- **Where:** CONTEXT AC-16.e: `["127.0.0.1"]` with `http://127.0.0.1\@evil.test/` → false. › Plugin crate `grants::host_allowed` says the host comes from `url::Url::parse`, the same parser the sender uses.
- **Check:** WHATWG parsing (the `url` crate follows the same spec; I checked it with `node -e 'new URL(...)'`) treats `\` as `/` for special schemes. The URL gives `hostname = 127.0.0.1`, `path = /@evil.test/`. A contract-following `host_allowed` returns **true**, and the request really goes to 127.0.0.1. The other AC-16.e cases are correct: `evil.test#@127.0.0.1` → `evil.test`, `127.0.0.1.evil.test`, `localhost.`, `user@a.amazoncognito.com`.
- **Impact:** T2's test is red for a correct implementation. To make it pass, T2 must special-case `\` against the frozen "same parser as the sender" rule.
- **Fix:** expect `true` for that case ("cùng host với nơi gửi thật"), or replace it with `http://evil.test\@127.0.0.1/` → false (host `evil.test`).

### N3 (P2): the host-function bridge T10 needs is not pinned, and T10 cannot edit `call.rs`
- **Where:** CONTEXT › Engine — plugins › Cầu gọi. `call(engine: &Engine, id, export, input, host: EngineHost, cancel)`. `EngineHost {plugin, grants, manifest, logs, warnings, secrets, requests, …}` implements the sync `Host`, and `var_get`/`var_set`/`http` "gọi `plugins::vars::{get,set}` và `plugins::net::http`". PLAN T9: "Sau T9 chữ ký `call`/`EngineHost`/`auth::apply` đóng; T10 chỉ viết `net.rs`/`vars.rs`". Ownership: `plugins/call.rs` T1 → T9 → T11.
- **Gap:**
  - `Runtime::call` runs on the blocking pool. `EngineHost` crosses into it, so it cannot borrow `&Engine`, and `Engine` is not `Clone` (lib.rs:319). Real `http` needs `network::send_options(engine, …)`, `console.begin`, cookie-free `sendrook_http::send` and the cancel token. Real `var_get`/`var_set` need the session overlay and, for non-prefix keys, the request's resolved values (`secret_fills(id_R, ctx, …)`). That requires the request `Id` and `SendContext`, and neither is in `call`'s parameters.
  - The codebase already solves this for scripts with a channel host plus a `select!` loop on the async side (`ChannelHost`, scripts.rs:197-245). Neither that mechanism nor the signatures of `plugins::net::http` / `plugins::vars::{get,set}` (T1 skeletons) are in the contract.
  - T9 only needs the stub "permission_denied" answers, so nothing in its tests forces it to build the bridge or carry the request context.
- **Impact:**
  - T10 would have to restructure `call.rs` and add `EngineHost` fields. Neither file is T10's to change, and both are "đóng".
  - T13, which runs in parallel with T10 and builds an `EngineHost` for importer calls, then conflicts at merge.
- **Fix:** pin the following in › Cầu gọi, and have T1 write these skeleton signatures:
  - "`EngineHost` forwards `var_get`/`var_set`/`http` over a channel like `ChannelHost`. `call` answers in a `select!` loop with `plugins::net::http(engine, &mut HostCtx, req, cancel).await` and `plugins::vars::{get,set}(engine, &mut HostCtx, req).await`."
  - "`EngineHost::new(entry: &InstalledEntry, request: Option<(Id, SendContext)>)` is the only constructor, so callers use no struct literal."

### N4 (P2): AC-29.f needs the reinstall path T7 owns (`plugins/store.rs`)
The peer `coverage-verify` report raises the same point as its N4. Here it is from the ownership side:
- T8 must unregister a plugin's themes "khi T7 cài đè làm `new`" (AC-29.f, tested in `plugins_lifecycle`).
- That branch is `plugin_install` in `plugins/store.rs`, which is "T1 → T7" and not in T8's `[file:]`.
- T7's contract says nothing about themes on a widening reinstall. T7 cannot call into `lifecycle.rs`, because before T8 that is the T1 `todo!()` skeleton.

**Fix (pick one):**
- (a) T7 Hợp đồng: "cài đè làm `new` → `unregister_external_sync` mọi `theme_ids` của bản cũ". The helper is real from T1. AC-29.f stays tested in T8.
- (b) Add `crates/engine/src/plugins/store.rs` to T8 `[file:]`. There is no race, because T6 is T8's only parallel engine task and it does not touch `store.rs`.

---

## P3 (precision, no blocker)
- **a.** › Engine — plugins › Biến: "cờ ở overlay: `ScriptVars` ghi kèm tập khoá plugin". `ScriptVars` is `sendrook_script::ScriptVars`, the per-request script input in the script crate, which no task owns. The session overlay is `vars::ScriptOverlay` (engine vars.rs:367, owned by T10). Rename it.
- **b.** › Engine — plugins: `plugins::load(&options, &themes)` must "lưu" the `new` status (AC-08.c). Without `&mut UserSettings`, it can only write `settings.json` behind the in-memory `SettingsState` that `EngineShared::new` builds right after (lib.rs:263). The alternative is to change the call site in T1-only `lib.rs`. Pick one:
  - Change the signature to `plugins::load(&options, &mut user, &themes)`, called before `SettingsState::loaded`.
  - Say "`load` không ghi; `plugins()` lưu" (AC-08.c reads `settings.json` after `plugins()`).
- **c.** Stale wording:
  - T0a still lists the re-export as `{parse_manifest, embedded_manifest, validate_module, host_allowed}`. AC-16.d needs `glob_valid`.
  - Dispatch says "T10 ‖ T11 ‖ T12 ‖ T13 sau T9".
  - The PLAN header says `crates/engine/src/import/**` and `app/ui/src/dev/fixture-data.ts` start at T1, but neither is in T1 `[file:]`. Neither is needed, given D28 and the fact that `import/` has no literal.
  - T2 body still says "url::Url hoặc tách tay".
  - T4 Hợp đồng says "giữ version cũ (4)", but AC-21.d now says `== AUTH_FORMAT_VERSION`.

## Checked and OK
- `SharedOptions.plugin_limits`: the only literal without `..` is `SharedOptions::default()` (engine lib.rs:167, T1).
- `deny.toml`: licences already allow `Apache-2.0 WITH LLVM-exception`. Bans use `multiple-versions = "allow"` and `wildcards = "deny"`; T1 sets `version = "0.1.0"` on the path dep. `deny.toml` does not need to change.
- GATE: `plugin-crate-users` (`url` is not `sendrook-*`), `no-new-test-binaries` (all new tests are under subfolders or in `src/`) and `examples_tests::` are consistent with the plan.
- Layer widths: recomputed from `[depends:]` they give `2·6·1·2·2·3·3·2·1·1`. There are no cycles, and no `[file:]` prefixes overlap between same-layer tasks (T10/T13/T16; T11/T12/T17; T6/T8).
