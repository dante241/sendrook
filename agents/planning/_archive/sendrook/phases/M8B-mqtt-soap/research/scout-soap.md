# M8B scout — SOAP/WSDL (ScoutSoap, 2026-12-14)

Scope: the SOAP half of M8B (N3/N4/N5 of `M8-protocols-extra/research/discuss.md` §3). Spike: `/tmp/m8b-soap/` (throwaway).

## 1. quick-xml

- `Cargo.lock`: **one** version, `quick-xml 0.42.0` (deps: `memchr` only; 0.41.0 also sits in `~/.cargo/registry`, not in our lock). It comes in **only transitively**: `plist 1.10.3` ← `tauri` / `tauri-codegen` / `tauri-utils` (`cargo tree -i quick-xml`). No workspace crate uses it directly, and it is not in `[workspace.dependencies]`.
- Features (0.42.0 `Cargo.toml`): `default = []`, `encoding`, `serialize` (serde), `serde-types`, `async-tokio`, `escape-html`, `overlapped-lists`. **Use `default-features = false`, with no features.** The pull `NsReader` API is enough, and we need no serde and no tokio, so `sendrook-soap` stays pure.
- Licences: quick-xml MIT, memchr MIT/Unlicense. Both are already in the graph, and `deny.toml` `[licenses] allow` has MIT. `multiple-versions = "allow"` and `wildcards = "deny"`, so the version req must be `"0.42"` (no `*`). **No new licence and no new crate in the lock.**
- **Spike result (works):** `NsReader::from_str` + `read_resolved_event()` parsed a CurrencyConverter-like WSDL (types/XSD with element + inline and named `complexType/sequence`, recursive named type, `xsd:import schemaLocation`, message/part `element=`, portType, two bindings `soap:` + `soap12:` with `soapAction`, service with two ports and `soap:address`/`soap12:address`). Every QName attribute (`element=`, `type=`, `message=`, `binding=`) resolves with `r.resolver().resolve(QName(v), true)` to `{ns}local`.
- **API traps in 0.42 (do not copy 0.3x examples):**
  - `QName`, `Namespace`, `local_name()` and `try_get_attribute(&str)` are **`&str`-based**, no longer `&[u8]`.
  - `Attribute::unescape_value()` is `#[deprecated]` → use `normalized_value(XmlVersion)` (clippy `-D warnings` would fail).
  - Without the `encoding` feature only UTF-8 input is accepted. A UTF-16 or ISO-8859-1 WSDL → `soap.wsdl_invalid`; this is a documented limit.

## 2. Crate design — `sendrook-soap: {model}` (N3)

**Precedent:** `sendrook-grpc` (`crates/grpc/src/{lib,error,services,skeleton}.rs`). It uses modules with no re-exports, `GrpcError::code()/args()`, view types in `sendrook-model` (`GrpcServices` at `crates/model/src/protocol.rs`), and the skeleton rule `skeleton.rs` `const MAX_DEPTH: usize = 3` ("nested messages stop as `{}`; input message is depth 0").

**Cargo:** deps are `sendrook-model`, `quick-xml = { workspace, default-features = false }` (add `quick-xml = { version = "0.42", default-features = false }` to the root `[workspace.dependencies]`), `url`, `thiserror`. There is **no tokio and no sendrook-http**. Feature `fixture = []` (see §6).

**Sans-IO loader (recommended over a fetch callback).** The engine fetch is async (`run_scoped`) and a pure crate cannot await a callback. So the crate exposes a step-driven loader:
```rust
pub mod wsdl {
  pub enum Location { Url(url::Url), File(String /* workspace-relative, '/' separated */) }
  pub struct Loader { /* docs by location, pending set, limits */ }
  impl Loader {
    pub fn new(root: Location) -> Self;
    pub fn pending(&self) -> Vec<Location>;            // wsdl:import @location, xsd:import/include @schemaLocation, resolved against the importing doc
    pub fn add(&mut self, at: &Location, bytes: &[u8]) -> Result<(), SoapError>; // parse, queue new imports (dedup by location → no cycles)
    pub fn finish(self) -> Result<Wsdl, SoapError>;    // link message→portType→binding→service
  }
  pub fn parse(bytes: &[u8], at: Location) -> Result<Wsdl, SoapError>; // single doc, no imports (tests, inline)
}
```
The engine loop is `while !pending.empty { fetch each (URL via send, file under root) → add }`. Caps: at most 32 documents and a byte limit per document (reuse the `SCHEMA_MAX_BYTES` idea from `crates/engine/src/graphql.rs`). Over a cap → `soap.wsdl_too_large`.

**Model and queries** (in `wsdl`): `Wsdl::services(&self) -> SoapServices` (model type, below). It lists only ports whose binding is `soap:`/`soap12:`; HTTP-GET/POST bindings are skipped. Each port carries `version: SoapVersion`, `address` (`soap:address@location`) and its operations `{ name, action /* soapAction, may be "" */, style: Document|Rpc, input: "{ns}Element" }`. WSDL 2.0 (root `description`, ns `http://www.w3.org/ns/wsdl`) → `soap.wsdl_unsupported{feature:"wsdl2"}`. `use="encoded"` still gets a skeleton (literal shape), with a warning.

**Envelope** (`envelope` module): `envelope::skeleton(wsdl, service, port, operation) -> Result<String, SoapError>`, where the version comes from the port binding.
- **Document/literal:** the Body child is the part element. `elementFormDefault="qualified"` → children in the `tns` namespace; unqualified → only the wrapper is prefixed `tns:`.
- **Rpc/literal:** the wrapper is named after the operation, in `soap:body@namespace`, and holds unqualified part children.
- `soap:header` parts are skeletoned into `<soap:Header>`.
- **Depth rule = gRPC's:** the input element is depth 0, and elements at depth ≥ 3 are written empty (`<Inner/>`), which also bounds recursive types.
- Values by XSD type: string `?`→ **use `""`** like gRPC defaults; numbers `0`; boolean `false`; dateTime `1970-01-01T00:00:00Z`; enumeration → its first value.
- `minOccurs="0"` elements are kept, each with a `<!-- optional -->` comment. `maxOccurs>1` → one element. Indent 2.

**Fault** (`fault` module): `fault::parse(body: &[u8]) -> Option<Fault>`. It returns `Some` only when the root is `Envelope` (1.1 ns `http://schemas.xmlsoap.org/soap/envelope/` or 1.2 `http://www.w3.org/2003/05/soap-envelope`) and `Body/Fault` exists.
- `Fault { version, code, subcode: Option<String>, reason, actor: Option<String> /* 1.1 faultactor, 1.2 Role */, detail: Option<String> /* raw inner XML, truncated */ }`.
- 1.1 fields: `faultcode`/`faultstring`/`faultactor`/`detail`.
- 1.2 fields: `Code/Value`, `Code/Subcode/Value`, `Reason/Text` (first, or `xml:lang="en"`), `Role`, `Detail`.
- A malformed body → `None` (the body view still shows it).

**Errors** — `crates/soap/src/error.rs`, `SoapError` with `code()`/`args()` as in `crates/grpc/src/error.rs`:

| Code | Args |
|---|---|
| `soap.wsdl_invalid` | `location, line, column, message` (not well-formed, not WSDL 1.1, dangling QName) |
| `soap.wsdl_unsupported` | `feature` |
| `soap.wsdl_fetch_failed` | `location, status` |
| `soap.wsdl_too_large` | `bytes, max` |
| `soap.operation_not_found` | `operation` |
| `soap.no_soap_port` | (WSDL has no SOAP binding) |

`SoapError::PathOutside` → `"workspace.path_outside"`, as `GrpcError::PathOutside`. Warning `soap.fault {code, reason}` (§3).

Wiring:
- `EngineError::Soap(#[from] SoapError)` (`crates/engine/src/error.rs`, beside `Grpc(#[from] GrpcError)`), with its arms in `code()`/`args()`.
- Codes go into `ERROR_CODES` and `soap.fault` into `WARNING_CODES`.
- Keys `soap-wsdl_invalid = …` go into `locales/{en,vi}/errors.ftl`.
- New contract test `crates/engine/tests/codes_m4c/m8b.rs`: a `CODES` table like `m7b.rs`, plus `app/ui/tests/acceptance/m8b/i18n.test.ts` like m7b.

**Layering and purity** (`crates/engine/tests/layering.rs`):
- `allowed()` gets `("sendrook-soap", {"sendrook-model"})`, and `"sendrook-soap"` joins the engine set.
- `FORBIDDEN_IN_PURE` gets `("sendrook-soap","tokio")`.
- An `ac25_e`-style dependency-line test (as in `codes_m4c/m7b.rs` `ac25_e_contract_dependency_lines_and_cargo_deny`) pins `("quick-xml","^0.42", false, &[])` and the `sendrook-soap` req `^0.1.0` with a path dep, then runs `cargo deny`.
- Root `Cargo.toml` gets `sendrook-soap = { path = "crates/soap", version = "0.1.0" }`.

## 3. Model + engine

**gRPC today:**
- `Request.grpc: Option<GrpcSpec>`; `GrpcSpec { source: GrpcSource, method, message, #[serde(flatten)] extra }` (`crates/model/src/protocol.rs`). Specs are "kept when the kind changes".
- `Engine::grpc_services / grpc_skeleton / grpc_pool` (`crates/engine/src/grpc.rs`) use `PoolCache` (Mutex<HashMap<Id,(pool,fetched_ms)>>), which is **cleared on workspace open** (`lib.rs` `grpc_pools.clear()`).
- `.proto` files are confined by `compile_protos` (`canonical_root` + `checked`, unless `user_settings().allow_outside_workspace`).
- Tauri side: `app/src-tauri/src/commands/grpc.rs` `grpc_services(window,id,refresh,draft)` and `grpc_skeleton(window,id,method,draft)` with `adopt(draft)`, registered in `app/src-tauri/src/lib.rs`. UI store: `app/ui/src/lib/stores/grpc.ts` `loadServices`/`forgetServices`.

**Proposed model** (`crates/model/src/protocol.rs`, `Request.soap: Option<SoapSpec>` written after `socketio`):
```rust
pub struct SoapSpec { #[serde(default, skip_serializing_if="String::is_empty")] pub wsdl: String, // URL or workspace-relative path; may hold templates
  pub service: String, pub port: String, pub operation: String,
  #[serde(default)] pub version: SoapVersion,              // Soap11 (default) | Soap12, snake_case "soap11"/"soap12"
  #[serde(default, skip_serializing_if="String::is_empty")] pub action: String, // SOAPAction copied when the operation is picked
  #[serde(flatten)] pub extra: Extra }
impl SoapSpec { pub fn auto_headers(&self) -> Vec<(&'static str, String)> } // pure: one source for send, preview and exporters
pub struct SoapServices { fetched_unix_ms: u64, services: Vec<SoapServiceInfo{name, ports: Vec<SoapPortInfo{name, version, address, operations: Vec<SoapOperationInfo{name, action, style, input}>}>}> }
```
- **Key decision: store `action` (and the endpoint in `Request.url`) when the user picks an operation.** Then send, run, CLI, export and history never fetch the WSDL; it is needed only for the tree and the skeleton.
- Body = `Body::Raw { lang: Xml, text: envelope }`, so templates, history, runner, assertions and scripts work unchanged.
- `change_kind(Soap)` (`crates/model/src/edit.rs`) sets the method to `POST`, makes the body `Raw Xml` (minimal 1.1 envelope if it was not raw XML) and creates the spec with `get_or_insert_with`.
- New edit `RequestEdit::Soap(Option<SoapSpec>)`; `Request::new_of_kind` handles `Soap`.
- `RequestKind::Soap.min_format_version() = Some(10)`.
- **No bump is needed for a leftover `soap:` key** on an HTTP request: `Request` has `#[serde(flatten)] extra`, so an M8A build keeps it.

**Auto headers (AR-42: auto, shown, user can disable or override):**
- Precedent: the GraphQL `Accept` in `resolve` (`crates/engine/src/send.rs`, the `GRAPHQL_ACCEPT` push with `HeaderOrigin::auto()`). It is skipped when the user has an enabled header of that name or lists it in `disabled_auto_headers`.
- For kind `Soap`, push `spec.auto_headers()`:
  - 1.1: `Content-Type: text/xml; charset=utf-8` + `SOAPAction: "<action>"` (always quoted, `""` when empty, per WS-I BP).
  - 1.2: `Content-Type: application/soap+xml; charset=utf-8; action="<action>"` (the action param is omitted when empty).
- Because these join `request.headers`, the body-derived `Content-Type: application/xml` row of `sendrook_http::auto_rows` (`RawLang::Xml` in `crates/http/src/body.rs` `raw_content_type`) becomes `overridden` and is not sent.
- **Trap:** `Engine::auto_headers` (editor preview) would then show `application/xml (overridden)` and no SOAPAction row. Post-process it for kind Soap: replace the Content-Type row value and append SOAPAction rows from `auto_headers()`, so the editor lists them as auto rows that the user can disable. `sendrook-http` stays unchanged.

**WSDL fetch and cache:**
- `Engine::soap_operations(id, ctx, refresh) -> SoapServices` and `Engine::soap_envelope(id, ctx, service, port, operation) -> String`.
- `SoapCache` keyed `(Id, resolved wsdl location, env)` like `graphql::SchemaCache`, holding the parsed `Wsdl` + `fetched_ms`. Clear it in `lib.rs` beside `graphql_schemas.clear()`.
- **URL fetch:** reuse `run_scoped` like `graphql_schema`, so proxy, PAC, CA, client cert, auth and a console entry come with it, with no history and no scripts. This needs a new `SendScope` field (today only `body: Option<Body>`, "sent … as POST"): add `get: Option<String>` = "GET this URL instead, no body".
  - Send the auth only to the request's or WSDL's own origin for cross-host imports. [INFERENCE] Mirror the redirect credential rule of `sendrook-http`; verify at plan time.
- **Files:** read under the root via `canonical_root`/`checked` + `allow_outside_workspace`, exactly as `compile_protos` does → `EngineError::PathOutside`.
- **Tauri commands** (`app/src-tauri/src/commands/soap.rs`, mirroring grpc.rs with `adopt(draft)`): `soap_operations(window, id, refresh, draft)` (= "Load WSDL…"/"Refetch"; a separate `soap_load_wsdl` is redundant, as gRPC has no `grpc_load`) and `soap_envelope(window, id, service, port, operation, draft)`. Register them in `lib.rs`, regenerate bindings (`UPDATE_BINDINGS=1 cargo test -p sendrook-app --test bindings`), and add store `app/ui/src/lib/stores/soap.ts` copied from `grpc.ts`.
- Picking an operation, done UI-side as for gRPC: `RequestEdit::Soap(spec+action+version)`, `RequestEdit::Url(address)`, and the body = the `soap_envelope` result. If the envelope was edited, use `ConfirmDialog` first.

**Fault:**
- After a soap send, when the response is XML and ≤ the display limit, run `sendrook_soap::fault::parse` and add warning `soap.fault {code, reason}` (+ `detail` arg truncated) to the response warnings.
- One carrier serves every surface: `ResponseView.warnings` (`crates/model/src/view.rs`), CLI `print_warnings`, run reports and history.
- UI: a Fault card in `ResponseViewer.svelte` at the warnings section (it already renders `view.warnings`). Render `soap.fault` as a card (code chip, reason, collapsible detail) above the body tabs. No `ResponseView` field needed.

**CLI / run / export gates** (files the new kinds touch: `rg RequestKind::Socketio` lists engine `error.rs, export.rs, leaks.rs, send.rs, session.rs, session/dialect.rs`, import `export/har.rs, insomnia.rs`, model `edit.rs, lib.rs`):
- `send` (`send.rs` gate `matches!(kind, Websocket|Sse|Grpc|Mcp|Socketio)` → `SendKindUnsupported`): Soap is **not** listed, so `sendrook send` works as HTTP; add `Mqtt` there.
- `run`: `skipped_kind` (`send.rs`) has a catch-all `kind => Some(kind_name(kind))`, so **Soap must be added as `None`** or runs, load tests and monitors will skip it with `run.kind_skipped`.
- Export snippet: `check_exportable` (`export.rs`) allows Soap; add `Mqtt`.

**Existing-test trap:** these tests use **`kind: soap` as the "unknown kind"** and break once `Soap` exists: `crates/engine/tests/acceptance_m5a/m7a/workspace.rs` `ac02_e_unknown_kind_or_body_type_warns_for_that_file_only` and `crates/workspace/tests/workspace_fs.rs` `ac02_e_unknown_kind_is_parse_warning_for_that_file_only`. Move them to e.g. `kind: carrier_pigeon` (`type: soap` for the body stays unknown, but rename it too for clarity).

## 4. UI (N4)

- **Artboards** live in `tools/fidelity/refs/*.png` (`Grpc.png`, `Realtime*.png`, `GraphQL*.png`, `McpClient.png`, …), rendered from `docs/design/sendrook-ui/source/*.dc.html` by `tools/fidelity/render-refs.sh`.
- **There is no SOAP artboard** (no `Soap*` in refs or source). SOAP appears only as a sidebar row: `<span class="meth m-other">SOAP</span> CurrencyConverter` in `Grpc/GraphQL/Realtime/McpClient.dc.html`. Six `"phase": "M8B"` masks are in `tools/fidelity/screens.json`.
- **gRPC pieces to copy:**
  - `protocols/GrpcServices.svelte` (aside): header + Refetch, `head` snippet slot, fold-open tree, rows with `aria-current`, testids `grpc-*`.
  - `protocols/GrpcEditor.svelte` request line: the kind `PopUp` labelled `ctx-request-kind`, sections `message|metadata|auth`, and `asideOpen`.
  - The HTTP editor `editor/RequestEditor.svelte` (884 lines): method `PopUp` with kinds after a rule (`KIND = 'kind:'`, `REQUEST_KINDS` list, also in `GraphqlEditor.svelte` and `sidebar/Sidebar.svelte` — add `'soap'` (+`'mqtt'`) to all three) and `RequestTabs` (`request-tabs.ts` `REQUEST_TABS`: params, auth, headers, body, scripts, settings, docs, examples).
- **Recommend N4 option (a), built like `GraphqlEditor`.** GraphQL is the precedent for an HTTP-sent kind with its own lazy editor plus an aside. App dispatch (`App.svelte`, the `kind === 'http'` / `loadGraphqlEditor()` chain) takes `loadSoapEditor()`.
  - `protocols/SoapEditor.svelte`: request line `SOAP ▾` kind pop-up + URL + Send.
  - Sections: Envelope (XML CodeMirror) · Headers (with the SOAP auto rows) · Auth · Scripts · Settings · Docs.
  - The `response()` snippet = `ResponseViewer` (Fault card included).
  - `protocols/SoapOperations.svelte` aside: Service › Port (version chip 1.1/1.2) › Operation, search, `head` = WSDL field (URL/file, "Load WSDL…") + Refetch. It is a copy of `GrpcServices.svelte`, not a generalisation (its testids and i18n keys are grpc-specific).
  - Reason: RequestEditor stays untouched (it is large and pinned by many tests), and no new design tokens are needed.
  - Record this as an artboard extension like the M8A SIO decision. Option (c) (no tree) misses the demo's "picks operation" step.

## 5. Import / export

- **Postman:** the docs (learning.postman.com "Make HTTP calls using the SOAP protocol") create SOAP as an **HTTP** request: POST, raw XML body, manual `Content-Type: text/xml` + `SOAPAction` headers. The v2.1 collection schema has no SOAP item type. Postman's WSDL import also generates plain HTTP items.
- **Insomnia:** its WSDL import likewise yields normal requests. [INFERENCE from the Insomnia export model, which has no soap type; not re-checked against a file.]
- **Recommend: keep them HTTP** (N5 holds). Mapping by heuristics (`soap:Envelope` body + `SOAPAction`) would make a `kind: soap` with no WSDL, and it buys nothing: the request sends identically.
- **Export:** Soap is exported as **HTTP POST with the envelope**, not `export.kind_skipped`.
  - Add `RequestKind::Soap => None` (and `Mqtt => Some("mqtt")`) to `crates/import/src/export/har.rs` `kind_skipped`. It is shared by the exporters [verify the callers].
  - Exporters work on the stored `Request`, so they must add `SoapSpec::auto_headers()` unless the user overrides or disables them; otherwise the export loses SOAPAction.
  - The snippet/cURL path goes through `resolve` and gets them for free.

## 6. Fixture

- **Precedent:**
  - `sendrook-grpc` feature `fixture` (`crates/grpc/src/fixture.rs`, `Fixture::url()`, recorded calls).
  - Engine feature `fixture` (`crates/engine/Cargo.toml`: `fixture = ["tokio-tungstenite/handshake","dep:rcgen","dep:tokio-rustls"]`, `acceptance = ["fixture"]`) with `crates/engine/src/fixture.rs` `Server` (thread + own runtime, 127.0.0.1, optional TLS `tls_acceptor()`, `kill`/`restart`, records) + `fixture/{sio,graphql_ws}.rs`.
  - App and CLI pull it as dev-deps.
- **Recommend:**
  - `crates/soap/src/fixture.rs` (feature `fixture = []`, pure) with `pub const CURRENCY_WSDL`, `COMMON_XSD`, `TYPES_XSD` (`include_str!` of `crates/soap/src/fixture/currency/{currency.wsdl,types.xsd,common.xsd}`; `{{address}}` placeholder in `soap:address`).
  - The WSDL has a `wsdl:import` of types.xsd plus an `xsd:import` of common.xsd, so both import kinds are exercised. It has a SOAP 1.1 and a 1.2 port, document/literal, one rpc/literal op, a recursive type (depth rule) and an optional element.
  - The soap crate unit tests feed the `Loader` from these constants.
  - Engine `crates/engine/src/fixture/soap.rs`: a minimal HTTP/1.1 server on a std/tokio listener (the WS `Server` is upgrade-specific; reuse `tls_acceptor` for https):
    - `GET /currency.wsdl`, `/types.xsd`, `/common.xsd` (address substituted with its port; optional Basic-auth variant to prove auth reuse).
    - `POST /currency.asmx`: picks 1.1/1.2 by Content-Type, records method, headers and body.
    - `ConvertCurrency` → response envelope. `From=XXX` → 500 + `soap:Fault` (1.1 `faultcode/faultstring/detail`; 1.2 `Code/Subcode/Reason/Detail`).
  - A workspace fixture for files: the same WSDL copied under a test workspace dir, to prove the file path and `workspace.path_outside`.

## Bổ sung bản đồ

- **Entry points:**
  - `sendrook_soap::wsdl::Loader` (sans-IO: `pending` → `add` → `finish`), `Wsdl::services`, `envelope::skeleton`, `fault::parse`, `SoapError::code/args`.
  - Engine: `Engine::soap_operations` / `soap_envelope`, `SoapCache`.
  - Tauri: `commands/soap.rs`. UI: `stores/soap.ts`, `protocols/SoapEditor.svelte`, `protocols/SoapOperations.svelte`.
- **Recipes:**
  - **Add a request kind:** `RequestKind` + `min_format_version` (`model/protocol.rs`) → `Request` field + `RequestEdit` + `change_kind` + `new_of_kind` (`model/edit.rs`, `model/lib.rs`) → send gate and `skipped_kind` (`engine/send.rs`) → `check_exportable` (`engine/export.rs`) → `har.rs::kind_skipped` → `REQUEST_KINDS` ×3 (RequestEditor, GraphqlEditor, Sidebar) → `App.svelte` editor dispatch → bindings regen. Then fix the compile errors in `leaks.rs`, `session.rs`, `session/dialect.rs` and `insomnia.rs`.
  - **Add a pure crate:** root `[workspace.dependencies]` → `layering.rs::allowed()` + engine set + `FORBIDDEN_IN_PURE` → dependency-line test (`codes_m4c/m7b.rs` `ac25_e` style).
  - **Add error codes:** crate `XError::code/args` → `EngineError::X(#[from])` arms → `ERROR_CODES`/`WARNING_CODES` → `locales/{en,vi}/errors.ftl` `x-code_name` → `codes_m4c/<phase>.rs` CODES table → UI i18n test.
  - **Add an auto header shown in the editor:** push in `resolve` with `HeaderOrigin::auto()` (GraphQL `Accept` precedent, respect user headers and `disabled_auto_headers`) and post-process `Engine::auto_headers`. For exports, take the values from a pure model method.
  - **Fetch an auxiliary document like the request** (proxy, TLS, auth, console, no history or scripts): `run_scoped` with a `SendScope`, as `graphql_schema` does.
- **Traps:**
  - quick-xml 0.42 is `&str`-based and `unescape_value` is deprecated (use `normalized_value`); UTF-8 only without `encoding`.
  - The `kind: soap` "unknown kind" tests in `m7a/workspace.rs` and `workspace_fs.rs` break once Soap exists.
  - `skipped_kind` has a catch-all, so a new HTTP-sent kind is silently skipped by runs.
  - Exporters see the stored Request, so resolve-time auto headers are missing unless added explicitly.
  - Store `action` in `SoapSpec` so send never needs the WSDL.
  - Caches must be cleared on workspace open (`lib.rs` beside `graphql_schemas.clear()`).
