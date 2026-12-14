# M7B ship review — convention

Range: `git diff 63715fb3..HEAD` (committed only; uncommitted `windows.rs` and other WIP ignored).
Checked: `.omp/rules/rust-tests.md`, `.omp/rules/ui-contrast-layout.md`, kit/tokens in GrpcEditor / GrpcServices / McpEditor / SchemaForm / MessageLog variants, contrast of new colour pairs, en/vi Fluent parity + hard-coded strings, plan ids in comments, `///` on new pub items, test-binary count, `cargo deny`, docs/knowledge drift.

## Passing (no finding)
- **rust-tests rule**: self-check empty. No new `tests/*.rs`, `tests/*/main.rs` or `[[test]]`. All new suites are modules of existing binaries (`acceptance_m5a/m7b`, `runner/`, `run_ipc/`, `run_cli/`, `codes_m4c/m7b`, `tls_info.rs` `#[path] mod h2_connect`, `format/m7b`, `m3_model/m7b`, `acceptance_extra/format_rpc`); new crates test via `src/<mod>/tests.rs`.
- **Fluent parity**: every en `.ftl` key exists in vi (grpc, mcp, trust, errors, sidebar, palette, protocols, cli), placeables match per key, and no `—` appears in any changed `.ftl`. Every new `grpc.*`/`mcp.*` code has an `errors.ftl` key in both languages.
- **Kit/tokens**: the new Svelte files use no raw colour, px literal, `opacity` or inline style. Selected rows (GrpcServices method, MCP entry) use `--sel-bg` + `--sh-sel-mark` + `--sel-fg`, matching GraphqlDocs/MessageLog/RunResults. The composer textarea sets its own `background`/`color`. Long URL/command/server-message/proto/entry text ends in `…` with a `title`. The asides fold below 1285 px. `responsive.js` has the grpc/mcp entries and `screens.json` has the pairs.
- **Plan ids in non-test source**: none in `crates/*/src`, `app/src-tauri/src` or `app/ui/src` (excluding tests).
- **cargo deny**: `cargo deny --locked --offline check` gives bans ok, licenses ok, advisories ok, sources ok. The advisory DB is the local copy, so it may be out of date. New crates (prost/-derive/-types 0.14, prost-reflect 0.16, protox/-parse 0.10, tonic/-prost/-reflection 0.14, logos 0.16, miette 7.6, itertools, ordered-float 2.10, serde-value, tokio-stream, unicode-width 0.1) are MIT/Apache/MIT-OR-Apache. No `aws-lc-rs`, `webpki-roots`, `reqwest` or `rmcp`.

## Findings

### P2
1. **Untested new contrast pair (AC-22.e)**: `app/ui/src/lib/components/protocols/GrpcServices.svelte:135-143`. The method kind tag puts `--badge-fg` on `--badge-bg` over the Services aside (`--bg-2`, :84). Before this change the pair was only used in `base.css`, never on `--bg-2`. `contrast.test.ts` is unchanged, and `app/ui/tests/acceptance/m7b/i18n.test.ts:10` says "no new colour pairs", which is not true. Hand-computed ratios: light 4.99:1, dark 4.89:1. Both pass, but with little margin, and the tag is `--fs-micro`.
   Fix: in `contrast.test.ts` `describe('protocol panes')`, add `failures([['--badge-fg', '--badge-bg over --bg-2']], s, 4.5)` over `ALL_STATES`, and correct the i18n.test.ts:10 row.
2. **Knowledge map not updated** (`docs/knowledge/**` is not touched by the range; the M7A close commit 43150f84 shows the expected update):
   - `INDEX.md` has no `sendrook-grpc` or `sendrook-mcp` row. Add `modules/grpc.md` and `modules/mcp.md`, or sections in `http.md`/`engine.md`.
   - `modules/workspace.md:128,141` is now wrong. It says "format 7 already covers any non-HTTP kind", but gRPC/MCP need `format_version: 8` (`RequestKind::min_format_version`, `RPC_FORMAT_VERSION`). Add a "gRPC/MCP + `format_version: 8`" section.
   - `modules/cli.md:15` covers only GraphQL and WS/SSE in `send`. Add `send` for grpc/mcp (`sendrook.grpc/1` / `sendrook.mcp/1`, exit codes), and runner `run.kind_skipped` for every kind other than http/graphql.
   - `modules/http.md` is missing `h2_connect`/`H2Conn`. `flows/live-session.md` is missing the gRPC call session and `session_end`. `flows/workspace-trust.md` is missing `census.commands` (local MCP commands, `trust-part-commands`). `modules/i18n.md` is missing `grpc.ftl`/`mcp.ftl`. `modules/tests.md` is missing the m7b modules.
3. **CHANGELOG `[Unreleased]` has no gRPC/MCP entry**: `CHANGELOG.md:6-8` (8sync rule: every PR updates Unreleased). Fix: add user-facing bullets for the gRPC request (reflection/.proto, unary + streaming, Trailers/Timeline), the MCP client (stdio/Streamable HTTP, Tools/Resources/Prompts, confirm before destructive tools), the trust prompt for local commands, `sendrook send` for grpc/mcp, and Insomnia gRPC import.
4. **No `///` on new public model DTOs** (they also reach `bindings.ts`): `crates/model/src/protocol.rs:56` `GrpcSource`, `:80` `McpTransport`, `:119` `McpCall`, `:130` `McpCallKind`, `:146` `GrpcServiceInfo`, `:153` `GrpcMethodInfo` (what `path`/`input`/`output` hold), `:164` `GrpcMethodKind`, `:201` `McpEra`, `:223` `McpCallResult`. The M7A close commit added these docs for its own protocol types. Fix: add one-line `///` to each type and to its non-obvious fields.

### P3
5. **Missing `///` on new public items of the new crates**:
   - `crates/grpc/src/channel.rs:29` `Channel::new`, `codec.rs:18` `DynamicCodec::new`, `error.rs:42` `GrpcError::code`.
   - `status.rs:31-32` `DEADLINE_EXCEEDED`/`INTERNAL`.
   - `fixture.rs:55` `FixtureOptions`, `:75` `Fixture`, `:93` `calls`, `:102` `proto_dir`.
   - `crates/mcp/src/client.rs:25-26` `MODERN_VERSION`/`LEGACY_VERSION`, `http.rs:22,35` `HttpTransport`/`new`, `stdio.rs:22` `StdioTransport::new`, `error.rs:32` `McpError::code`, `fixture.rs:54,62` `HttpFixture`/`requests`.
6. **Six empty test modules**, each wired with `#[cfg(test)] #[path] mod tests;` to a file that holds only a newline: `crates/grpc/src/channel.rs:103-105`, `codec.rs:76-78`, `error.rs:93-95`, `json.rs:25-27`, `crates/mcp/src/error.rs:72-74`, `transport.rs:40-42`. Fix: delete the six `tests.rs` files and their `mod tests` lines.
7. **Hard-coded display text**:
   - `GrpcEditor.svelte:138-145` builds `` `${n} s` `` with a fresh `Intl.NumberFormat` on each change. This is a second duration formatter next to `i18n/format.ts` `formatDuration`. Fix: add a cached `formatSeconds(seconds, 1)` to `format.ts` and use it.
   - `MessageLog.svelte:120,123`: `error · ` / `result · ` / `result · …` are English in vi. Lines 228-229 use `'—'` as the empty id/ms value, which goes against the phase's "no em dash in display strings". The artboard draws both. Fix: Fluent keys `mcp-log-result = result · { $key }`, `mcp-log-error = error · { $code }`, `mcp-log-none` in en+vi, or record the artboard literals as a decision.
8. **Wrong accessible names**: `GrpcEditor.svelte:369` labels the method pop-up `grpc-services` ("Services"). `:372` gives the source switch the same name. `McpEditor.svelte:240,286` labels both the transport and the capability groups `request-kind-mcp` ("MCP"). Fix: add keys `grpc-method`, `grpc-source`, `mcp-transport`, `mcp-capabilities` (en+vi) and use them.
9. **Plan/task ids in new test comments** (the phase rule allows only clause-coded names): `app/src-tauri/tests/run_ipc/rpc_live.rs:33,368,456,650-651`, `run_ipc/rpc_ipc.rs:112`, `crates/engine/tests/runner/mcp_calls.rs:64,254,303`, `runner/mcp_stdio.rs:65,348`, `crates/mcp/src/client/tests.rs:522`, `app/ui/src/lib/components/protocols/grpc-editor.test.ts:18`, `rpc-kinds.test.ts:312`, `app/ui/src/dev/fixture.test.ts:509` ("T12/T15/T16/T17/T18", "Làm rõ cho T15", "M7B-CONTEXT"). Older suites do the same, but these lines are new. Fix: replace each with the rule it states.
10. **Dependency outside `[workspace.dependencies]`**: `crates/grpc/Cargo.toml:19` `miette = { version = "7.6.0", default-features = false }` is the only crate-local version pin in the workspace, and D54 lists the exact set of workspace deps. Fix: move it to the root `[workspace.dependencies]` and use `miette.workspace = true`, or record it in D54.
11. **Quote-style churn**: `app/ui/src/lib/trust.ts` (whole file) and `app/ui/src/lib/stores/mcp.ts` were changed to double quotes. Every other `app/ui/src/lib/**` non-test file, apart from the generated `bindings.ts`, uses single quotes, so the trust diff is mostly noise. Fix: switch back to single quotes so only the `commands` change remains.

## Verdict
Ready to ship once the P2 items are fixed: the missing contrast test, the stale knowledge map, CHANGELOG and model DTO docs. Test layout, Fluent parity, tokens/kit use and `cargo deny` all pass.
