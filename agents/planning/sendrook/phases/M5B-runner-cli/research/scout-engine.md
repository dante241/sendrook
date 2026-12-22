I couldn't write `agents/planning/sendrook/phases/M5B-runner-cli/research/scout-engine.md` because this role is read-only and has no write tool. The full report is below. Someone needs to save it to that path. Everything comes from the code at HEAD; inferences are marked [INFERENCE].

## Summary (main points)
- **One send pipeline.** Everything goes through `Engine::run` (`crates/engine/src/send.rs:227`). It works out the chain plan, takes one script-trust check (`gate`) for the whole chain (`send.rs:258`), sends the chained dependencies first, then `send_one` (`send.rs:338`). `execute` (`send.rs:220`) and `send_for_tab` (`response.rs:530`) are thin wrappers around it. `Engine::run_collection` should loop over `run`, not add a second path (AR-30).
- **Where an iteration data row plugs in.** `VarScopes.data` already exists and already has the right priority in the template winners (`template/src/lib.rs:233`: env_file < prompt < overrides < **data** < local). The engine always fills it empty (`engine/src/vars.rs:323`).
  - Minimal change: add `SendContext.data: Variables` (`#[serde(default)]`, `model/src/vars.rs:108-119`) and set `data: ctx.data.clone()` at `vars.rs:323`. `script_vars` already folds `scopes.data` into `resolved` (`vars.rs:634-640`), so `pm.variables.get` sees it for free.
  - Missing: `pm.iterationData`, and `pm.info.iteration`, which is hard-coded to `0` (`script/src/prelude.js:206`); there is no `iterationCount`. `ScriptInfo` (`script/src/lib.rs:97-101`) needs `iteration` and `iteration_count`, and `ScriptVars` needs `data`.
- **Collection order.** Tree order comes from the `order:` list in `sendrook.yaml` / `_collection.yaml` / `_folder.yaml`. Children named in `order` come first, then the rest sorted by name (`workspace/src/lib.rs:992-1066`). The model keeps that order in `Vec<Item>`. `ops.rs:399 requests_under(ws, id)` already lists request ids depth-first, so it can be reused (move it to `pub(crate)`).
- **History and cancel.** Only sends from a tab go to history (`send.rs:408`), and the CLI has no data dir, so runner sends record nothing to history today, with no extra work. Cancel uses `tokio_util::CancellationToken` (re-exported at `engine/src/lib.rs:67`). There is no `mpsc` progress precedent yet; every existing stream uses `broadcast`. AR-52 calls for `tokio::mpsc`.
- **CLI today.** Subcommands are `init`, `send`, `import`, `export`; there is no `run`, `--trust` or `--format`. `send` hard-codes `UntrustedScripts::Skip` (`cli/src/main.rs:526`) and exits **0 even when a test fails**: M5A pinned this in AC-15.h (`cli/tests/send_scripts.rs`, `acceptance_m5a/main.rs`). Exit codes are 0, 1 for any failure, and 130 for cancel (`main.rs:121-153`).
- **Guards that constrain the design:**
  - `crates/cli/tests/no_hardcoded.rs` fails on any letter inside a print-macro format string in `cli/src`. Writing JUnit XML or JSON keys with `write!` in the CLI would trip it. The reporters should live in the engine, or the guard's `PROTOCOL_TOKENS` must be extended.
  - Layering (`engine/tests/layering.rs:36-39`) allows `sendrook-cli` → engine and model only. Third-party crates are allowed.
- **Dependencies.** `serde_json` and `base64` are workspace deps; `tokio-util`, `ctrlc` and `quick-xml` 0.42 are already in the lock (`quick-xml` only transitively). `csv` and `quick-junit` are absent. I recommend the `csv` crate (MIT/Unlicense, allowed by `deny.toml`) and a hand-written JUnit writer.

## Files
| Path | What it holds |
|---|---|
| `crates/engine/src/send.rs:51-62` | `ExecutionResult::{Completed{response, sent, warnings, tests, script_logs}, Cancelled}` (not `Serialize`) |
| `send.rs:220-226` | `execute(id, ctx, cancel)` → `run(.., tab: None, &mut Ran)` |
| `send.rs:227-331` | `run`: `chain::plan`, prompts → `PromptRequired`, block count over chain, `self.gate(...)` (`:258`), dependency gate `Skip{count:0}` (`:264`), strict pre-check, dependency loop (child token, `discard(response)` `:308`, errors mapped to `ChainFailed` except Strict/Prompt/Locked/Script/TrustRequired) |
| `send.rs:338-695` | `send_one`: pre-request scripts → refreshed vars if written → `resolve` → file/cert check → auth → console `begin` → http → chain cache insert → post-response job → `apply_writes` → `ExecutionResult` |
| `send.rs:408` | `// Only sends from a tab go to history: not dependencies, not the CLI.` |
| `send.rs:843-933` | `pre_request`: a script error stops the send with `EngineError::Script` (a Failed console entry); cancel gives `None` |
| `send.rs:966` | `discard(response)` deletes spilled body files (the runner must call it for every response it does not keep) |
| `send.rs:986-997` | `execute_blocking` (fails with `BlockingInAsync` inside a runtime) |
| `engine/src/response.rs:530-600` | `send_for_tab` → `ResponseView` (tests and script_logs included) |
| `engine/src/trust.rs:37-46` | `ScriptGate {Run, None, Skip{count}}` |
| `trust.rs:75-82` | `check_send_trust` |
| `trust.rs:101-121` | `gate(s, blocks, mode)`: Trusted or `Run` → Run; Denied or `Skip` → Skip; Unknown+Ask → `TrustRequired` |
| `trust.rs:19-30` | `chain_blocks` |
| `model/src/scripts.rs:201-213` | `UntrustedScripts {Ask, Skip (default), Run}` |
| `model/src/scripts.rs:139-148` | `TestResult {name, passed, error, source: TestSource(Script\|Assertion), owner, elapsed_us}` |
| `model/src/vars.rs:59-77` | `VarScopes {global, collection, folders, environment, env_file, prompt, overrides, data, local}`; doc says "Iteration data (empty until data-driven runs exist)" |
| `model/src/vars.rs:108-119` | `SendContext {environment, env_file_vars, overrides, prompt_answers, strict, untrusted_scripts}` |
| `engine/src/vars.rs:281-327` | `scopes()`: overlay from `session.script_vars`; `data: Variables::new()` at `:323` |
| `engine/src/vars.rs:367-375` | `ScriptOverlay {globals, collections, environments}`: session-lifetime overlay (CLI `script_writes_in_memory` puts environment writes here too) |
| `engine/src/vars.rs:606-651` | `Working {request, local}`; `script_vars()` (folds `data` into `resolved`, `local` starts empty) |
| `engine/src/vars.rs:671-690` | `interpolate` copies `w.local` into `scopes.local` |
| `template/src/lib.rs:220-237` | `winners` precedence (data above overrides, local above data) |
| `script/src/lib.rs:55-101` | `ScriptJob`, `ScriptVars {global, collection, environment, resolved, local, environment_active}`, `ScriptInfo {request_name, request_id}` |
| `script/src/prelude.js:41-70` | scopes and `resolve` (local, then values a script set, then `resolved`) |
| `script/src/prelude.js:202-207` | `pm.info.iteration: 0` |
| `engine/src/lib.rs:77-108` | `SharedOptions` (`settings_path`, `data_dir`, `network`, `script_limits`, `script_writes_in_memory`) |
| `engine/src/lib.rs:270-311` | `Session` (`chain`, `script_vars`, `trust_denied`, `env_values`) |
| `engine/src/chain.rs:34-98` | `ChainCache` keyed by `(Id, Option<env Id>)`, 8 MiB per body, 64 MiB total |
| `engine/src/chain.rs:101-144` | `Plan {env, sends, prompts}`, `plan()` |
| `engine/src/chain.rs:217-226` | `resend` policy (template default `Never`, `template/src/lib.rs:194`) |
| `engine/src/ops.rs:399-432` | `requests_under(ws, id)`: depth-first request ids under a collection, folder or request |
| `engine/src/ops.rs:536` | `open_request_file` |
| `engine/src/export_collection.rs:75-112` | `open_item_path` (`.req.yaml`, or a dir with `_collection.yaml`/`_folder.yaml`; **not** a workspace root) |
| `engine/src/config.rs:740` | `find_environment_blocking(name_or_id)` |
| `engine/src/vars.rs:254` | `container_ancestry` |
| `workspace/src/lib.rs:164-200` | `order: Vec<String>` in the manifest and container meta |
| `workspace/src/lib.rs:992-1066` | `children()` ordering + warning `workspace.order_missing_file` |
| `crates/cli/src/main.rs:35-91` | `Command {Init, Send, Import, Export}`, `SendArgs` |
| `main.rs:93-104` | `Failure` enum |
| `main.rs:116-154` | exit mapping (0, 1, 130) |
| `main.rs:159-180` | `language()` (`--lang` > `LC_ALL` > `LANG` > `en`) |
| `main.rs:183-262` | clap help translated from `cli.ftl` |
| `main.rs:268-284` | `block_on` |
| `main.rs:463-473` | `settings_path()` ← `SENDROOK_DATA_DIR` |
| `main.rs:487-554` | `send()`: `SharedOptions{settings_path, data_dir: None, script_writes_in_memory: true, network: proxy Env + cacert}`, `Skip`, ctrlc → `cancel` |
| `main.rs:556-591` | `SENDROOK_SECRET_STORE` / `SENDROOK_SECRETS_PASSPHRASE` |
| `main.rs:674-686` | `print_tests` |
| `locales/{en,vi}/cli.ftl` | every CLI string; test lines `cli-test-pass` / `cli-test-fail` |
| `crates/cli/tests/send_scripts_support/mod.rs`, `acceptance_m5a/support.rs` | near-duplicate fixtures: a raw-TCP fixture server (`POST /echo`, `GET /status/404`), `team-api` workspace via `sendrook init` (trusted) + `untrusted_copy()`, `sendrook()` command with `SENDROOK_DATA_DIR`/HOME/XDG isolated and `SENDROOK_SECRET_STORE=none` |
| `crates/cli/Cargo.toml` | deps: engine, model, anyhow, clap, ctrlc; feature `acceptance`; only m1/m3b are declared as `[[test]]` here [INFERENCE: other acceptance dirs are registered elsewhere or by an autotests pattern; not checked] |
| `crates/cli/tests/no_hardcoded.rs` | bans letters in print-macro format strings in `cli/src` (`PROTOCOL_TOKENS = ["error[", "HTTP/"]`) |
| `crates/engine/tests/layering.rs:8-44` | allowed `sendrook-*` deps per crate |
| `deny.toml` | license allowlist: MIT, Apache-2.0 (+LLVM-exception), ISC, BSD-2/3, Unicode-3.0, Zlib, CDLA-Permissive-2.0, MPL-2.0, CC0-1.0 |

## Architecture: where `run_collection` fits
```
CLI run / Tauri runner_start
   └─ Engine::run_collection(target, RunOptions, progress: mpsc::Sender<RunEvent>, cancel) -> RunReport
        ├─ snapshot ids = requests_under(ws, target) (tree order) [filter by selection]
        ├─ trust: gate once over the run (count blocks of all ids) → fail early TrustRequired (Ask) or Skip warning once
        ├─ for it in 0..iterations: ctx_i = SendContext{data: row[it], ..}
        │     for id in ids: check cancel → self.run(id, ctx_i, cancel.child_token(), None, &mut Ran) → discard(response) → RunEvent
        │     delay between requests (tokio::select! sleep vs cancel.cancelled())
        └─ RunReport
```
- Variable persistence across a run comes for free: `ScriptOverlay` lives as long as the engine session, so `collectionVariables`, `globals` and (with `script_writes_in_memory`) environment writes carry over from request to request and from iteration to iteration, as in Newman.
- `pm.variables` locals reset on every send (`Working.local` is created per `pre_request`).
- The chain cache carries over too: a `{{response("A").body.x}}` in B reads the response A got earlier in the same run (the default policy `Never` reads the cache only).
- Chained dependencies (`plan.sends`) are sent inside `run` with their own scripts, and their tests are dropped (only the target's `tests` come back). They should not appear as run items.

## 1. Send pipeline and where the data row plugs in
- `run` takes **one** script gate per chain. If the runner just calls `run` per request, every request re-checks the gate; that is harmless, since the decision is the same.
  - For a run, call `gate` once up front over the union of all blocks, so the run fails before any network with `TrustRequired` (Ask), or emits `script.skipped_untrusted` per request (Skip, as it does today).
  - Recommendation: keep the per-request Skip warning; the report carries warnings per request anyway.
- `ExecutionResult::Completed` has no error and no request id or name. The runner must wrap it: `Err(EngineError)` → a per-request `error: ErrorInfo` (`code`, `message`, `detail` from `e.args()`, AR-62).
  - Pre-request script errors are `Err(EngineError::Script)`.
  - Post-response script errors come back as `warnings` (`scripts::warning`, `send.rs:621`), with whatever tests ran before the error.
  - [INFERENCE] The report should count a post-script error as a failure: it is a warning code `script.*` today, so the runner must detect it by code.
- Data row: set `SendContext.data`. It wins over `--var` overrides, matching the M3 contract ("data/local giữ chỗ M5 thắng chúng") and the template winners.
  - `prompt_answers` < data: prompt rows are not `data`, so a data column named like a prompt variable does not suppress the prompt. `references()` decides prompts from rows [INFERENCE; not verified]. The CLI has no prompt answers, so a prompt variable fails with `PromptRequired` unless a `--var` or data column covers it (check `prompt_fields` vs `scopes.data`).
  - Script side: add `ScriptVars.data` and `ScriptInfo.{iteration, iteration_count}`, filled from `ctx` in `pre_request` (`send.rs:860-878`) and the post job (`send.rs:600-608`); expose `pm.iterationData.{get, has, toObject}` and `pm.info.iteration` / `iterationCount` in `prelude.js`.
  - `script_vars(..., ctx, ...)` already receives `ctx`, so the data reaches `resolved` once `scopes()` fills it.

## 2. Order and enumeration
- Collections follow `sendrook.yaml` `order`; children follow `_collection.yaml`/`_folder.yaml` `order`, then by name. Items with no `order` entry go last, sorted by slug.
- `requests_under` (`ops.rs:399`) returns depth-first, folder-inline order; for a request id it returns just that request.
- Whole workspace: iterate `ws.collections` in order. CLI target resolution:
  - workspace dir (has `sendrook.yaml`) → all collections
  - `_collection.yaml`/`_folder.yaml` dir → `open_item_path`
  - `.req.yaml` → `open_request_file`
  - Recommend also `--folder <name|path>` [decision].
- `open_item_path` builds the session without a watcher or secret unlock. The CLI `run` should follow the `send` setup: `with_shared(SharedOptions{settings_path, script_writes_in_memory: true, network, ..})`, then `open_workspace` / `open_item_path`, then `secret_unlock_blocking`.
- Drafts: `send_one` resolves `current(s, id)` (draft if any). The CLI has none. The GUI runner (M5C) would send unsaved drafts [decision].

## 3. Cancel, console, history, progress
- Cancel: `CancellationToken` (`tokio_util`), with child tokens per dependency (`send.rs:296`). The CLI wires `ctrlc` → `cancel.cancel()` (`main.rs:532-534`); `ExecutionResult::Cancelled` → exit 130. Delay must be `tokio::select!` with `cancel.cancelled()` (tokio has `time`, workspace `Cargo.toml:87`).
- Console: every send has exactly one console entry (`console.begin/finish`), so a run of N×M sends fills the bounded console [INFERENCE: it is size-bounded, `retained_bytes`]. Acceptable.
- History: recorded only when `tab` is `Some` and a history state exists (`send.rs:408-418`). The CLI passes `data_dir: None`, so there is no history. A runner calling `run(.., None, ..)` records nothing, which matches the M5A scout recommendation (avoid flooding the 5,000 cap, AR-85).
- Progress: no `mpsc` users in the engine except the script reply channel (`scripts.rs:16`). Events use `broadcast` + the Tauri `forward()` (`app/src-tauri/src/lib.rs:376-393`). AR-52 says `tokio::mpsc` → Tauri event / stdout lines. Recommend `tokio::sync::mpsc::UnboundedSender<RunEvent>` (or bounded with `try_send`), parameter `Option<..>`.

## 4. CLI today
- Global flags: `--lang` (global, read before clap), `-h`, `-V`.
- `send <file> [-i] [--timing] [--env NAME|ID] [--var K=V]* [--env-file PATH] [--strict] [--cookie-jar FILE] [--cacert PATH]*`.
- `import <paths..> --workspace DIR [--dry-run]`; `export <path> --as ID [--env] [-o FILE]`.
- Output: body → stdout (spilled file streamed, then deleted); warnings `[code] msg`, `[test] pass|fail`, timing and errors `error[code]: msg` → stderr.
- No `--trust`, no `--format`, no `run`, no iteration flags.
- Environment variables: `SENDROOK_DATA_DIR` (settings and trust file), `SENDROOK_SECRET_STORE` (`os`/`file`/`none`), `SENDROOK_SECRETS_PASSPHRASE`.
- Exit codes: Engine, Output, CookieJar and ImportIncomplete → 1; Cancelled → 130; test failures → 0 (M5A D28: "exit code không đổi", AC-15.h asserts `Some(0)` with a failing test; M5A-CONTEXT:51 "M5B định exit theo test"). **Changing `send` to 1 on test failure means updating AC-15.h in `send_scripts.rs` and `acceptance_m5a/main.rs`.**
- Test harness: `assert_cmd` black-box with a raw-TCP fixture server, a fixture workspace from `sendrook init` (trusted via settings in `SENDROOK_DATA_DIR`) and `untrusted_copy()`. AR-101 forbids calling the internet. Suggest copying `acceptance_m5a/support.rs` to `acceptance_m5b/support.rs` and adding endpoints (e.g. `/status/<n>`, a slow endpoint for cancel and delay).

## 5. Dependencies
| Crate | In `Cargo.lock`? | Note |
|---|---|---|
| `serde_json` | yes, workspace dep (`preserve_order`) | add to the CLI, or serialize in the engine |
| `base64` 0.22 | yes, workspace dep (engine uses it) | for binary bodies in `--format json` |
| `tokio-util` | yes (`CancellationToken`) | — |
| `ctrlc` | yes (CLI) | — |
| `quick-xml` 0.42 | yes, transitive only | not needed |
| `csv` | **no** | MIT OR Unlicense; "Unlicense" is **not** in the `deny.toml` allow-list, but an OR expression passes on MIT [INFERENCE: cargo-deny evaluates SPDX OR, so this should pass; run `cargo deny check licenses` to confirm]. Pulls `csv-core`, `itoa`, `ryu`, `serde`. |
| `quick-junit` | **no** | Apache-2.0 OR MIT; pulls `quick-xml`, `chrono`, `indexmap`, `uuid`, `newtype-uuid`, `thiserror` [INFERENCE from crate knowledge] |

Recommendation: **hand-write the JUnit writer** (about 60 lines: escape `& < > " '`, strip XML-invalid control characters, `<testsuites><testsuite name tests failures errors time><testcase classname name time><failure message/>`). Put it in the engine (`report.rs`: `fn junit(&RunReport) -> String`, `fn json(&RunReport) -> serde_json::Value`) so the CLI guard `no_hardcoded.rs` does not flag the literal tag names and M5C reuses it for "Export JUnit". Use the `csv` crate for data files (RFC 4180 quoting, BOM, CRLF are where hand parsers go wrong).

## 6. ARCHITECTURE rules (verbatim, `agents/planning/sendrook/ARCHITECTURE.md`)
- `:44` **AR-04** | Frontend (Svelte) **không chứa nghiệp vụ**: không nội suy biến, không dựng request, không chạy script, không parse import. Chỉ sửa model và hiển thị. Cùng một collection gửi qua GUI và qua CLI phải ra cùng một wire request.
- `:65` **AR-10** | Mọi thực thể có `id` là **ULID** sinh khi tạo, không đổi khi rename/move. History, runner, tab GUI tham chiếu bằng id, không bằng đường dẫn.
- `:125` **AR-30** | Thứ tự trên là **duy nhất** và dùng chung cho GUI, CLI, runner. Không đường gửi nào bỏ qua engine.
- `:126` **AR-31** | Ưu tiên biến (thấp → cao), theo Postman: **global < collection < environment < data (iteration) < local (script)**. Folder variables nằm giữa collection và environment.
- `:127` **AR-32** | Biến không định nghĩa: giữ nguyên `{{x}}` trong request + ghi warning vào kết quả. CLI có `--strict` biến warning thành lỗi.
- `:128` **AR-33** | Kết quả luôn kèm **bản wire request thực tế đã gửi** (URL đã resolve, header cuối cùng kể cả auth/cookie/Content-Length) để debug — giống Postman Console.
- **AR-34** | Mọi lần gửi huỷ được bằng `CancellationToken`; huỷ = drop kết nối ngay, kết quả trạng thái `Cancelled`, không ghi lỗi giả.
- **AR-50** | `engine` sở hữu một `tokio` runtime multi-thread. API công khai của engine là `async`.
- **AR-51** | Script QuickJS không `Send` → chạy trên **thread pool riêng** (mỗi lần chạy 1 context mới, không giữ state giữa các request ngoài biến). Có timeout (mặc định 5s, qua interrupt handler) và memory limit (mặc định 64 MB).
- **AR-52** | Dữ liệu streaming (tiến độ download, message WebSocket/SSE/gRPC stream) đi qua `tokio::mpsc` → adapter chuyển thành Tauri event / dòng stdout. Không polling.
- **AR-60** | Type TypeScript **sinh tự động** từ type Rust (`specta` + `tauri-specta`). Cấm viết tay interface TS trùng với struct Rust. CI fail nếu bindings đã sinh lệch với code.
- **AR-62** | Lỗi qua IPC có dạng cố định `{ code: string, message: string, detail?: object }`; `code` ổn định (vd `http.timeout`, `workspace.parse`) để UI xử lý, `message` cho người đọc.
- **AR-70** | Crate thư viện: lỗi bằng `thiserror`, enum riêng từng crate. `anyhow` chỉ được dùng trong `cli` và `app`.
- **AR-71** | Crate thư viện cấm `unwrap`/`expect`/`panic!` ngoài test (`clippy::unwrap_used`, `expect_used` = deny). Lỗi parse file chỉ rõ file + dòng + cột.
- **AR-81** | Script sandbox: không fs, không process, không network trực tiếp; mạng chỉ qua `pm.sendRequest` → đi qua engine (có cookie/proxy/verify TLS như request thường).
- `:172` **AR-82** | **Workspace trust**: lần đầu mở workspace có script (clone từ git, import file) → hỏi "tin workspace này?" trước khi chạy script. Chưa tin → gửi request được nhưng bỏ qua script, báo rõ. CLI cần cờ `--trust` hoặc workspace đã trust.
- **AR-83** (start) | History và export tự che giá trị secret và token auth (`***`). Export collection mặc định không kèm giá trị biến secret. … (the rest covers snippet/Postman masking; relevant to report files: mask secrets in JSON/JUnit output too [INFERENCE])
- **AR-85** | History lưu request đầy đủ + response body tối đa 1 MB (phần dư cắt, ghi cờ `truncated`), giữ 30 ngày hoặc 5.000 bản ghi (cái nào tới trước), cấu hình được trong settings.
- **AR-101** | Test HTTP chạy với server local dựng trong test (axum/hyper), **không gọi internet**. TLS test dùng cert tự ký sinh bằng `rcgen`.
- **AR-110** | App và CLI theo SemVer, chung số phiên bản. `format_version` của workspace đánh riêng, chỉ tăng khi đổi định dạng file không tương thích ngược.
- **AR-112** | License: **MIT OR Apache-2.0** cho mọi crate và app; dependency có license không tương thích (GPL/AGPL) bị chặn bằng `cargo deny` trong CI.
- **AR-120** | **Core không sinh câu chữ cho UI hiển thị nguyên văn.** Lỗi có `code()` ổn định (`<domain>.<kind>`, AR-62) + trường có cấu trúc; cảnh báo là `Diagnostic { code, args, message }` (`sendrook-model`). `message`/`Display` tiếng Anh chỉ là fallback cho CLI + log. UI dịch theo `code` + `args`.
- **AR-121** | **Một nguồn bản dịch: Project Fluent (`.ftl`)** ở `locales/<lang>/*.ftl` … Rust (CLI) dùng `fluent-bundle`; frontend dùng `@fluent/bundle` đọc **cùng file**. Fluent xử lý số nhiều, giống/giới, biến — không ghép chuỗi bằng tay.
- **AR-122** | Key dịch: mã lỗi/cảnh báo dùng nguyên `code` (`http-timeout` sau khi đổi `.`→`-` theo cú pháp Fluent); chuỗi UI dùng `<màn-hình>-<phần>-<ý>` (vd `sidebar-request-new`). Cấm chuỗi hiển thị viết cứng trong component Svelte/Rust (lint trong CI: không literal hiển thị ngoài file `.ftl`).
- **AR-123** | Thiếu bản dịch → rơi về `en`, rồi về `code`; không bao giờ hiện chuỗi rỗng. CI kiểm mọi key có ở `en` thì cũng có ở `vi` (báo key thiếu/thừa).
- **AR-124** | Ngôn ngữ mặc định theo locale hệ thống (`sys-locale`), đổi trong Settings, áp ngay không cần khởi động lại. CLI: theo `LANG`/`LC_ALL`, cờ `--lang`. Lựa chọn lưu ở settings người dùng (app-data), **không** lưu vào workspace (workspace dùng chung team đa ngôn ngữ).
- **AR-134** | **Load test và lịch chạy dùng chung engine** (AR-30) — không pipeline gửi thứ hai; …
- Non-AR target at `:204`: "Binary CLI | < 20 MB, tĩnh, không cần runtime".
- **No AR fixes exit codes or the JSON schema.** They come only from ROADMAP `:26` / `:84` and REQUIREMENTS UC21/UC49 (`:92`, `:95`).

## 7. What M5C needs from the contract now
- ROADMAP `:84`: "M5B export (dự kiến): `Engine::run_collection(target, RunOptions, progress: mpsc) -> RunReport`, CLI `sendrook run`, `--trust`, `--format json`, reporter JUnit/JSON, exit code 0/1/2/130 → M5C (cửa sổ Runner), M6 (report HTML, lịch), M12 (CLI JSON)."
- Runner artboard (`docs/design/sendrook-ui/source/Runner.dc.html`) fields the report must carry:
  - **Run:** collection name; `finished_at` (shown as "Finished 23:12"); total duration ("4.8 s"); iterations count; passed/failed test totals ("31 passed / 2 failed"); avg ms; environment.
  - **Settings to echo back:** environment, iterations, delay ms, data file name + row count ("customers.csv · 3 rows"), **stop on first failure** switch, selected/ordered request ids ("Run order · drag to reorder", checkboxes ⇒ `RunOptions.requests: Option<Vec<Id>>` in caller order).
  - **Per iteration** (`:68-74`): index, the data row (shown "customer = acme"), total time, tests n/m.
  - **Per request:** request id (for "Open Request"), method, name, status code + reason ("404 Not Found"), time ms, tests n/m, resolved URL, `sent: SentRequest` ("Show Sent Request", AR-33), failed checks (name + error), script console excerpt (`script_logs`), warnings, error.
  - **CI line:** `sendrook run . --env Staging --iterations 3 --data customers.csv --reporter junit,json,html` (`:45-46`). This fixes the flag names `--iterations`, `--data`, `--reporter` (comma list). `html` belongs to M6.
  - **Not drawn:** progress or Stop (M5C will need `RunEvent::{Started{total}, RequestStarted, RequestDone(item), IterationDone, Finished}` plus cancel).
- The model types should derive `specta::Type` + `Serialize` (AR-60), so M5C gets bindings without a contract change.

## 8. Open decisions (with recommendation)
1. **Data file formats.** Recommend CSV (header row = variable names, RFC 4180, UTF-8 with optional BOM, via the `csv` crate) and JSON (a top-level array of flat objects; non-string values stringified, as Newman does). Detect by extension (`.csv` / `.json`), with an explicit error code such as `runner.data_invalid` / `runner.data_unsupported` and a row/line arg.
2. **Iterations vs data rows.** Recommend Newman semantics: without `--iterations`, iterations = number of rows (1 if no data); with `--iterations N` > rows, the last row repeats. Use `SendContext.data` (data scope). Add `pm.iterationData` and `pm.info.iteration` (0-based, like Postman) and `iterationCount`.
3. **Persistence across iterations.** Recommend keeping the engine-lifetime `ScriptOverlay` (env, collection and global writes carry over across requests and iterations, Newman-like); locals reset per send. The CLI keeps `script_writes_in_memory: true` (M5A D3).
4. **Delay.** Recommend `--delay-request <ms>` (Newman name), or `--delay` per the artboard, as a pause **between** consecutive requests (not before the first, not after the last), cancellable. Default 0.
5. **Bail / stop on failure.** Recommend `--bail` (alias "stop on first failure", `RunOptions.stop_on_failure`). It stops after the first request with a failed test or an error. The report marks the remaining requests as not run (`skipped` count), and the exit code still reflects the failure.
6. **Errors mid-run.** Recommend: a request error (network or script error) is recorded and the run **continues** (Newman default). These stop the run: `TrustRequired`, `PromptRequired`, `Strict`, `SecretError::Locked`, an unknown env/target (setup errors), and cancel.
7. **History recording.** Recommend no history entries for runner sends (already the case for `tab: None`). Optionally keep the last N `RunReport`s in the data dir later (M5C/M6).
8. **Report flags and paths.** Recommend `--reporter junit,json` (comma list, artboard), `--reporter-junit-export <file>` / `--reporter-json-export <file>`, defaulting to `./sendrook-reports/<collection>-<timestamp>.{xml,json}` as Newman does. Simpler alternative: `--junit <file> --json-report <file>`. Never mask nothing: run secrets through the console redaction (`ConsoleRecord.secrets()`); do not dump bodies into the report by default (AR-83, AR-72).
9. **`--format json`.** For `send`: one JSON object on stdout, `{schema: "sendrook.send/1", request {id, name}, response {status, reason, version, url, headers, body {encoding: "utf8"|"base64", text, truncated}, size, timing}, sent, tests, warnings [{code, args, message}], error?: {code, message, detail}}`, plus a `--body-limit` default. For `run`: `{schema: "sendrook.run/1", ... RunReport}`. Version with a `schema` string and treat it as SemVer-stable (AR-110); stderr stays human-readable. Serialize in the engine (`serde_json`), not with `write!` in the CLI (guard).
10. **Exit codes.** Recommend 0 = everything passed; 1 = at least one test failed and no errors; 2 = at least one request/setup error (wins over 1 when mixed: "error > fail"); 130 = cancelled (wins over everything). This changes today's mapping, where engine errors exit 1; that needs a decision on whether `send` errors move to 2 as well. Recommend yes, for `send` and `run` together, and update M5A AC-15.h (`send` with a failing test → 1) plus any existing `cli` tests asserting `code(Some(1))` for engine errors (grep `code(), Some(1)` in `crates/cli/tests`).
11. **Trust in CI.** Recommend `--trust` = `UntrustedScripts::Run` for this invocation only; it does **not** write `trusted_workspaces`. Without it the run uses `Skip` with `script.skipped_untrusted` (as `send` does), and tests are absent, not failed. Optionally `--require-trust` exits 2 when skipping, which is useful in CI so a missing `--trust` does not silently pass. Also add `--trust` to `send`.
12. **Drafts in the GUI runner (M5C).** Recommend that `RunOptions` carry `use_saved: bool`, or that the runner always sends saved files. Postman runs saved requests. This needs a `current()` bypass in `send_one`.
13. **Workspace-root target.** `open_item_path` rejects a workspace root. Recommend the `run` path resolution `.req.yaml` | container dir | workspace root (all collections in `sendrook.yaml` order) and `--folder <name>` (repeatable) to narrow.
14. **Report data model.** Recommend in `sendrook-model`:
    - `RunReport {schema_version, target {id, name, kind}, environment, started_unix_ms, finished_unix_ms, duration_us, iterations: Vec<RunIteration {index, data: Variables, items: Vec<RunItem>}>, totals {requests, failed_requests, errors, tests, tests_failed, skipped}, cancelled: bool}`
    - `RunItem {request_id, name, path, method, url, status, reason, elapsed_us, tests, warnings, script_logs, sent, error: Option<ErrorInfo>}`
    - all with `specta`, so M5C bindings come for free.

---
To check:
- `cargo deny check licenses` after adding `csv`: "Unlicense" is not in the allow-list, and I'm relying on the MIT side of its OR licence.
- Grep `crates/cli/tests` for existing `Some(1)` exit-code assertions before changing engine-error exits to 2.
- The `PromptRequired` vs data-column interaction: I didn't verify whether a data column covers a prompt variable (`vars.rs` `references`/`prompt_fields`).