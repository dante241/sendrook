# M7 scout — external libraries & specs (GraphQL, WS/SSE, gRPC, MCP)

Researched 2026-12-13. Versions come from the crates.io API and the npm registry. A scratch crate in `/tmp` with this repo's `deny.toml`
ran `cargo deny check licenses bans` on the recommended Rust set (tonic codegen-only, tonic-prost, tonic-reflection, prost, prost-reflect+serde,
protox, tokio-tungstenite no-default, hyper client/http2, rustls ring, rmcp client features): **bans ok; licences ok** (the only failure was
the unlicensed probe crate itself). No `aws-lc-rs`, `reqwest` or `axum` in the normal tree.

## Repo constraints that bind M7
- MSRV `rust-version = "1.98"` (toolchain 1.100); every crate below has MSRV ≤ 1.88 → OK (AR-05).
- `deny.toml`: permissive allow-list (MIT, Apache-2.0, BSD, ISC, MPL-2.0, Zlib, Unicode-3.0, CC0…), `multiple-versions = "allow"`, `wildcards = "deny"`,
  **`aws-lc-rs` banned** (single rustls provider = ring). So no crate feature may turn on `tokio-rustls/aws-lc-rs` (tonic `tls-aws-lc`, rmcp `reqwest`→reqwest default rustls).
- AR-40 / PROJECT Key Decision 2026-11-15: hyper 1 + hyper-util + tokio-rustls + hickory, **no reqwest**; own HTTP/1.1 codec (`crates/http/src/h1.rs`) for exact header casing/order (AR-42) and per-phase timing (AR-41).
  M3B decision: drop crates that pull aws-lc-rs or reqwest (`jsonwebtoken`, `oauth2`, `aws-sigv4`) → "keep the dependency tree small" is established practice.
- AR-52 streams (WS/SSE/gRPC messages) go through `tokio::mpsc` → Tauri event / stdout. AR-34 every send is cancellable. AR-33 the real wire request is shown. AR-44 ≤ 2 MB preview over IPC.
  AR-04 UI holds no business logic. AR-101 tests use local servers only, TLS via `rcgen`. AR-72 logs never contain Authorization/Cookie/body.
- Lockfile already holds: hyper 1.12, h2 0.4.20, tower 0.5.3, tower-service 0.3.3, http-body 1.1, futures-util 0.3.34, rand 0.10.4, sha1 0.11, ring 0.17.14, rustls 0.23.46, flate2.
- UI (`app/ui/package.json`): CodeMirror 6 (`@codemirror/*` 6.x incl. autocomplete 6.20, lint 6.9.8, lang-json), svelte 5.57, marked + dompurify, lossless-json. No React.

## 1. GraphQL (UC22)
**Rust needs no GraphQL parser.** A GraphQL request is an HTTP POST with JSON `{query, variables, operationName}` (or GET with query params), so it goes through the
existing `sendrook_http` pipeline and gets timing, proxy, auth and history for free. Rust needs: the introspection query string (a constant ported from
graphql-js `getIntrospectionQuery()`, MIT), JSON body assembly in the engine (so the GUI and CLI send the same request, AR-04), and returning the raw
introspection JSON. Optional parser if the CLI ever validates: `apollo-parser` 0.8.7 (MIT OR Apache-2.0, error-tolerant) — **not needed in M7**.

| Layer | Pick | Version · licence | Runner-up | Why |
|---|---|---|---|---|
| Editor language + schema completion/lint/hover | `cm6-graphql` | 1.0.0 (2026-11-01) · MIT · dep `graphql-language-service` 6.0.1 | `codemirror-graphql` 3.0.1 (CM5 API, needs `codemirror@5` peer) | Official graphiql monorepo package for CM6. Exports `graphql(schema, opts)`, `updateSchema(view, schema)`, `getSchema`, `lint`, `completion`, `jump`, `showInDocsCommand`. Opts include `onShowInDocs(field,type,parentType)`, which is the hook for our own docs explorer. Peers are exactly our `@codemirror/*` packages + `graphql ^16.11 ‖ ^17`. |
| Schema runtime | `graphql` | 17.1.0 · MIT · 0 deps | 16.x | `buildClientSchema(introspectionJson.data)` → `GraphQLSchema` feeds both cm6-graphql and the explorer. |
| Docs explorer | own Svelte component over `GraphQLSchema` (`getQueryType/getMutationType/getTypeMap`, `type.getFields()`, args, `description` rendered with existing `marked`+`dompurify`) | — | GraphiQL `@graphiql/react` (React, rejected) | No React in the app. ~300 lines of Svelte. Navigation stack: type → field → arg type, plus search. |

Bundle (bundlephobia, min/gzip): `graphql` 237 KB / 61 KB (whole package, tree-shakable ESM), `cm6-graphql` 129 KB / 41 KB (includes
graphql-language-service 67 KB / 19 KB + `vscode-languageserver-types`). Budget: ≈ +100 KB gzip worst case → **load lazily** (`import()` when a GraphQL tab opens).
Variables pane: `@codemirror/lang-json` (already present). cm6-graphql has no schema-aware completion for the variables JSON (codemirror-graphql's
variables mode was CM5-only). Schema-aware variable checking (`coerceInputValue`) is optional.
Sources: https://www.npmjs.com/package/cm6-graphql · https://github.com/graphql/graphiql/tree/main/packages/cm6-graphql · https://graphql.org/learn/introspection/ · https://spec.graphql.org/

## 2. WebSocket (UC23)
| Pick | Version · licence · MSRV | Runner-up | Why |
|---|---|---|---|
| `tokio-tungstenite` with `default-features = false` (+ `tungstenite` no-default) | 0.30.0 (2026-07-11) · MIT (tungstenite MIT OR Apache-2.0) · 1.85 | `fastwebsockets` 0.10.0 (Apache-2.0, last release 2026-01-01; pulls `rand 0.8` + `thiserror 1` duplicates; no deflate either) | Without defaults the deps are only futures-util, log, tokio, bytes, rand 0.10, thiserror 2, all already in the lockfile. |

**Reusing our own stack (yes, cleanly):** `WebSocketStream::from_partially_read(stream, part: Vec<u8>, Role::Client, Some(config))` and
`from_raw_socket` take any `AsyncRead + AsyncWrite + Unpin`, which our `Box<dyn Io>` from `connect::open` satisfies (`Io: AsyncRead + AsyncWrite + Unpin + Send`).
Recommended flow: send the HTTP/1.1 Upgrade GET with **our** `h1` codec (exact header casing/order, wire request for AR-33, dns/connect/tls timing, proxy, client certs, Digest/SigV4/auth).
Check `101` + `Sec-WebSocket-Accept = base64(SHA-1(key + GUID))` with `ring::digest::SHA1_FOR_LEGACY_USE_ONLY`, then hand the io **plus any bytes already
buffered past the header block** to `from_partially_read`. `client_async_with_config` also works over our io, but it builds the request from an
`http::Request`/`HeaderMap`, so casing/order and the timing hooks are lost. Use it only as a fallback.
- permessage-deflate (RFC 7692): **not implemented** in tungstenite 0.30 (only header-parsing tests mention it) → do not offer `Sec-WebSocket-Extensions`. Non-goal for M7.
- Subprotocols: user `Sec-WebSocket-Protocol` header row; check that the server's pick is one we offered (RFC 6455 §4.1).
- Ping/pong: tungstenite queues pong replies automatically. A manual Ping can be sent and shown in the log. Close: send `CloseFrame{code, reason}`.
  1005/1006/1015 must never be sent (RFC 6455 §7.4.1). Show the received code + reason.
- Limits: `WebSocketConfig.max_message_size` (default 64 MiB) / `max_frame_size` (16 MiB) / write buffers. Lower them to match the AR-44 preview policy and spill large binary messages.
- No HTTP/2 WebSocket (RFC 8441): force ALPN `http/1.1` for `wss`.
Sources: https://crates.io/crates/tokio-tungstenite · https://docs.rs/tokio-tungstenite/0.30.0 · https://www.rfc-editor.org/rfc/rfc6455 · https://www.rfc-editor.org/rfc/rfc7692

## 3. Server-Sent Events (UC23)
| Pick | Runner-up | Why |
|---|---|---|
| **Own parser** (~100–150 lines, pure, in `sendrook-http` or a pure module) following WHATWG HTML §9.2 "event stream interpretation" | `sse-stream` 0.3.0 (MIT OR Apache-2.0, 2026-09; rmcp uses 0.2.x) | Our response path is our own h1/h2 codec, not an `http_body::Body` stream; we want a raw timestamped log line per event and per comment, byte-exact. `eventsource-stream` 0.2.3 has had no release since 2022-02. |

Parser rules (spec): strip a leading UTF-8 BOM. Lines end in CRLF, LF or CR. `:` starts a comment (show as keep-alive). `field: value` (one leading space removed).
`data` appends value + LF. `event` sets the type. `id` sets the last-event-id unless the value contains NUL. `retry` is set only if all chars are ASCII digits.
A blank line dispatches the event: drop the final LF from data; skip dispatch if the data buffer is empty; type defaults to `message`. An incomplete event at EOF is discarded.
Reconnection: wait `retry` ms (UA default; pick 3000), resend with `Last-Event-ID`. HTTP 204 = stop. Non-200 or non-`text/event-stream` = fail, no retry.
For an API tool, auto-reconnect should be a toggle that defaults to on, and every reconnect is shown in the log. MCP Streamable HTTP (§5) reuses the same parser.
Sources: https://html.spec.whatwg.org/multipage/server-sent-events.html#event-stream-interpretation · https://crates.io/crates/sse-stream

## 4. gRPC (UC24)
| Need | Pick | Version · licence · MSRV | Runner-up / note |
|---|---|---|---|
| Call engine | `tonic` with **`default-features = false, features = ["codegen"]`** | 0.14.10 (2026-12-10) · MIT · 1.88 | Default/`channel` features add hyper ^1.13.1 client-legacy, tower balance/buffer, hyper-timeout and axum (router). Not needed. |
| Codec glue | custom `DynamicCodec` impl `tonic::codec::{Codec, Encoder, Decoder}` over `prost_reflect::DynamicMessage` (encode = `encode_raw`; decode = `DynamicMessage::decode(method.output(), buf)`) | ~60 lines | `tonic-prost::ProstCodec` needs `Message + Default`, so it cannot hold a descriptor. |
| Dynamic messages + JSON mapping | `prost-reflect` features `["serde"]` | 0.16.5 · MIT OR Apache-2.0 · 1.82 | `DescriptorPool::{decode_file_descriptor_proto, add_file_descriptor_proto, decode_file_descriptor_set}`; `DynamicMessage::{deserialize_with_options, serialize_with_options}` implement proto3 canonical JSON (int64 as string, WKT Timestamp/Duration/Any). |
| `.proto` at runtime, no `protoc` | `protox` | 0.10.0 · MIT OR Apache-2.0 · 1.85 | `Compiler::new(include_paths)?.include_imports(true).open_files(files)?.descriptor_pool()`. `GoogleFileResolver` bundles `google/protobuf/*.proto` (WKT). Errors via `miette` (Apache-2.0, light). Pulls `protox-parse` (logos). Sync CPU → run in `spawn_blocking`. |
| Server reflection client | `tonic-reflection` with `default-features = false` (only `pb::v1` / `pb::v1alpha` generated clients) | 0.14.10 · MIT · 1.88 | Generated `server_reflection_client::ServerReflectionClient<T: GrpcService<tonic::body::Body>>` works over our own service. Try v1, fall back to v1alpha on `Unimplemented`. Flow: `list_services` → `file_containing_symbol` → fetch missing deps with `file_by_filename` until closed → pool. |

**Reusing our TLS/proxy stack:** `tonic::client::Grpc::with_origin(svc, origin)` accepts any `tower::Service<http::Request<tonic::body::Body>,
Response = http::Response<B>>` (blanket `GrpcService` impl in `tonic::client::service`). Wrap `hyper::client::conn::http2::SendRequest<tonic::body::Body>`
(handshake over `connect::open`'s io; `SendRequest` is cloneable, so streams multiplex on one connection) in a ~25-line `Service` impl, or use `tower::service_fn`
(tower is already locked). `Endpoint::connect_with_connector` would also work but needs the `channel` feature (heavier, own hyper-util legacy pool). Not recommended.
- TLS: ALPN must be **`h2` only**. `http://` targets need **h2c prior knowledge** (no ALPN, no Upgrade).
- Calls: `Grpc::{unary, server_streaming, client_streaming, streaming}`. Client/bidi input = an mpsc-backed `Stream` fed from the UI (AR-52). Cancel = drop (AR-34).
- Metadata: `tonic::metadata::MetadataMap` (ASCII keys; `-bin` keys are base64 on the wire and handled by tonic). Response headers via `Response::metadata()`, trailers via `Streaming::trailers()`.
  Status: `Status::{code, message, details}`. `grpc-status-details-bin` = `google.rpc.Status`. Decode it if the pool has `google/rpc/status.proto` (not a WKT, so bundle it ourselves).
- Deadline: `Request::set_timeout` sends `grpc-timeout`. Also enforce client-side with `tokio::time::timeout`.
- Compression: off in M7 (tonic `gzip` feature = flate2, already locked, if wanted later).
- **gRPC-Web / Connect protocol: out of scope** (different framing over HTTP/1.1; candidate for M8).
Weight (scratch tree): tonic subtree 38 crates, prost-reflect 38, protox 46, heavily overlapping; whole M7 Rust set ≈ 119 unique crates incl. hyper/rustls already present.
Duplicates added: `syn 3` (async-trait proc-macro via tonic codegen), `base64 0.23` (rmcp only). One h2/hyper/rustls/ring version each.
Sources: https://crates.io/crates/tonic · https://docs.rs/tonic/0.14.10/tonic/client/struct.Grpc.html · https://docs.rs/prost-reflect/0.16.5 · https://docs.rs/protox/0.10.0 ·
https://crates.io/crates/tonic-reflection · https://github.com/grpc/grpc/blob/master/doc/PROTOCOL-HTTP2.md · https://github.com/grpc/grpc/blob/master/doc/server-reflection.md · https://protobuf.dev/programming-guides/json/

## 5. MCP client (UC50)
**Spec state (verified on modelcontextprotocol.io):** revisions 2024-11-05, 2025-03-26, 2025-06-18, 2025-11-25 and **2026-07-28 (latest)**. 2026-07-28 is a breaking "stateless" era:
- **No `initialize`/`notifications/initialized`, no `Mcp-Session-Id`, no GET stream, no `Last-Event-ID` resumability.** Every request carries `_meta`
  `io.modelcontextprotocol/{protocolVersion, clientCapabilities, clientInfo}`. New `server/discover` (MUST on servers). Version mismatch → `UnsupportedProtocolVersionError` (-32022).
- Streamable HTTP: each JSON-RPC message = its own POST with `Accept: application/json, text/event-stream`. Required headers: `MCP-Protocol-Version` (must equal `_meta`),
  `Mcp-Method`, `Mcp-Name` (tools/call, resources/read, prompts/get; base64 sentinel if not ASCII). Clients MUST mirror `x-mcp-header` tool params into `Mcp-Param-{name}`.
  The response is JSON or a per-request SSE stream (progress/log notifications, then the response). Closing the stream = cancel. `subscriptions/listen` gives long-lived change notifications.
- Server→client requests are replaced by **MRTR**: the result has `resultType: "input_required"` with `inputRequests`; the client retries with `inputResponses`.
  Every result has `resultType` (treat a missing one as `"complete"`). Roots, Sampling and Logging are **deprecated**. `ping` and `logging/setLevel` are removed. `ttlMs`/`cacheScope` are added on list results.
- stdio (all eras): newline-delimited JSON-RPC, no embedded newlines; stderr is free-form log; cancel = `notifications/cancelled`.
- **Legacy era (2025-03-26…2025-11-25, still what most deployed servers speak):** `initialize{protocolVersion, capabilities, clientInfo}` → `notifications/initialized`.
  `Mcp-Session-Id` comes from the init response and is echoed on every request; 404 → re-initialize; DELETE ends the session. `MCP-Protocol-Version` is sent after init.
  Optional GET SSE stream. Servers may send `ping`, `roots/list`, `sampling/createMessage`, `elicitation/create` on SSE streams: a client that declares none of
  those capabilities answers `ping` with `{}` and the rest with JSON-RPC error -32601.
- Dual-era detection (spec "Backward Compatibility"): HTTP — send a modern request first; on 400, inspect the body (a recognised modern error ⇒ modern; otherwise fall back to `initialize`).
  stdio — probe `server/discover`, and on any error that is not a modern one fall back to `initialize`. Old HTTP+SSE (2024-11-05) transport is Deprecated.
- Common surface: `tools/list|call`, `resources/list|read|templates/list`, `prompts/list|get`, cursor pagination (`cursor` → `nextCursor`), `notifications/progress`.
  Resource-not-found error changed from -32002 to -32602 in 2026-07-28.
- OAuth 2.1 for HTTP servers (Protected Resource Metadata RFC 9728, PKCE, Client ID Metadata Documents, `iss` check RFC 9207) → **out of scope for M7**. Static
  headers + existing collection `Auth` (Bearer/API key/OAuth2 token from M3B) cover token-in-hand servers.

| Pick | Version · licence · MSRV | Runner-up | Why |
|---|---|---|---|
| **Own small client** (`serde_json::Value`-level JSON-RPC 2.0 + typed views for the ~10 methods; transports stdio = `tokio::process` + line codec, HTTP = `sendrook_http` POST + the §3 SSE parser) | — | `rmcp` 3.13.0 (2026-12-09) · Apache-2.0 · 1.88, `default-features = false, features = ["client","transport-child-process","transport-streamable-http-client"]` + our own `StreamableHttpClient` impl | See below |

Why own: (1) an API tool must show the **raw** JSON-RPC lines and HTTP headers (AR-33, UC50 "view JSON-RPC log"). rmcp exposes typed, re-serialised messages.
(2) Reusing proxy/TLS/client-cert/auth means implementing rmcp's `StreamableHttpClient` trait anyway (`post_message*`, `delete_session`, `get_stream*`) **and** producing its SSE
stream types, i.e. most of the transport work. (3) The client protocol surface is small (≈ 10 methods + 2 eras). (4) rmcp churn: 3.0.0 shipped 2026-07-28 with breaking MRTR changes,
and there were 13 minor releases by 2026-12-09. (5) The ROADMAP M7→M12 reuse (JSON-RPC + transports for the MCP server) is easier with our own framing.
rmcp facts: no reqwest unless the `reqwest*`/`auth` features are on (`auth` also pulls `oauth2`). Its subtree adds 74 crates in the probe, ~20 not otherwise needed (jiff, sha2 0.11, process-wrap, nix,
unicode-normalization, sse-stream, base64 0.23…). It passes deny as configured. It supports both eras (`ProtocolVersion::{V_2025_03_26…V_2026_07_28}`, `LATEST_WITH_INITIALIZE`).
Keep it as the **M12 server-side** candidate (macros, schema) and as a conformance oracle in tests.
Sources: https://modelcontextprotocol.io/specification/2026-07-28/changelog · …/2026-07-28/basic/transports/streamable-http · …/2026-07-28/basic/transports/stdio ·
…/2026-07-28/basic/versioning · https://modelcontextprotocol.io/specification/2025-11-25/basic/transports · https://modelcontextprotocol.io/specification/2025-11-25/basic/lifecycle ·
https://crates.io/crates/rmcp · https://github.com/modelcontextprotocol/rust-sdk/blob/main/crates/rmcp/CHANGELOG.md

## 6. Hermetic test servers (AR-101)
| Protocol | Fixture | Dev-deps |
|---|---|---|
| WebSocket | in-process echo: `TcpListener` → `tokio_tungstenite::accept_hdr_async` (checks subprotocol/headers) → echo + server-initiated ping/close. TLS via rcgen + tokio-rustls (existing pattern). | `tokio-tungstenite` dev-dep with `features = ["handshake"]` (the resolver keeps dev features out of normal builds) |
| SSE | hyper server (already a dev-dep of http/engine) or raw `TcpListener` writing scripted bytes: comments, CR/LF/CRLF mixes, `retry`, `id`, a drop to test reconnect + `Last-Event-ID`, 204 stop | none new |
| gRPC | hyper h2 server (`hyper` `server,http2` already dev-dep) hosting (a) a dynamic echo/stream service built on `tonic::server::Grpc` + our `DynamicCodec` (no codegen, no protoc), (b) `tonic_reflection::server::Builder::configure().register_encoded_file_descriptor_set(bytes).build_v1()/build_v1alpha()`. The bytes come from `protox` compiling a fixture `.proto` at test time. | `tonic-reflection` with `["server"]` (+ tokio-stream, prost-types). **No** tonic `router`/`transport` (would pull axum) |
| MCP stdio | tiny fixture bin (`[[bin]]` in a test-support crate or `tests/fixtures/mcp_stdio.rs` built via `CARGO_BIN_EXE_*`), scripted for both eras (respond to `server/discover`, or reject it then `initialize`), emit progress, a stderr line, and a legacy server→client `ping`/`sampling` request | none (serde_json) |
| MCP HTTP | hyper server: modern POST/JSON + per-request SSE, a legacy session server (`Mcp-Session-Id`, 404 → re-init, 405 on GET) | none new |
| GraphQL | hyper server returning a canned introspection JSON (fixture from a public schema with `SOURCE.txt` + licence, per the AR-92 convention) | none |

## Bổ sung bản đồ
- **Plug point `sendrook_http::connect::open` (pub(crate))** → returns `Opened{io: Box<dyn Io>, h2, absolute_form, dns, connect, tls, tls_info, proxy_auth}`. All of WS/gRPC/MCP-HTTP need a
  pub entry such as `open_stream(url, settings, opts, Alpn)` that returns the io + timing. To support a new protocol over our transport: `connect::open` gains an ALPN choice → `tls::config`
  (`build_config` hard-codes `alpn_protocols = [h2, http/1.1]`) takes ALPN as a parameter **and `ConfigKey` must include it** (configs are cached in `CONFIGS`).
- **WS over HTTP proxy:** `via_proxy` uses absolute-form for plain http. An Upgrade request needs a **CONNECT tunnel even for `ws://`** → extend the `https` flag into "tunnel required".
- **WS handshake recipe:** `h1` codec writes the GET + Upgrade headers (rows keep user casing, AR-42) → read until `\r\n\r\n` → keep the remainder buffer →
  `WebSocketStream::from_partially_read(io, rest, Role::Client, cfg)`. If the remainder is dropped, a server's first frame is lost (pitfall).
- **gRPC recipe:** `open_stream(alpn=h2 | h2c)` → `hyper::client::conn::http2::handshake(TokioExecutor, io)` → `SendRequest` wrapped as `tower::Service` →
  `Grpc::with_origin(svc, origin)` + `DynamicCodec(method)` → call kind from `MethodDescriptor::{is_client_streaming, is_server_streaming}`.
- **Descriptor sources** (cache per workspace in engine): `.proto` paths relative to the workspace (AR-26) + import paths → `protox` (spawn_blocking); or reflection → pool. Seed WKT via `GoogleFileResolver`.
- **SSE parser** is shared by UC23 SSE and MCP Streamable HTTP. Keep it pure (no tokio) so it can sit in a pure crate (AR-02) and get proptests.
- **GraphQL introspection result can exceed the AR-44 2 MB preview** (big public schemas; [INFERENCE] GitHub/Shopify are multi-MB). Return it through a dedicated command/cache, not the response preview.
- **tokio features:** workspace `tokio` lacks `process` (needed for MCP stdio). Add it in the crate that spawns. On Windows use kill-on-drop + job/process group.
- **MCP stdio runs an arbitrary command from a collection file** → it must go through the same Workspace Trust gate as scripts (`flows/workspace-trust.md`).
- **deny traps:** never enable tonic `tls-aws-lc`/`tls-*` (use our rustls), rmcp `reqwest`/`auth`, or tokio-tungstenite `__rustls-tls` (`webpki-roots` / own roots bypass `extra_roots`/platform verifier).

## Open decisions
1. **Phase size / split** — Options: (a) one M7 with ~40 AC; (b) M7A GraphQL+WS+SSE (HTTP-adjacent, UI heavy), M7B gRPC, M7C MCP client. **Recommend (b)**: earlier phases run 21–34 AC; M7 is ~40+ and has three distinct dependency stacks.
2. **MCP: own client vs `rmcp`** — Options: own / rmcp client + custom `StreamableHttpClient`. **Recommend own**: raw wire log (AR-33) and stack reuse matter more than SDK convenience, and the protocol surface is small. Revisit rmcp for the M12 server.
3. **MCP protocol eras** — Options: modern only / legacy only / dual-era. **Recommend dual-era (2026-07-28 + 2025-11-25/06-18/03-26 via `initialize`)**: most deployed servers are still legacy, and the latest spec is modern-first.
4. **MCP server→client interactions** — Options: decline all (no capabilities; -32601; show in log) / show MRTR `inputRequests` and let the user fill `inputResponses` and retry. **Recommend decline + show** in M7 and defer interactive MRTR/elicitation: Sampling/Roots are deprecated and elicitation UI is a feature in itself.
5. **MCP OAuth** — Options: full MCP auth in M7 / static headers + collection Auth only. **Recommend static only**. RFC 9728 discovery + CIMD is a phase of its own (could reuse `sendrook_auth::oauth2` + PKCE later).
6. **WS handshake owner** — Options: our `h1` codec + `from_partially_read` / tungstenite `client_async`. **Recommend own codec**: it keeps AR-41/42/33 (timing, exact headers, wire view) for WS.
7. **WS permessage-deflate** — Options: skip / implement RFC 7692 with flate2. **Recommend skip in M7** (tungstenite has none; rarely required). Document the limitation.
8. **gRPC transport** — Options: tonic `channel` (`Endpoint::connect_with_connector`) / tonic codegen-only over our hyper h2 `SendRequest`. **Recommend codegen-only**: no axum/hyper-timeout/tower-balance, one connect path with timing.
9. **gRPC-Web / Connect** — **Recommend out of scope** (M8 candidate): different framing; servers needing it are browser-first.
10. **GraphQL bundle** — Options: eager / lazy `import()` of `graphql` + `cm6-graphql`. **Recommend lazy**: ≈ +100 KB gzip only when a GraphQL tab opens.
11. **Introspection query flavour** — Options: graphql-js 17 defaults (may ask for `isOneOf`, `specifiedByURL`, input-value deprecation) / conservative June-2018-spec subset with an opt-in "full" toggle. **Recommend conservative + retry-with-subset on validation errors**: older servers reject unknown introspection fields.
12. **Crate placement** — Options: everything in `sendrook-http` / new infra crates `sendrook-grpc` (tonic, prost-reflect, protox) and `sendrook-mcp` (JSON-RPC + transports) below the engine. **Recommend new crates** (AR-01 layering): keeps protobuf deps out of builds of `http` users and gives M12 a reusable MCP crate.

## AC estimate (granularity as in M6B: one AC = one GIVEN/WHEN/THEN contract with a verify method)
| UC | Estimate | Main AC themes |
|---|---|---|
| UC22 GraphQL | 8–10 | model kind + file round-trip; engine body assembly (POST/GET, operationName, variables JSON errors); introspection command + size path; CLI send parity; editor highlight/lint/completion from schema; docs explorer navigation + `onShowInDocs`; schema refresh/cache; i18n/a11y |
| UC23 WebSocket + SSE | 10–12 | WS handshake (headers/subprotocol/timing/wire, proxy CONNECT, wss + client cert); send text/binary, auto-pong, close codes; message log with timestamps + limits/spill; cancel/disconnect; SSE parser conformance (proptest); reconnect + Last-Event-ID + 204 stop; UI log panel; CLI streaming output |
| UC24 gRPC | 10–12 | `.proto` load (imports, WKT, error position); reflection v1 + v1alpha fallback; method picker + JSON sample; unary; server/client/bidi streaming; metadata incl. `-bin`, trailers, status details; deadline + cancel; TLS/h2c; CLI parity |
| UC50 MCP client | 9–11 | model kind (stdio cmd/args/env, HTTP url/headers) + trust gate; dual-era handshake (discover vs initialize, session id, 404 re-init); tools/resources/prompts list with pagination; call tool / read resource / get prompt with args form from `inputSchema`; progress + SSE responses; JSON-RPC raw log; server→client decline; cancel; stderr capture |
| **Total** | **≈ 37–45** | → supports Open decision 1 (split) |
