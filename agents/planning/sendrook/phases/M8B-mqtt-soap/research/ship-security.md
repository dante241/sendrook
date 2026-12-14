# Ship review M8B: security lens

Range: `git diff 075a6da8..HEAD` (code only). Read-only review; known gate failures (rustfmt, soap_send ac21_h, app ipc ac15_a, layering matrix, 7 UI acceptance tests) are not repeated here.

Counts: **P1 1 · P2 1 · P3 3**

---

## P1-1 Cross-origin WSDL/XSD imports still carry typed `Authorization` / `Cookie` headers (D24)

- **Violates:** D24 ("header `Authorization` của request chỉ gửi khi origin của tài liệu = origin URL request hoặc origin URL WSDL gốc (theo luật credential khi redirect của `sendrook-http`; khác origin → `SendScope.auth = false`)"), AC-20 (cross-origin document → GET without `authorization`), AR-83 spirit.
- **Where:** `crates/engine/src/send.rs:608-610` (`if !scope.auth { request.auth = Auth::None; }`), used by `crates/engine/src/soap.rs:117` / `soap_get` (`SendScope { get, auth, .. }`).
- **Evidence:** `scope.auth == false` only swaps the request's `Auth` block for `Auth::None`. The request's own header rows and every header it inherits from its folders/collection are still merged by `resolve` and sent. So an `Authorization: Bearer {{token}}` row (common at collection level), a typed `Cookie` row or `Proxy-Authorization` row goes to every import origin. The WSDL's content picks those origins (`schemaLocation="https://other.example/x.xsd"`). The redirect rule D24 points to drops more: `crates/http/src/lib.rs:356` `CROSS_ORIGIN_DROPPED = ["authorization", "cookie", "proxy-authorization", "host"]`, plus every `HeaderOriginKind::Auth` row (`Hop::follow`). AC-20.k only tests Basic auth from the Auth block, so the suite passes while typed credentials leak to a third party.
- **Fix:** When `!scope.auth`, apply the cross-origin redirect filter to the **resolved** headers after inheritance is merged, not only to `request.auth`. For example, in `prepare` after `resolve`, drop rows whose name is in `authorization|cookie|proxy-authorization` or whose `origin.kind == HeaderOriginKind::Auth`. Better: export the filter from `sendrook-http` so both paths use one list. Add an AC-20.k case with a collection-level `Authorization` header row and a typed `Cookie` row, and assert the cross-origin GET has neither.

## P2-1 Deeply nested WSDL/XSD overflows the stack and aborts the app

- **Violates:** D24 limits are meant to bound hostile documents (`WSDL_MAX_DOCS`/`WSDL_MAX_BYTES`), but nesting depth has no bound. D8 / AC-17 robustness.
- **Where:** `crates/soap/src/wsdl/dom.rs:77-123` (tree built with no depth limit), `crates/soap/src/wsdl.rs:482-494` (`collect_imports` recurses once per nesting level), and the drop of `Node { children: Vec<Node> }` (drop glue recurses once per level). `crates/soap/src/wsdl/xsd.rs:132` (`collect`) recurses too.
- **Evidence:** `dom::read` itself is iterative, but it returns a tree whose depth equals the document's element depth. An 8 MiB document of `<a>` … `</a>` (7 bytes per level) gives about 1.1 M levels. Even about 100 k levels (about 700 KB) is far past the 2 MiB stack of a tokio worker: no `thread_stack_size` is set in engine/app. `Loader::add` runs `collect_imports` on the tree, and the tree is dropped recursively on every path, including the error path where the root check in `document()` fails. A stack overflow is a process abort, not a panic. A WSDL URL or a workspace file can kill the desktop app, and drafts not yet saved are lost. This can also happen through `soap_operations` (IPC) on a plain "Load WSDL" click. `fault::parse` streams without recursion and is not affected.
- **Fix:** Track depth in `dom::read` (`stack.len()`) and fail with `soap.wsdl_invalid {location, line, column, message: "nesting deeper than N"}` once it passes a constant such as `WSDL_MAX_DEPTH = 256`. Real WSDL/XSD stays well under 50. That one bound also caps `collect_imports`, `xsd::collect` and drop recursion. Add a `wsdl::` unit test with a 10 000-deep document that expects `WsdlInvalid`.

## P3-1 Sample envelope grows as `k^3` with field count (memory/hang from a small WSDL)

- **Where:** `crates/soap/src/envelope.rs:151-174` (`element` expands every child of a complex type down to `MAX_DEPTH = 3`) and line 12.
- **Evidence:** The depth bound caps depth but not breadth. A self-referencing `complexType T` with k children of type `T` writes about k + k² + k³ lines. With k = 1000, a WSDL of about 45 KB, that is about 10⁹ lines (tens of GB): `soap_envelope` (operation select in the GUI) runs out of memory and aborts. The grpc `skeleton` has the same shape (precedent), so this is P3.
- **Fix:** Cap the output: stop expanding and write `<x/>` once `out.len()` passes a budget such as 1 MiB, or cap the elements written. Unit test: a k=200 recursive type gives output under the budget.

## P3-2 `mqtt.packet_invalid` preview can show the CONNECT password when the peer echoes CONNECT

- **Violates:** D5 / AC-07 / AC-14 ("CONNECT không lộ mật khẩu"; `s3cret` not in console entries), AR-72 spirit.
- **Where:** `crates/engine/src/session/mqtt.rs:173-176` (`preview: format!("{packet:?}").chars().take(96)`). Also `crates/engine/src/session/mqtt/codec.rs:697-704` (`unwritable` formats `{p:?}` of the packet). That path is unreachable for CONNECT today because size is checked first.
- **Evidence:** `codec::read` decodes broker-side packet types too: `from4`/`from5` map `Connect` and its `login`. If the peer sends back a CONNECT instead of a CONNACK (a TCP echo service, a wrong port behind a proxy, a broken test broker), `connack` returns `MqttPacketInvalid` with the `Debug` of `Packet::Connect`. That `Debug` includes `login: Some(("user", "pass…`. With an empty client id and a short username, about 12 characters of the password fit inside the 96-char cut. The error goes to the UI `ErrorInfo` and to the console entry via `console.finish(Failed)`. The console only knows the base64 of the Basic header and secret-variable values. A password typed into the Basic auth block is therefore not scrubbed there.
- **Fix:** Name only the packet type in this preview (for example `format!("{} instead of CONNACK", kind_name(&packet))`), or give `Packet::Connect` a manual `Debug` that prints `login` as `("user", "***")`. Use the same for `unwritable`.

## P3-3 SOAP loader errors echo the resolved WSDL URL (userinfo password, query tokens)

- **Where:** `crates/engine/src/soap.rs:165-166` (`SoapWsdlFetchFailed { location: url.to_string() }`), `crates/soap/src/wsdl.rs:76` (`Location::Url` Display = full URL, used for `WsdlInvalid.location` / `Pos.location`).
- **Evidence:** `soap.wsdl` is interpolated before loading, so `http://u:{{pw}}@host/x.wsdl` or `…?apikey={{key}}` puts the secret values into `location`. Every 404, parse error or `the document was not loaded` then carries them in `ErrorInfo.detail` to the UI. Send errors follow a different precedent: they name the template URL instead of resolved values (`send.rs:248` `Template` / `hide_values`), and `stream_connect` drops userinfo from errors (AC-05). History masks `soap.wsdl` (`history_mask.rs:97`), but errors do not.
- **Fix:** Put the URL through the existing console redaction (`console_redact::url` with the fill secrets) before it goes into `SoapWsdlFetchFailed`/`WsdlInvalid.location`. At minimum, strip userinfo with `url[..Position::BeforeUsername] + url[Position::BeforeHost..]` as `http/src/raw.rs` does.

---

## Checked, no finding

- **TLS:** `mqtts`/`wss` use `connect::open` with the request's `EffectiveSettings` (verify, CA, client cert by host), and `Alpn::None` sends no ALPN. The only `danger::` verifiers are in `fixture/mqtt.rs` behind `#[cfg(feature = "fixture")]`. App/CLI enable `fixture` only in `[dev-dependencies]`.
- **Proxy:** `mqtt://` always tunnels (`tunnel = … || Alpn::None`), the resolver sees `http(s)://host:port/`, and `Proxy-Authorization` comes from the proxy settings only.
- **Userinfo/Basic for MQTT:** Both are decoded, pushed to `p.secrets` (history `entry.learn`), stripped from `request.url`, and Auth-origin headers are removed before the WS handshake (`session.rs:501-548`). `stream_connect` origin and `invalid()` drop userinfo. The CONNECT row is a JSON summary with `"password":"***"` and leaves out the will payload. History masks the will payload and saved messages (`history_mask.rs`).
- **Packet size:** `v5::check(…, Some(16 MiB))` / `b4::check(…, 16 MiB)` reject an oversized length from the fixed header before the body is buffered. The write side checks `size() > max` before `write`. The WS path keeps `MAX_MESSAGE_BYTES`/`MAX_FRAME_BYTES`.
- **Topic aliases:** Received aliases are a contracted feature. The map is keyed by `u16` and holds topics of at most 64 KiB, so its memory is proportional to bytes received. An unknown alias gives `mqtt.packet_invalid`.
- **XML:** quick-xml does not expand DTD entities. `normalized_value`/`unescape` fail on custom entities, so there is no billion-laughs expansion. `DocType` events are skipped. Non-UTF-8 input is rejected. `WSDL_MAX_DOCS = 32` and `WSDL_MAX_BYTES = 8 MiB` are enforced in `Loader::add`/`document` and in `soap_get` (decoded `size.body`, same pattern as GraphQL `SCHEMA_MAX_BYTES`). A `SOAPAction` with CR/LF via `&#10;` is refused by `sendrook-http` (`lib.rs:761`).
- **AR-86:** File roots and imports go through `checked(canonical_root)`, and `real_path` resolves symlinks, including dangling ones. `Location::join` keeps any `..` left over, so the path stays outside the root and is refused. A URL WSDL can never yield a `Location::File`, and `file:` imports from a file WSDL stay inside the root.
- **Capabilities/IPC:** Exactly 5 new permissions (`session_publish/subscribe/unsubscribe`, `soap_operations/envelope`). Session commands are scoped by `window.label()` + tab. Topic, filter, QoS and payload are checked in the engine (`topic_name`, `topic_filter`, `qos`).
- **Dependencies:** New lock entries are exactly `fixedbitset`, `flume`, `rumqttc`, `sendrook-soap`. `rumqttc` has `default-features = false`, so there is no rustls/webpki/native-tls through it. There is no new `aws-lc-rs`, `webpki-roots` or `reqwest` (`reqwest` was already in the lock). There are no new `tracing`/`println!` calls in non-test code.
