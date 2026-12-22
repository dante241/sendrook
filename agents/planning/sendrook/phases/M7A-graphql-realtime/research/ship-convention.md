# M7A ship review: conventions (reviewer `convention`)

Range: `git diff 7c25299..HEAD` (crates/, app/, locales/, tools/fidelity/). Standard: M7A-CONTEXT (phase code conventions in the header, Hợp đồng chung, D8, D20, D22, D25, D45, D47, D54), ARCHITECTURE AR-01..AR-04, AR-61, AR-72, AR-111, AR-120..AR-126, `AGENTS.md` (root and sub-folder), `agents/DECISIONS.md`, `.omp/rules/rust-tests.md`, `.omp/rules/ui-contrast-layout.md`, the always-on rules (`~/.omp/agent/APPEND_SYSTEM.md`).

## Checked and clean

- **Crate boundaries (AR-01/02/03, D8, D54).** `tokio-tungstenite` is a normal dependency only of `sendrook-http` and `sendrook-engine` (`crates/http/Cargo.toml:36`, `crates/engine/Cargo.toml:41`). `sendrook-app` has it only as a dev-dependency (`app/src-tauri/Cargo.toml:51`). `app/src-tauri/src` and `crates/cli/src` never name `sendrook_http`, `sendrook_workspace` or `tungstenite`. `crates/model/src/protocol.rs`, `edit.rs`, `crates/http/src/sse.rs`, `crates/import`, `crates/template` have no tokio or IO. `layering.rs` is unchanged.
- **GraphQL libraries load lazily (D22).** `graphql` and `cm6-graphql` come in only through `import()` (`app/ui/src/lib/cm/graphql.ts:16`, `GraphqlEditor.svelte:300`). `graphql.ts:9` is `import type`. The editors are loaded with `import()` (`components/protocols/index.ts:24,26`). `App.svelte:62` imports only that loader module. `GraphqlDocs.svelte` reads `schema_json` with `JSON.parse` and does not import `graphql`.
- **Fluent.** Every key in the contract's Fluent list is in `locales/en/*.ftl`, with the contract's text. The one exception is `realtime-log-open`, a select whose `[yes]` branch is the contract text. en/vi key sets match for `errors`, `palette`, `protocols` and `sidebar`. No added `.ftl` line contains `—`. The new Svelte components have no literal display text: the only literals are the `↑ ↓ ●` marks, which are `aria-hidden`.
- **Error codes.** All 21 codes in **Hợp đồng chung › Mã** are in `ERROR_CODES`/`WARNING_CODES` (`crates/engine/src/error.rs`) and have en and vi keys in `errors.ftl`. `import.graphql_as_raw` stays listed, as the contract requires.
- **Styling.** New components use tokens only: no hex, `rgb()` or named colours, and no `opacity` used to dim text. The new tokens `--m-gql`, `--m-stream`, `--c-type-ref`, `--log-sent` and `--row-h-log` are defined in `tokens.css` for light and dark. Selected states carry `--sh-sel-mark`. `--row-h-log` and `MESSAGE_ROW_HEIGHT` are pinned together (`message-log.test.ts:131-132`). The rule's AC-25.f pair (`--m-gql`/`--m-stream` on `--sel-bg`) is present (`contrast.test.ts:460-465`).
- **Test layout (rust-tests rule, D45).** No new top-level `tests/*.rs` or `tests/<dir>/main.rs` and no `[[test]]` entries. New suites are `m7a` modules of the existing `acceptance_m5a` binaries, plus submodules of the existing `runner`, `codes_m4c`, `m3_model`, `format`, `send_transport` and `run_ipc` hosts.
- **No plan ids in production code.** Added non-test lines under `crates/*/src`, `app/src-tauri/src`, `app/ui/src` (including `dev/`) and `tools/fidelity/*.js|sh|css` contain no `M7A`, `T<n>`, `AC-<n>` or `D<n>`.
- **Thin IPC (AR-61) and logging (AR-72).** Each `commands/session.rs` command body is 4 to 6 lines. The new http and engine modules have no `tracing`, `println` or `unwrap`.
- **New screens.** `responsive.js` has entries for `graphql`, `graphql-vi`, `realtime` and `realtime-vi`. Fidelity pairs and fixtures are present.

## Findings

### P2-1: The marked docs field row and the selected log row add text/background pairs below 4.5:1, and none is in `contrast.test.ts`
- Where: `app/ui/src/lib/components/protocols/GraphqlDocs.svelte:336-339` (marked row `background: var(--sel-bg)`), `:358-360` (`.type .ref { color: var(--c-type-ref) }`), `:364-367` (`.args { color: var(--fg-2) }`). Also `MessageLog.svelte:254-257` (selected row `--sel-bg`) with `:263-269` (marks in `--log-sent` / `--ok`).
- Rule: `.omp/rules/ui-contrast-layout.md` §Contrast: "Text MUST reach ≥ 4.5:1 … add the new pair there when you introduce a new text/background … combination".
- Evidence: WCAG ratios computed from the `tokens.css` defaults. The docs row sits on `--sel-bg` over the card (`--card`, or `--fill-1` in dark) over the aside's `--bg-2`.
  - Dark: the type reference (`String` on the marked `capital` row, which is the GraphQLDark fixture state) is **3.91:1**. The arguments in `--fg-2` are **4.36:1**.
  - Light: the arguments are **4.32:1**. The type reference is 4.60:1.
  - Selected log row: the received/info mark in `--ok` on `--sel-bg` over `--bg` is **4.21:1** in light.
  - `contrast.test.ts` has none of these grounds. Only `--err`, `--m-gql` and `--m-stream` are tested on `--sel-bg`.
- Fix: follow the existing pattern for coloured text on a selected row (`components.css:1786-1794`, `color-mix(… var(--sel-meth-mix), var(--sel-meth-toward))`), or use `--sel-fg`. Apply it to `.field[aria-current='true'] .type .ref` and `.args`, and to the marks of `.row[aria-selected='true']`. Then add these pairs in light and dark next to "request kind badges":
  - `['--c-type-ref', '--fg-2', '--fg']` on `'--sel-bg over --card over --bg-2'` (and the dark `--fill-1` ground);
  - `['--log-sent', '--ok', '--fg-2']` on `'--sel-bg over --bg'`.

### P3-1: `docs/knowledge` has not been updated for any touched module
No commit in the range touches `docs/knowledge`. `grep -i "graphql|websocket|sse|RequestKind"` finds nothing beyond a stale import line. These files need updating at ship Step 3 (CONTEXT "🗺 Bổ sung bản đồ"):
- `INDEX.md`: add GraphQL and realtime rows (or extend Engine, HTTP and UI), a "Live session" flow, and `protocols.ftl` under Translations.
- `modules/model.md`:
  - `RequestKind`, `Request.kind`/`realtime`, `Body::Graphql`, `RealtimeSpec`/`SavedMessage`/`MessageFormat`, `TreeNode.request_kind`;
  - `RequestEdit::{Kind, Realtime}` with the conversion rules (D3/D33), `Request::new_of_kind`, `TemplateField::{GraphqlQuery, GraphqlVariables}`, `GraphqlSchemaInfo`, the `Session*`/`CloseBy`/`OutgoingMessage`/`SessionCmd`/`MessageBody` DTOs;
  - Traps line `:101` "`CURRENT_FORMAT_VERSION` … 6" → 7.
- `modules/workspace.md`: new section "Protocols + `format_version: 7`" (`PROTOCOLS_FORMAT_VERSION`, `uses_protocols`, raise-only). `:101` still says `CURRENT_FORMAT_VERSION = 6`.
- `modules/http.md`:
  - `Alpn` as a `connect::open` and `ConfigKey` parameter (`wss` → `http/1.1`); WS over a proxy always uses CONNECT;
  - `connect_upgrade` → `Upgraded` (leftover bytes for `from_partially_read`), `send_streaming` → `Streamed` (HTTP/1.1 only, timeout up to the head), `ResponseHead`;
  - `pub mod sse` (pure WHATWG parser) and `pub mod ws` (limits, `accept_key`), the new `HttpError` codes `ws.*` and `http.cancelled`;
  - Traps: "ALPN fixed `[h2, http/1.1]`", "TLS only `https`", "body always buffered in `SpillWriter`" no longer hold for these paths; dropping `leftover` loses the server's first frame.
- `modules/engine.md`:
  - Module map: `graphql.rs` (`graphql_schema`, `SchemaCache`, `SCHEMA_MAX_BYTES`, `INTROSPECTION_QUERY`), `session.rs` + `session/history.rs` (`open_session`, `SessionHandle`, `Registry`, ring of 5 000 messages / 32 MiB, reconnect backoff, one history entry per session);
  - `send.rs` `prepare`/`Prepared` shared by `send_one` and sessions, `SendScope.body`, GraphQL lowering + auto `Accept` (D61), `create_request`;
  - `Engine` state in `Arc` + `share()` (M7A-D62), `set_session` clearing schemas and sessions;
  - Runner/load/monitor `run.kind_skipped`, export `export.kind_skipped`/`kind_unsupported`, `send.kind_unsupported` (D38).
- `modules/app.md`:
  - Commands `graphql_schema`, `session_open|send|close|message|clear`, `item_create(.., request_kind)`;
  - `Windows.sessions` / `SessionSlot`, `forward_session` and the `session://<tab_id>` event to the current owner, channel 256;
  - `forget_session` on tab close, release and workspace switch; detach of a tab with a live session → `window.transfer_failed`; the six new capabilities.
- `modules/ui.md`:
  - `components/protocols/*` (editors loaded through `index.ts`, `GraphqlDocs`, `MessageLog`, `Composer`, `ConnectionCard`), `stores/session.ts`, `stores/graphql-schema.ts`, `cm/graphql.ts` (lazy `graphql`/`cm6-graphql`, `setSchema`, `operationsOf`), the completion theme in `cm/index.ts`;
  - `kindLook`, `MethodBadge kind`, `VirtualList` `onscroll`/`keep`, the requestPane switch by kind, New Request / Request Kind menus, palette `new-request-*`;
  - the D63 docs aside at ≥ 1285 px; new testids; `:185` row-height pairs + `--row-h-log` ↔ `MESSAGE_ROW_HEIGHT`; tokens `--m-gql`, `--m-stream`, `--c-type-ref`, `--log-sent`.
- `modules/import.md`:
  - `:9` lists `import.graphql_as_raw` as a Bruno warning. It is no longer emitted: Postman `mode: graphql`, Bruno `body:graphql` and Insomnia graphql bodies now map to `Body::Graphql`.
  - Insomnia `websocket_request` → `kind: websocket`; Postman `mode: graphql` export; HAR/OpenAPI GraphQL as POST JSON.
- `modules/i18n.md`: `protocols.ftl`, the new `ws.*`, `sse.*`, `session.*`, `graphql.*` and `*.kind_*` codes.
- `modules/cli.md`: `send` on WS/SSE → `send.kind_unsupported`, setup exit code (D50).
- `modules/tests.md`: `m7a` modules of `acceptance_m5a` (engine, cli, import, app) and UI `tests/acceptance/m7a`; runner topics `graphql_send`, `graphql_schema`, `session_ws`, `session_sse`, `session_history`, `kind_skip`; `run_ipc` `session_ipc`/`session_live`; http `send_transport/ws_connect`, `send_stream`, `sse/tests.rs`; fidelity `flush=1` refs (M7A-D67).
- Flows:
  - `flows/send-request.md`: GraphQL lowering + auto `Accept`, `prepare` shared with sessions.
  - `flows/history.md`: the one JSONL entry per session (D14/D46).
  - `flows/detach-tab.md`: the live-session `window.transfer_failed` branch.
  - `flows/run-collection.md`, `flows/load-test.md`: WS/SSE skipped with `run.kind_skipped`.
  - New `flows/live-session.md`: `listenWindow('session://<tab>')` → `session_open` → `prepare` → `connect_upgrade`/`send_streaming` → events → `session_send`/`session_close` → history.

### P3-2: `CHANGELOG.md` has no M7A entry
- `CHANGELOG.md` is not in the range. The rules ask for an update after each user-visible change: AR-111, the sub-folder `AGENTS.md` "sau mỗi thay đổi cập nhật `CHANGELOG.md`", and `APPEND_SYSTEM.md`. Earlier phases added it at close (`daae0c89`).
- Fix: add a user-facing entry (GraphQL requests, WebSocket/SSE sessions, the new request kinds, import/export) when the phase closes.

### P3-3: New public items have no doc comments, unlike their neighbours
- `crates/model/src/protocol.rs:46` `SavedMessage`, `:55` `MessageFormat`, `:96` `SessionHandshake`, `:109` `SessionMessage`, `:124` `MessageDir`, `:133` `MessageKind`, `:166` `SessionCmd`. In the same file, `RequestKind`, `RealtimeSpec`, `GraphqlSchemaInfo`, `SessionEvent`, `CloseBy`, `OutgoingMessage` and `MessageBody` all have `///`.
- `crates/engine/src/session.rs:226` `SessionHandle::send` has none, while `close` on the next item does.
- `app/src-tauri/src/commands/session.rs:13-72`: none of the five commands has a `///`. Most command files document theirs (`load.rs`, `run.rs`, `window.rs` 100 %).
- Fix: add one-line `///` docs. `SessionMessage.preview` (≤ 64 KiB) and `MessageKind::Open` (the info row after `Open`) especially need one, because the UI depends on them.

### P3-4: `realtime-summary` (and `graphql-docs-caption`) concatenate a count without a plural select
- `locales/en/protocols.ftl:34` `Connected { $duration } · { $count } messages`, rendered by `RealtimeEditor.svelte:284`, shows "1 messages" after the first message.
- AR-121: "Fluent xử lý số nhiều … không ghép chuỗi bằng tay". The repo uses `[one]` selectors in 10+ `.ftl` files.
- Fix: `{ $count -> [one] { $count } message *[other] { $count } messages }`. The `*[other]` branch keeps the contract text and the fixture's "38 messages". Same for `types` in `graphql-docs-caption`/`graphql-docs-source`. vi needs no select.

### P3-5: The badge tooltip for GraphQL/WS/SSE requests is the hard-coded abbreviation
- `app/ui/src/lib/ui/MethodBadge.svelte:20` `title={kind === 'http' ? method : look.short}` shows "GQL"/"WS"/"SSE", the same text as the badge. For HTTP, the tooltip gives the full method (`DELETE` for `DEL`).
- The full names already exist in Fluent as `request-kind-*`. AR-122: no displayed literal outside `.ftl`.
- Fix: `title={kind === 'http' ? method : t(\`request-kind-${kind}\`)}`.

### P3-6: The message log aside uses literal `1px` borders where the rest of the component uses `--hairline`
- `MessageLog.svelte:293` `border-inline-start: 1px solid var(--sep)` and `:315` `border-block-start: 1px solid var(--sep)`. The head and foot of the same component use `var(--hairline)` (`:234`, `:283`), as 41 other component borders do.
- On the 0.5 px retina look, the aside divider is drawn twice as thick as the table rules beside it. The guard allows it because `1px` is exempt for borders, so this is a consistency nit.
- Fix: `var(--hairline)` in both places.

### P3-7: Plan ids in test comments outside the acceptance-name allowance
- `app/src-tauri/tests/contract.rs:38,48` ("Commands added in M7A", "changed in M7A"), `app/src-tauri/tests/acceptance_m2/contract.rs:87,406,516` ("M7A AC-18.g", "M7A D54"), and AC banners in non-acceptance runner tests (`crates/engine/tests/runner/graphql_send.rs:254,415`, `graphql_schema.rs:280`, `session_ws.rs`, `session_sse.rs`, `session_history.rs`).
- `APPEND_SYSTEM.md` forbids plan ids in test comments. `agents/DECISIONS.md` (2026-11-16) exempts only acceptance test names. The rust-tests rule allows clause-coded names in acceptance suites.
- There is precedent in the repo (`M2_SIGNATURES`, "M6B D27"), and `M7A_TYPES` is mandated by the contract. So this is a nit.
- Fix: state the invariant instead ("commands of the live-session and GraphQL schema IPC", "the GraphQL editor is loaded by dynamic import only") and drop the `// ---- AC-NN` banners.

## Not applicable or no rule found
- **File size and split.** No written limit was found in AGENTS, rules or PREFERENCES. New files are in line with existing ones (`session.rs` 925 lines with `session/history.rs` split out, `GraphqlEditor.svelte` 622).
- **Doc comments.** No `missing_docs` lint exists, so P3-3 is a consistency finding only.

FINDINGS: P1=0 P2=1 P3=7
