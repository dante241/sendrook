# M7B plan review 1: `M7B-CONTEXT.md` + `M7B-01-PLAN.md` (+ `research/discuss.md`)

Reviewed 2026-12-14 against `~/.omp/skills/feature/references/plan.md`, REQUIREMENTS (UC24, UC50), ROADMAP (M7B line + M7A→M7B contract), ARCHITECTURE (AR-xx quoted under `### Luật trích`), `agents/KNOWLEDGE.md` (red hosts, no new test binaries, file ownership, verify real + scoped, fidelity src_hash), `.omp/rules/rust-tests.md`. M7A symbols checked with `codegraph query` and source reads at HEAD `63715fb3` (= `M7B_BASE`, confirmed). Crate metadata checked on crates.io (tonic 0.14.5, tonic-reflection 0.14.5, tonic-prost 0.14.5, prost-reflect 0.16.5, protox 0.10.0). MCP rules checked against modelcontextprotocol.io 2026-07-28 (`basic/versioning`, `server/discover`, `transports/stdio`, `transports/streamable-http`).

**Verdict: NEEDS-FIX**: 6 P1 · 15 P2 · 8 P3.

What holds up:
- UC24 and UC50 both have ACs: reflection + `.proto` (AC-05/06), unary + 3 streaming shapes (AC-07/08/09), stdio + Streamable HTTP (AC-12/13), list/call tool/resource/prompt (AC-14), JSON-RPC log (AC-16/21.i), saved as a request kind in a collection (AC-01/02/03).
- Every AC-NN is in ≥1 code task and in TZ. T0a covers AC-01..18, T0b AC-03, AC-19..22, scripts cover AC-23..25.
- The 4 `[manual]` clauses (AC-03.h, AC-04.i, AC-06.f, AC-12.k) are things scripts can't observe: a native menu, the public network, an OS dialog, a real `.app`.
- `M7B_BASE` equals HEAD. AC-25.d uses `:(glob)` pathspecs (KNOWLEDGE M7A TZ lesson).
- TZ is a script that writes a log and tails the failing step (KNOWLEDGE). Verify filters use one filter per command, and the i18n step does `touch build.rs` with `CARGO_TARGET_DIR` only.
- Dependency licences are MIT / Apache-2.0, which `deny.toml` allows. MSRV 1.82/1.85 is ≤ 1.98.
- Layering ignores dev-deps (`layering.rs:183`), so the fixture dev-deps on app/cli are fine.

---

## P1: blocks coding

### P1-1 · PLAN T3 (+ T16/T17 ownership) · `pnpm -C app/ui check` in T3's verify cannot pass after `bindings.ts` is regenerated
**What's wrong.** T3 regenerates `bindings.ts`, which adds `'grpc' | 'mcp'` to `RequestKind` and `commands: number` (required, since `u32`) to `ScriptCensus`. Four kinds of edit then fail `svelte-check`, all in files T3 does not own:
- `app/ui/src/lib/ui/method.ts`: `const KINDS: Record<Exclude<RequestKind, 'http'>, …> = { graphql, websocket, sse }` is exhaustive, so a missing `grpc`/`mcp` key is a type error. T16 owns this file.
- `ScriptCensus` object literals without `commands`: `app/ui/src/dev/fixture-data.ts:886,913` (T17), `app/ui/src/lib/components/runner/runner-fixtures.ts` and `app/ui/src/lib/components/trust/trust-alert.test.ts` (nobody), and `app/ui/src/lib/trust.ts:25` `trustOf()` (nobody).

T3's verify ends with `pnpm -C app/ui check`, so T3 can never go green inside its `[file:]` list.

**Fix.** Add to T3 `[file:]`: `app/ui/src/lib/ui/method.ts, app/ui/src/lib/trust.ts, app/ui/src/dev/fixture-data.ts, app/ui/src/lib/components/runner/runner-fixtures.ts, app/ui/src/lib/components/trust/trust-alert.test.ts`. Add to the T3 description:
> bước green: `kindLook` thêm `grpc`/`mcp` (`{cls: 'm-other', short: 'GRPC'|'MCP'}`, khoá `KINDS` đủ), mọi literal `ScriptCensus` thêm `commands`, `trust.ts` `trustOf` đọc `detail.commands`.

T16 then only adds the tooltip/test for `kindLook`. Update the ownership line: `method.ts` T3 → T16, and `fixture-data.ts` T3 → T17 (T17 already depends on T3).

### P1-2 · PLAN T1 `[file:]` · the green step must edit files T1 does not own, or `cargo check --workspace` stays red
**What's wrong.** Adding fields and variants breaks exhaustive code outside T1's list. Checked at HEAD:
- `crates/template/src/lib.rs:248-270`: `match field { TemplateField::Url … Multipart }` has no `_` arm. The new `GrpcMessage`, `McpCommand`, `McpEnv`, `McpArguments` variants fail to compile. The ownership header says "`crates/template/src/` T1 → T9 → T12", but T1's `[file:]` leaves it out.
- `crates/import/src/curl.rs:393`, `har.rs:95`, `insomnia.rs:279,320`, `postman.rs:205`, `openapi.rs:311`, `bruno/map.rs:167` build `Request { … }` literals with no `..`. They break once `grpc` and `mcp` fields are added.
- `crates/import/src/export/har.rs:476`: `match r.kind { Websocket, Sse, Http | Graphql }` is exhaustive over `RequestKind`.

T1's verify (`cargo check --workspace --all-targets --all-features`) cannot pass without these edits. T14, which owns `crates/import/src/`, runs much later.

**Fix.** Add to T1 `[file:]`: `crates/template/src/lib.rs, crates/import/src/` (T14 already runs after T1). Add to the description:
> quét literal `Request {..}` + `match` trên `RequestKind`/`TemplateField` ở mọi crate kể cả `crates/import/src/**` và `crates/template/src/lib.rs`; `export/har.rs` `kind_skipped` thêm `Grpc => "grpc"`, `Mcp => "mcp"` (hành vi export đầy đủ vẫn ở T14).

Update the ownership line: `crates/import/src/**` T1 → T14.

### P1-3 · PLAN T1/T6/T10/T11 · `sendrook-mcp` Cargo.toml and module ownership contradict the MCP contract
**What's wrong.**
1. The contract has `stdio::StdioTransport::new(stdin: ChildStdin, stdout: ChildStdout, stderr: ChildStderr)`. These are `tokio::process` types, and T10's tests spawn `files-mcp.mjs` via `tokio::process`. Yet T1 says "tokio `process` chỉ ở engine", and only T1 may edit `crates/mcp/Cargo.toml`. `cargo test -p sendrook-mcp` builds without the engine in the graph, so feature unification doesn't help, and T10 cannot compile.
2. For mcp, T1 owns only `crates/mcp/Cargo.toml, src/lib.rs, src/error.rs`. For grpc it owns all of `crates/grpc/`. But T6 needs `#[cfg(feature = "fixture")] pub mod fixture;` in `crates/mcp/src/lib.rs`, and T11 needs `pub mod http;` there. The header gives `lib.rs` only "T1 → T10", so T6 (which runs in parallel with T10) and T11 cannot declare their modules.

**Fix.** Make T1 `[file:]` `crates/mcp/` (same as `crates/grpc/`), and add to the description:
> `crates/mcp/Cargo.toml`: `tokio = { workspace = true, features = ["process", "io-util"] }`, feature `fixture = []`; `lib.rs` khai đủ `pub mod {transport, stdio, client, http, error}` + `#[cfg(feature = "fixture")] pub mod fixture;`, mỗi module là khung có `#[cfg(test)] #[path = "<mod>/tests.rs"] mod tests;` + `tests.rs` rỗng.

Delete "tokio `process` chỉ ở engine". Write "tokio `process`: `sendrook-mcp` (normal) + `sendrook-engine` (normal, spawn)". Then drop the "T1 → T12" exception for `crates/engine/Cargo.toml`, since T1 adds it.

### P1-4 · PLAN T7/T8/T10/T11/T12/T13/T14/T15 · `[red:]` misses test-binary host files, so `engine_red` sees 0 tests or trips the guard
**What's wrong.** KNOWLEDGE (2026-12-13, M6A): "engine red-first guard treats any file of the test binary that is not listed in `tests` (e.g. `tests/runner/main.rs` `mod` lines…) as non-test". If a red file's `mod` line lives in a file that isn't red, it is stashed as code, the new module never compiles, `cargo test … <filter>` runs 0 tests and exits 0, and red cannot fail.
- T12 adds `mod mcp_stdio; mod mcp_connect; mod mcp_calls; mod mcp_history;` to `crates/engine/tests/runner/main.rs` (in `[file:]`, not `[red:]`).
- T13 adds `mod rpc_skip;` to `runner/main.rs` (not in `[red:]`).
- T14 adds `mod export_kinds;` to `runner/main.rs`, which is in neither its `[file:]` nor its `[red:]`.
- T15 adds `mod rpc_live;` to `app/src-tauri/tests/run_ipc/main.rs` (not in `[red:]`).
- T10 and T11: the `#[cfg(test)] #[path] mod tests;` line sits in `client.rs`/`stdio.rs`/`http.rs`. These are code files T10/T11 create, so the red tests never compile. The same applies to T7/T8 unless T1's grpc stubs already declare `mod tests` (not stated).

**Fix.**
- T12 `[red:]`: prepend `crates/engine/tests/runner/main.rs`.
- T13 `[red:]`: add `crates/engine/tests/runner/main.rs`.
- T14: add `crates/engine/tests/runner/main.rs` to both `[file:]` and `[red:]`.
- T15 `[red:]`: add `app/src-tauri/tests/run_ipc/main.rs`.
- T1 description (grpc and mcp): "mọi module khung (`proto`, `skeleton`, `json`, `services`, `channel`, `codec`, `reflection`, `call`, `status`, `transport`, `stdio`, `client`, `http`) có sẵn dòng `#[cfg(test)] #[path = "<mod>/tests.rs"] mod tests;` và `tests.rs` rỗng", so the red files of T7, T8, T10 and T11 compile with no code change.

### P1-5 · PLAN T20 verify, TZ, CONTEXT AC-23 Verify column · `compare.py --evidence <M7B>` without `--screens` fails, and the 24 pairs that lose their M7B mask are never re-scored
**What's wrong.**
1. `compare.py` scores every pair in `screens.json` (52 today, 54 after T17). For any pair whose png/json isn't in `<evidence>/app/`, it returns `FAIL · missing capture` (`evaluate()`, line 269). T20 captures "2 cặp", so the gate exits 1 on the other 52.
2. `runner-light` and `runner-dark` FAIL today (98.08 % / 0.946, 98.12 % / 0.942; `USER-REVIEW.md` M7A, pending the user). A full-set gate cannot be green until the user decides.
3. AC-23.d / T17 delete the `phase: "M7B"` mask from 24 pairs: main-light, main-vi, main-dark-dark, auth-types, editor-details, sidebar-ops, workspace-switch, new-workspace, onboarding, error-toast, empty-state, shortcut-sheet, palette ×2, cookies ×2, file-conflict, import ×2, drag-drop, code-snippet, prompt-vars, scripts-tests, workspace-trust. Their sidebar Protocols rows (now GRPC/MCP badges) become scored. With only 2 pairs captured, nothing proves these 24 still pass.

**Fix.**
- T20: "`capture.js` chụp **mọi** cặp vào `evidence/fidelity` của M7B + 4 màn responsive".
- T20 verify, TZ step and the AC-23 Verify column: `python3 tools/fidelity/compare.py --evidence agents/planning/sendrook/phases/M7B-grpc-mcp/evidence/fidelity --screens grpc,mcp,main,main-dark,auth-types,editor-details,sidebar-ops,workspace-switch,new-workspace,onboarding,error-toast,empty-state,shortcut-sheet,palette,cookies,file-conflict,import,drag-drop,code-snippet,prompt-vars,scripts-tests,workspace-trust`. Screen names come from `screens.json` `screen`. `runner` stays out while USER-REVIEW is open; add a line to AC-23: "cặp `runner-*` không chấm ở M7B (USER-REVIEW M7A)".
- AC-23.a: "`compare.py` các màn trên PASS ngưỡng M4R D45 (2 cặp mới + 24 cặp bỏ mask M7B), ảnh không stale".

### P1-6 · PLAN T20 `[depends:]` · captures go stale when T13/T14/T15 merge after T20
**What's wrong.** `compare.py` hashes `app/ui/src` + `locales` (`HASH_PATHS`, line 43). Any later edit there turns every pair into `stale capture`, which is a FAIL (KNOWLEDGE 2026-12-13: "Recapture as the LAST step… after all merges"). T13 edits `locales/{en,vi}/cli.ftl`. T15 changes `commands/mcp.rs` and any doc or signature change regenerates `app/ui/src/lib/bindings.ts`. T14 may add Fluent keys. T20 depends only on T17, T18, T19. On the critical path (T12 → T13 → T14), T20 finishes first, and TZ then fails AC-23.a.

**Fix.** T20 `[depends: T1, T3, T13, T14, T15, T16, T17, T18, T19]`. Add `app/ui/src/lib/bindings.ts` to T15 `[file:]`, with the verify prefix `UPDATE_BINDINGS=1 cargo test -p sendrook-app --test bindings` (only when T15 changes a command doc comment). Add to T20's description: "chạy sau mọi task sửa `app/ui/src`, `locales`, `bindings.ts`; không task nào sau T20 được sửa các đường dẫn đó".

---

## P2: fix before coding

### P2-1 · PLAN T1/T9/T12 · the gRPC/MCP drivers can't use the session `Registry` without editing `session.rs` (T1-only)
**What's wrong.** `Registry::{claim, release, cmds, log}` are private (`session.rs:151-190`, `fn`, not `pub(crate)`). `Live` holds only `cmds: mpsc::Sender<(SessionCmd, oneshot<Result<(), EngineError>>)>`, so it has no way to return `Vec<McpEntry>` / `McpCallResult` for `mcp_list`/`mcp_call` "qua slot phiên". The history `Entry` lives in the private `session/history.rs`. `crates/engine/src/{grpc,mcp}.rs` are siblings of `session`, not children, so they can't reach any of this. The header says `session.rs` is T1-only, and T1's description defines no shared driver API.

**Fix.** Pick one and write it into the plan:
- (a) Add `crates/engine/src/session.rs, crates/engine/src/session/` to T9 and T12 `[file:]`, with the ownership chain "T1 → T9 → T12" (like `send.rs`).
- (b) Extend T1: "`Registry::{claim, release, cmds, log}` + `history::Entry` thành `pub(crate)`; `Live` thêm `mcp: Option<Arc<sendrook_mcp::client::Client>>` (set bởi driver MCP, `mcp_list`/`mcp_call` lấy qua `Registry::mcp(tab)`)", plus the matching **Hợp đồng chung › Engine** line.

### P2-2 · CONTEXT AC-12/AC-17/AC-21.k + Fluent + PLAN T3/T19 · trust prompts for local MCP commands say "0 scripts"
**What's wrong.** `ScriptCensus.commands` counts stdio requests, but `total` stays the script count. For `rpc-api` (no scripts) the user sees:
- From the `workspace.trust_required` message in `errors.ftl:258`: "rpc-api has 0 scripts; trust the workspace to run them".
- In `TrustAlert` (`trust-body`): "This workspace has 0 scripts (). They run in a sandbox…".
- In the hint: "Without trust you can still send every request; scripts… are skipped". This is wrong for MCP: D30 refuses the request, it doesn't skip it.

`trust.ts` `trustOf()` ignores `commands`. No Fluent key, clause or owner covers any of this. AC-12.d/AC-17.f/AC-21.k check only the code.

**Fix.**
- **Hợp đồng chung › UI › Fluent** `trust.ftl`: add `trust-part-commands = { $count -> [one] 1 local command *[other] { $count } local commands }` and `trust-hint-commands = Local MCP commands do not start until you trust this workspace.`
- `errors.ftl` `workspace-trust_required`: add a `$commands` branch: "{ $name } has { $total } scripts and { $commands } local commands; trust the workspace to run them". Keep `total`/`commands` in `detail`.
- New clauses:
  - "AC-12.l: `workspace.trust_required` của `Local tools` có `detail.commands == "2"`, `detail.total == "0"`; message en chứa `2 local commands`".
  - "AC-21.m: `TrustAlert` cho `Local tools` hiện `2 local commands`, không có `0 scripts`".
- Owners: T1 (`errors.ftl`), T3 (`trust.ftl`), T19 (`TrustAlert.svelte` parts + `trust.ts`; add `app/ui/src/lib/components/trust/TrustAlert.svelte, app/ui/src/lib/trust.ts` to T19 `[file:]`).

### P2-3 · PLAN T0b `[depends:]` · uses the gRPC/MCP fixtures without depending on T2/T6
T0b says "MockRuntime, fixture gRPC/MCP như T0a", and its verify compiles `--features acceptance --test acceptance_m5a --no-run`. `sendrook_mcp::fixture::{http, stdio_script}` only exist after T6, and `fixture::spawn` is real only after T2. **Fix.** T0b `[depends: T1, T2, T3, T6]`.

### P2-4 · PLAN T11 `[file:]` · "client xử lý `SessionExpired` = init lại một lần" edits `client.rs` (T10)
**Fix.** T11 `[file:]` add `crates/mcp/src/client.rs, crates/mcp/src/client/tests.rs`. Add the ownership line "`crates/mcp/src/client.rs` T10 → T11"; T11 already depends on T10.

### P2-5 · PLAN T16/T18 `[file:]` · App.svelte and CheatSheet.svelte are missing
**What's wrong.**
- `requestPane` is in `app/ui/src/App.svelte:854-889` (`{#await kind === 'graphql' ? loadGraphqlEditor() : loadRealtimeEditor()}`).
- The palette handlers `'new-request-graphql': { run: () => newRequest('graphql') }` are in `App.svelte:543-545`.
- `sendByKind` (Mod+Enter, AC-20.e) is in `App.svelte`.
- Adding `new-request-grpc` / `new-request-mcp` to `COMMAND_IDS` fails type checking until the commands are placed in `CheatSheet.svelte` `GROUPS` (`_placed: … extends never`, line ~74).

T16 lists none of these files, and neither does T18.

**Fix.**
- T16 `[file:]` add `app/ui/src/App.svelte, app/ui/src/lib/components/shortcuts/CheatSheet.svelte` (plus `protocols/GraphqlEditor.svelte, protocols/RealtimeEditor.svelte` if their `REQUEST_KINDS` kind picker must list gRPC/MCP).
- T18 `[file:]` add `app/ui/src/App.svelte` (`sendByKind` routes `grpc` → Invoke), with ownership "App.svelte T16 → T18".

### P2-6 · PLAN header ownership `locales/**` · T18/T19 cannot add the Fluent keys the editors will need
**What's wrong.** `locales/**` is owned T1 → T3 → T13. The Fluent contract has no keys for:
- empty states (no services loaded, no tools, no result yet)
- the resources/prompts filter placeholder (only `mcp-filter-tools`)
- the JSON-field error in `SchemaForm` (AC-21.g)
- the `#` / `+ms` column headers
- the command/URL placeholders

AC-22.c (vi without English) then forces hard-coded strings or an ownership breach.

**Fix.** Ownership: `locales/{en,vi}/grpc.ftl` T3 → T18, `locales/{en,vi}/mcp.ftl` T3 → T19. Add these to T18/T19 `[file:]` and add `touch crates/i18n/build.rs && CARGO_TARGET_DIR="$PWD/target" cargo test -p sendrook-i18n` to their verify. Contract sentence: "key mới chỉ trong `grpc.ftl`/`mcp.ftl`, en + vi".

### P2-7 · PLAN T1/T3 verify · existing dependency and command pins break outside the scoped verify
**What's wrong.**
- `crates/model/tests/m2_model.rs:529` `ac30_d_new_rust_deps_are_exactly_the_m2_set_in_workspace_dependencies` is a plain test binary: it chains `PROTOCOL_RUST_DEPS` etc. and `assert_eq!(added, expected)`.
- `app/src-tauri/tests/acceptance_m2/contract.rs`: `LATER_RUST_DEPS` (line 407, `new_dependencies_are_only_the_planned_crates…`) and `LATER_COMMANDS` (line 89, `capability_covers…exactly_the_command_permissions`), both `--features acceptance`.

Adding tonic/prost/… plus `sendrook-grpc`/`sendrook-mcp` (T1) and 5 commands (T3) breaks them. T1's verify runs only `m3_model m7b`, and T3 neither owns `acceptance_m2/contract.rs` nor runs it, so the breakage first shows at TZ.

**Fix.**
- T1: green step "thêm `RPC_RUST_DEPS` vào `m2_model.rs` và `LATER_RUST_DEPS` ở `acceptance_m2/contract.rs`". Verify add `cargo test -p sendrook-model` (whole crate, seconds) and `cargo test -p sendrook-app --features acceptance --test acceptance_m2 new_dependencies`.
- T3: `[file:]` add `app/src-tauri/tests/acceptance_m2/contract.rs`. Green step "`LATER_COMMANDS` thêm 5 lệnh". Verify add `cargo test -p sendrook-app --features acceptance --test acceptance_m2 capability_covers`.

### P2-8 · PLAN T1 dependency sentence · "tonic codegen-only" is not exact enough to keep `axum` out, and fixture deps are unowned
**What's wrong.**
- tonic 0.14 `default = ["router", "transport", "codegen"]`, and `router = ["dep:axum", …]` (crates.io, checked). A plain `tonic = "0.14"` drags in `axum` + hyper server, and AC-25.c only catches that at TZ.
- `fixture::spawn` needs hyper `server` (workspace `hyper` has `["client", "http2"]` only), `rcgen`, `tokio-rustls`. T2 cannot edit Cargo.toml, and T1 lists none of these.
- `cargo deny check` (advisories included) runs only in TZ.

**Fix.** T1 description, write the exact lines:
> `[workspace.dependencies]`: `tonic = { version = "0.14", default-features = false, features = ["codegen"] }`, `tonic-prost = "0.14"` (nếu `tonic-reflection` client cần), `tonic-reflection = { version = "0.14", default-features = false }`, `prost = "0.14"`, `prost-types = "0.14"`, `prost-reflect = { version = "0.16", features = ["serde"] }`, `protox = { version = "0.10", default-features = false }`, `tower = { version = "0.5", default-features = false }`, `sendrook-grpc = { path = "crates/grpc", version = "0.1.0" }`, `sendrook-mcp = { path = "crates/mcp", version = "0.1.0" }` (`wildcards = "deny"`); `crates/grpc` feature `fixture = ["dep:rcgen", "dep:tokio-rustls", "hyper/server", "tonic-reflection/server"]` (hoặc bỏ `tonic-reflection/server` nếu fixture trả descriptor set tay, chọn một ở T1).

T1 verify add: `cargo deny check && ! cargo tree -e normal | rg -q 'axum|aws-lc-rs|webpki-roots|reqwest|rmcp'`.

### P2-9 · CONTEXT Hợp đồng chung › HTTP · `H2Conn`/`h2_connect` signature lacks its generic body parameter
The contract writes `H2Conn { pub sender: hyper::client::conn::http2::SendRequest<B>, … }` and `h2_connect(..) -> Result<H2Conn, HttpError>` with no `<B>`. T5's red tests (`tls_info/h2_connect.rs`) and T8 compile against it. **Fix.** Replace with:
> `pub async fn h2_connect<B>(url: &Url, settings: &EffectiveSettings, opts: &SendOptions, cancel: CancellationToken) -> Result<H2Conn<B>, HttpError> where B: http_body::Body + Send + Unpin + 'static, B::Data: Send, B::Error: Into<Box<dyn std::error::Error + Send + Sync>>`; `pub struct H2Conn<B> { pub sender: SendRequest<B>, pub timing: Timing, pub tls_info: Option<TlsInfo>, pub origin: Url }`; test T5 dùng `http_body_util::Full<Bytes>`, T8 dùng `tonic::body::Body`.

### P2-10 · CONTEXT AC-13.d + D29 · the era fallback keys on `-32601` only, which the 2026-07-28 spec forbids, and silent legacy servers hang
**What's wrong.** The spec (`basic/versioning`, backward compatibility) says: "The fallback MUST NOT be keyed to one specific error code: legacy servers respond to unknown pre-initialize requests with implementation-defined errors (commonly `-32601` or `-32602`) or not at all", and "does not respond within a reasonable timeout → legacy". As written, the stdio client falls back only on `-32601`. A server that answers `-32602`/`-32600`, or stays silent (some SDKs drop requests sent before `initialize`), waits until `mcp.timeout` (60 s) and fails.

**Fix.**
- D29 / Hợp đồng MCP: "probe `server/discover`: kết quả hợp lệ có `supportedVersions` chứa `2026-07-28` → modern; **mọi** lỗi JSON-RPC, hoặc không trả lời trong `PROBE_TIMEOUT = 3 s` → legacy `initialize`".
- Fixture: `--era legacy-silent` (ignores `server/discover`) and `--era legacy-32602`.
- Clause: "AC-13.j: `--era legacy-32602` → legacy; `--era legacy-silent` → `initialize` gửi sau ≥ 3 s, < 4 s, `Ready {era: legacy}`".
- Owner T10 (client) and T6 (fixture).

### P2-11 · CONTEXT clauses · two codes in **› Mã** have no clause: `mcp.version_unsupported`, `mcp.list_truncated`
Checked by script: each other new code appears in a clause. Untested codes will ship unchecked. **Fix.**
- "AC-13.k: `initialize` trả `protocolVersion` không thuộc {`2025-11-25`, `2025-06-18`, `2025-03-26`, `2024-11-05`} (fixture `--version 1999-01-01`) → `Closed {by: error}` với `mcp.version_unsupported {version: "1999-01-01"}`". Add `2024-11-05` to D29's accepted list for stdio: its stdio framing is identical, and many published stdio servers still answer it. Only the 2024-11-05 HTTP+SSE transport is out of scope.
- "AC-14.k: server phân trang vô hạn (fixture `--endless-pages`) → `mcp_list` dừng ở `LIST_CAP` 1 000 mục + cảnh báo `mcp.list_truncated {kind: "tool"}` trong log".
- Owners T6 (fixture flags), T10, T12.

### P2-12 · CONTEXT (no clause) + PLAN T1 · `Engine::send` on a gRPC/MCP request is not refused
`send.rs:335` refuses only `Websocket | Sse` (`SendKindUnsupported`). After T1, a `kind: grpc|mcp` request reaching the plain HTTP path (`request_send` IPC, `send_with`) would be sent as HTTP to `grpc://…` or `stdio:`. **Fix.** T1 (owner of `send.rs` first):
> `matches!(kind, Websocket | Sse | Grpc | Mcp)` → `send.kind_unsupported {kind}`

Clause: "AC-07.k: `Engine::send(Greeter.SayHello)` / `send(Local tools)` → `send.kind_unsupported {kind: grpc|mcp}`, không process, không kết nối". Add to T1's red (`codes_m4c/m7b.rs` or `m3_model`) or T9's.

### P2-13 · CONTEXT AC-17.a/c/d/e · the CLI file path does not exist on disk
`rpc-api` is created through `create_workspace` (engine save), so `Greeter.SayHello` is written as `collections/rpc/greeter-sayhello.req.yaml` (`slugify`: `.` → `-`, lowercase). `sendrook send RPC/Greeter.SayHello.req.yaml` points at nothing, so tester and dev will diverge. **Fix.** In AC-17, use `sendrook send collections/rpc/greeter-sayhello.req.yaml --env Local` (and `greeter-sayhellostream`, `greeter-chat`, `local-tools`, `remote-tools`). Add the file-name constants to **Fixture chung › Workspace `rpc-api`** (as M7A `support.rs` `COUNTRIES_FILE`).

### P2-14 · CONTEXT IPC/App + AC-19.i + PLAN T15 · `$SHELL -l -c` misses most macOS PATH setups and is fragile on stdout noise
**What's wrong.** A non-interactive login zsh reads `.zprofile` but not `.zshrc`, and nvm, fnm, volta and Homebrew's shellenv are usually set up in `.zshrc`. So `npx` from the `.app` (AC-12.k) often isn't found. A banner printed by `.zprofile` also corrupts a bare `printf %s "$PATH"`.

**Fix.** Contract:
> `$SHELL -i -l -c 'printf "\n__SENDROOK_PATH__%s__SENDROOK_PATH__\n" "$PATH"'` (≤ 3 s, stdin null), lấy chuỗi giữa hai marker; không có marker → PATH của process

Extend AC-19.i: "SHELL giả in banner trước rồi PATH → `command_path == "/opt/x/bin"`".

### P2-15 · CONTEXT AC-12.b + D38 · the clean-env allow-list is POSIX-only, but CI runs the stdio tests on `windows-latest`
`.github/workflows/ci.yml` runs `cargo test --workspace` on `[ubuntu, macos, windows]`, so T12's `runner mcp_stdio::` runs there. The env allow-list (`PATH, HOME, USER, LANG, TMPDIR`) drops `SystemRoot`, `windir`, `PATHEXT`, `COMSPEC`, `USERPROFILE`, `APPDATA`, `LOCALAPPDATA`, `TEMP`, `TMP`. [INFERENCE] Node and many Windows programs fail or misbehave without `SystemRoot`/`TEMP`. Without `PATHEXT`, Rust's `Command` can't resolve `npx` (`npx.cmd`). **Fix.** D38/AC-12.b:
> Windows thêm `SystemRoot`, `windir`, `PATHEXT`, `COMSPEC`, `USERPROFILE`, `APPDATA`, `LOCALAPPDATA`, `TEMP`, `TMP` khi có

Add a risk line in discuss §5: "`npx` trên Windows là `npx.cmd`, cần `cmd /c` (ngoài phạm vi, ghi rõ)".

---

## P3: minor

1. **PLAN T16 · `app/src-tauri/src/menu.rs` + `--test menu`.** The File menu has a single `Command("new-request", …)` and no submenu (`menu.rs:119`). The "New Request ▸" native submenu of M7A AC-20.f is the JS native context menu (`app/ui/src/lib/native-menu.ts` `showContextMenu`). Drop `menu.rs` and `--test menu` from T16, or name the exact menu entry to add.
2. **CONTEXT AC-04.c/d.** The old `connect::open` does not CONNECT for `http://`. Add "proxy + gRPC trên `http://` cũng `CONNECT`", and default ports "`grpc://h` không cổng → 80, `grpcs://h` → 443" (`Url::port_or_known_default` gives `None` for `grpc`).
3. **CONTEXT AC-13.a.** "`clientInfo.name == "Sendrook"`" is ambiguous. The modern spec carries it as `params._meta["io.modelcontextprotocol/clientInfo"].name`. Write that, plus `_meta["io.modelcontextprotocol/clientCapabilities"]` present.
4. **D38 / AC-12.j · stdio shutdown.** The MCP stdio spec says: close stdin → wait → SIGTERM → SIGKILL. `kill_on_drop` SIGKILLs the direct child only, so `npx` grandchildren can survive on macOS/Linux too. Suggest `process_group(0)` + `killpg` (libc is already a dependency) after closing stdin. Keep the ≤ 1 s bound.
5. **discuss §5 risk 1.** "mitigated by T6 red tests" is stale numbering: transport red tests are T8.
6. **IPC.** `mcp_call` has no cancel command, so the UI cannot stop `slow` (5 s) or a hung tool. AC-15.f is engine-only. Either add `mcp_cancel(tab_id)` or record "UI không huỷ lời gọi MCP" under Chuyển phase.
7. **PLAN T17.** Changing `greeter`/`tools` in `fixture-data.ts` (the comment at line 222 says HTTP stands in) also changes sidebar rows rendered by other unit tests. Add `pnpm -C app/ui exec vitest run src/lib/components/sidebar` to T17's verify.
8. **CONTEXT Hợp đồng › Workspace.** Path dependencies need a `version` (`wildcards = "deny"`, existing convention `sendrook-model = { path = …, version = "0.1.0" }`). Covered by the P2-8 text; mention it there if P2-8 is not adopted verbatim.

---

## Risks requested (status)

| Risk | Covered by plan? | Note |
|---|---|---|
| tonic/h2/hyper alignment | partly (discuss §5.1) | Versions align: tonic 0.14 needs `http ^1.1`, `http-body ^1`, `hyper ^1`, `h2 ^0.4`, `tower ^0.5`; lock has hyper 1.x, h2 0.4, tower 0.5. The real trap is tonic's **default features** pulling `axum` → P2-8. |
| protox licence + `cargo deny` | yes (NEEDS-CONFIRM §6.5) | protox, prost-reflect, tonic*, prost: MIT/Apache. `deny` (with advisories) only at TZ → P2-8 moves it to T1. |
| stdio spawn on macOS `.app` | partly (§5.6, 3 s cap) | `-l -c` misses `.zshrc` (nvm), noise → P2-14; grandchild kill → P3-4. |
| MCP spec versions | partly (§5.4) | Fallback keyed on one code violates the spec MUST NOT → P2-10; `2024-11-05` stdio + `version_unsupported` untested → P2-11. |
| Windows CI | no | Clean env drops `SystemRoot`/`PATHEXT` → P2-15. |

**Verdict: NEEDS-FIX**
