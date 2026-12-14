# sendrook-soap

SOAP without IO, used by the engine (`crates/engine/src/soap.rs`, `send.rs`): WSDL 1.1 loading into a service tree, sample envelopes for an operation and SOAP 1.1 / 1.2 fault parsing. Pure and sync: normal deps are `sendrook-model`, `quick-xml` (no default features), `thiserror`, `url`; no tokio, no file or network access. Items are used through their module path (`wsdl`, `envelope`, `fault`, `error`; nothing re-exported). The request model (`SoapSpec`, `SoapVersion`, `SoapServices` …) is in [model.md](model.md); the engine side (fetching, cache, send, fault warning) in [engine.md](engine.md#soap).

## How it works
- **Loading (`wsdl.rs`):** `Loader::new(Location)` → loop `pending` (documents still needed, in discovery order) → the caller fetches each one and calls `add(&at, bytes)` (parses it, queues its `wsdl:import@location` and `xsd:import` / `include` / `redefine@schemaLocation` targets, each document once) → `finish` (every document added, every message element declared) → `Wsdl`. `Location` is `Url(Url)` or `File(String)` (workspace-relative, `/`-separated); an import is resolved against the document that names it (`Location::join`: an `http(s)` URL from a file stays a URL). `parse(bytes, at)` reads one document without its imports. Limits: `WSDL_MAX_DOCS` (32, root included) and `WSDL_MAX_BYTES` (8 MiB per document), both `soap.wsdl_too_large` (`bytes` = the document count when the limit is on documents).
- **Documents (`wsdl/dom.rs`, `wsdl/xsd.rs`):** a small namespace-resolved DOM (UTF-8 only, elements nested deeper than `MAX_DEPTH` (256) → `soap.wsdl_invalid`) and the XML Schema subset a sample needs (global elements, complex and simple types). The root must be WSDL 1.1 `definitions` or an XSD `schema`; a WSDL 2.0 document is `soap.wsdl_unsupported {feature: wsdl2}`, anything else `soap.wsdl_invalid {location, line, column, message}`.
- **Services:** `Wsdl::services` → `SoapServices` with SOAP ports only (SOAP 1.1 or 1.2 binding → `SoapVersion`), each operation's `action`, `style` (`document` | `rpc`) and input element as `{ns}Local`; `fetched_unix_ms` is filled by the caller. A WSDL without any SOAP port fails to load (`soap.no_soap_port`).
- **Sample envelope (`envelope.rs`):** `envelope::skeleton(&Wsdl, service, port, operation)` → 2-space indented envelope of the port's SOAP version: header parts, then the body (document: the input parts; rpc: an operation wrapper element around them). Type defaults: string `""`, number `0`, boolean `false`, dateTime epoch, first enumeration value; `<!-- optional -->` before each `minOccurs="0"` element. Nested complex elements stop as `<x/>` at depth `MAX_DEPTH` (3, the input element is 0) or once the output passes `MAX_SAMPLE_BYTES` (1 MiB), the same depth rule as gRPC's `skeleton::of`. Unknown operation → `soap.operation_not_found {operation: service/port/operation}`.
- **Faults (`fault.rs`):** `fault::parse(body)` → `Option<Fault { version, code, subcode, reason, actor, detail }>`; `None` when the body is no SOAP envelope or holds no fault. 1.2 `Code/Value`, `Subcode/Value`, `Reason/Text`, `Role`, `Detail` map to the 1.1 `faultcode`, -, `faultstring`, `faultactor`, `detail`; `detail` is the child XML verbatim, cut at `FAULT_DETAIL_MAX` (4096).
- **Errors (`error.rs`):** `SoapError::code()` → `soap.wsdl_invalid`, `soap.wsdl_unsupported`, `soap.wsdl_too_large`, `soap.operation_not_found`, `soap.no_soap_port`, `workspace.path_outside` (`PathOutside`); `args()` for the Fluent text in `errors.ftl`. The engine adds `soap.wsdl_missing`, `soap.wsdl_fetch_failed` and the `soap.fault` warning.
- **Fixture** (feature `fixture`, tests only): `fixture::CURRENCY_WSDL` with `TYPES_XSD` / `COMMON_XSD` (a WSDL spread over imports) and `WSDL2_SAMPLE`, used by the engine's `fixture::soap` server and other crates' tests.

## Want to change X → touch
| Want | Change |
|---|---|
| Another schema construct in samples | `wsdl/xsd.rs` (`Schema`, `Type`, `Decl`) → `Writer` in `envelope.rs` → unit tests in `src/envelope/tests.rs` |
| Another import kind | `collect_imports` (`wsdl.rs`) |
| A new error | `SoapError` variant + `code()` + `args()` → engine `ERROR_CODES` (`error.rs`) → `errors.ftl` en + vi |
| A new fault field | `Fault` + `fault::parse` → engine `soap_fault` (`send.rs`) → `soap.fault` args + UI fault card |

## Traps
- quick-xml 0.42 reads `&str`: use `normalized_value`, not `unescape_value`. Built without its `encoding` feature it reads UTF-8 only, so a document in another encoding is `soap.wsdl_invalid`, not decoded.
- The crate never fetches: a new document source belongs in the engine's `soap_wsdl` loop (and must keep files under the workspace root and auth on the trusted origins), never here.
- `WsdlTooLarge.bytes` carries two meanings (documents or bytes); the Fluent text selects on `max`.

## Verify
`cargo test -p sendrook-soap` (lib tests in `src/{wsdl,envelope,fault}/tests.rs`); engine side: `cargo test -p sendrook-engine --features fixture --test runner -- soap_wsdl:: soap_send:: soap_export::`.
