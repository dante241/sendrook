# sendrook-http

`send(&ResolvedRequest, &SendOptions, CancellationToken) -> Result<Outcome, HttpError>`; `Outcome::{Completed { response, sent }, Cancelled}`. Errors have stable `HttpError::code()` (`http.dns|connect|tls|timeout|io|protocol|body|proxy|pac|proxy_auth|too_many_redirects|invalid_url|invalid_request|read_file`; `HttpError::Auth` carries the `auth.*` code of [auth.md](auth.md) and, in `HttpError::args`, that error's `AuthError::args()` — `reason`, not `message` — so `auth-*` messages render the same as from the engine). `ResolvedRequest.headers` are `ResolvedHeader { name, value, origin }` (inheritance already applied by the engine); `SentRequest.headers` are `SentHeader { name, value, origin }`. Depends on `sendrook-model` and `sendrook-auth` only.

`SendOptions` (derives `Clone`, `Default`; no `PartialEq` since it holds trait objects; `Debug` masks secrets): `dns_servers`, `extra_roots` (CA bundles on top of the platform verifier), `cookies: Option<Arc<CookieJar>>`, `proxy: Option<Arc<dyn ProxyResolver>>`, `client_certs: Vec<ResolvedClientCert { host, cert_path, key_path, passphrase }>`, `default_client_cert`, `auth_cnonce: Option<HopEntropy>`, `auth_clock: Option<HopClock>`. The engine builds it per send (`network::send_options`, [engine.md](engine.md#auth-secrets-oauth2-cookies-network)).

## How it works
1. `send` races cancel (biased first) against `exchange` wrapped in the timeout (`timeout_ms = 0` → none).
2. `validate`: method + header names must be tokens (`is_token`), values without CR/LF/NUL → `http.invalid_request` before connecting.
3. `exchange` loop per hop (`Hop`): `request_url` (params percent-encoded) → `connect::open` (DNS: system resolver, or hickory with `SendOptions.dns_servers`; TCP tries every address; proxy routes from `SendOptions.proxy` tried in order (failover) via `via_proxy`: HTTP absolute-form / `connect_tunnel` for https / SOCKS5, Basic `Proxy-Authorization` when the route URL has credentials; TLS in `tls.rs`) → `h1.rs` own codec (head written byte-exact: user casing/order/duplicates) or `h2.rs` (hyper, when ALPN picks h2) → `redirect_target` + `Hop::follow` (Fetch method rules; cross-origin drops `CROSS_ORIGIN_DROPPED` incl. user `Host`, every header with origin `auth`, and clears the hop's `WireAuth`).
   Per hop, before writing: the jar's `Cookie` (`CookieJar::header_value`, origin `HeaderOrigin::cookie_jar()`) unless the request already has a `Cookie` header; `Hop::authorize` adds wire auth — SigV4 (`sendrook_auth::sigv4::sign` over the rows and URL as they stand, header or query) or Digest (`digest::respond` once a challenge is known). After the response head: `Set-Cookie` values go into the jar (`CookieJar::store`) **before** a redirect is followed; `Hop::digest_retry` answers a Digest 401 once (once more when the new challenge says `stale=true`), recorded in `redirects`. Proxy credentials are added after the origins are zipped, so they never appear in `SentRequest`.
4. `request_headers`: auto `Host`, `User-Agent: sendrook/<ver>`, `Accept`, `Accept-Encoding`, `Content-Type`, `Content-Length` (origin `HeaderOrigin::auto()`) unless the user set the same name or listed it in `disabled_auto_headers`, then the user rows with the origin they came with. The codecs write that list in order (h2 lowercases names), so `exchange` zips the written headers with the origins into `SentRequest.headers`. `auto_headers(&ResolvedRequest)` previews the same auto rows; `Content-Length` has a value when `body::declared_length` knows it without reading files (raw, urlencoded), else `None`.
5. Body: `body::encode` (raw content types, form, own multipart, binary file → `http.read_file`). Response bytes stream into `SpillWriter` (`spill.rs`): RAM up to `spill_bytes`, then a `sendrook-*` temp file. `body::finish` decodes gzip/deflate/br in `spawn_blocking` into a second `SpillWriter`; the file is only kept after the await, and `StopOnDrop` stops decoding on cancel.
6. Timing (µs): dns/connect/tls of the last hop, ttfb from request write to first byte, `total` = whole chain.

## Streams and upgrades (WebSocket, SSE)
- `Alpn` (`H2H1` for `send`, `Http1` for WebSocket handshakes and streamed responses, `H2`) is a parameter of `connect::open` and part of the TLS `ConfigKey`, so each ALPN set gets its own cached rustls config. `wss` is TLS like `https`; resolvers (env, PAC) and the cookie jar see `ws`/`wss` as `http`/`https`.
- Through an HTTP proxy, `https`, `ws` and `wss` always get a `CONNECT` tunnel (an upgrade cannot pass a forwarding proxy); plain `http` keeps the absolute form.
- `connect_upgrade` (`ws.rs`) → `Upgraded`: opens `ws://`/`wss://`, writes the handshake with the crate's own HTTP/1.1 codec (user casing kept; the RFC 6455 headers are always generated, a user row of those names is never sent), checks the 101 (`accept_key` against `Sec-WebSocket-Accept`, a subprotocol that was offered) and returns the io plus the bytes read past the head (`leftover`) for `WebSocketStream::from_partially_read`. No redirects or auth challenges: any other status is `ws.handshake_failed`. `MAX_MESSAGE_BYTES` / `MAX_FRAME_BYTES` = 16 MiB.
- `send_streaming` (`stream.rs`) → `Streamed`: the hops of `send` (redirects, cookies, Digest) up to the final `ResponseHead { status, reason, version, headers }`, then the body handed out chunk by chunk (transfer framing removed) through a bounded channel. HTTP/1.1 only; asks `Accept: text/event-stream`, `Accept-Encoding: identity`. `timeout_ms` bounds the time to the head, not the stream.
- `sse::Parser` (`pub mod sse`): pure incremental WHATWG `text/event-stream` parser (no tokio, proptested) → `SseEvent`; `MAX_EVENT_BYTES` caps a line plus its event's data.
- Codes: `ws.handshake_failed`, `ws.accept_invalid`, `ws.subprotocol_invalid`, `http.cancelled` (a cancelled handshake or stream).

## HTTP/2 connection for gRPC
- `h2_connect(url, settings, opts, cancel)` (`h2.rs`) → `H2Conn { sender, timing, tls_info, origin }`: a bare HTTP/2 connection the caller drives itself (`sendrook-grpc`'s `Channel`). `grpc://` / `http://` use prior knowledge in cleartext; `grpcs://` / `https://` use TLS offering only `h2` (`Alpn::H2`; no `h2` agreed → `HttpError::H2Required`). An HTTP proxy is always asked for a `CONNECT` tunnel. `settings.timeout_ms` bounds the connect only; cancelling drops the attempt with `HttpError::Cancelled`. `timing` holds `dns`, `connect` and `tls`; `origin` is the base the request URIs are built from. Dropping `sender` closes the connection.

## Cookies, proxy, TLS
- `CookieJar` (`cookies.rs`): `cookie_store` (no public suffix list) behind a mutex + a `version()` counter bumped by every change; `new`, `from_json`/`to_json` (the cookie_store JSON, also used by CLI `--cookie-jar`), `header_value(url)`, `store(url, set_cookies)`, `list() -> Vec<CookieRow>`, `insert(CookieRow)`, `remove(domain, path, name)`, `clear(domain?)`. `Secure` cookies are sent over `https` only — loopback included, unlike browsers. Persistence is the engine's (`cookies.rs` there).
- `ProxyResolver` trait (`proxy.rs`): `route(url) -> Vec<ProxyRoute>` (`Direct | Http(url) | Socks5(url)`, `Debug` masks userinfo). `resolver(ProxyConfig { mode: ProxyMode, proxy_url, proxy_password, no_proxy, pac_url, env })` picks one: `off` → direct; `env` → `EnvProxyResolver` (`HTTP_PROXY`/`HTTPS_PROXY`/`ALL_PROXY`/`NO_PROXY`, lower case too; `ProxyConfig.env` injects the map in tests); `system` → `SystemProxyResolver` (`proxy-watch`, OS store read on the blocking pool, its PAC too; unreadable → env rules); `manual` / `pac` → settings resolver. PAC (`pac_routes`): QuickJS via `proxy-watch`, `PAC_EVAL_TIMEOUT` (2 s) per evaluation, fetch timeout `PAC_FETCH_TIMEOUT_MS` (10 s), script cached per URL for `PAC_CACHE_TTL` (10 min, `PacCache`); failures → `http.pac`, never a silent DIRECT. `no_proxy_matches(list, host, port)` (`*`, domain incl. subdomains, IP/CIDR, `host:port`) and `host_matches(pattern, host, port)` (client-cert rules) are public.
- TLS (`tls.rs`): `handshake` picks the client identity per hop: the request's tree `settings.client_cert`, else the first `SendOptions.client_certs` rule whose `host_matches`, else `default_client_cert`. `.p12`/`.pfx` = PKCS#12 (`pkcs12`, `p12-keystore`, passphrase from the rule), else PEM. Several CA bundles (`extra_roots`) add to the platform verifier. The rustls config is cached by `ConfigKey` (verify flag, CA and cert files with their mtimes via `stamp`, passphrase), so an edited file is picked up without restart.

## Want to change X → touch
| Want | Change |
|---|---|
| New auto header | `request_headers` |
| New proxy scheme | `connect::open` / `via_proxy` |
| New proxy source | `ProxyMode` (model) → `resolver` → a `ProxyResolver` impl |
| New wire auth | `WireAuth` variant (model) → `Hop::authorize` (+ retry rule like `digest_retry`) → pure scheme in `sendrook-auth` |
| New content coding | `body::finish` decoder match |
| New TLS option | `tls.rs` config builder (ring provider only) |
| New ALPN set | `Alpn` variant → `tls.rs` protocol list (already in `ConfigKey`) |
| Another upgrade protocol over HTTP/1.1 | follow `connect_upgrade`: `connect::open` with `Alpn::Http1` → own codec head → keep `leftover` |
| Another streamed body (e.g. MCP HTTP) | `send_streaming` + a pure parser like `sse::Parser` |

## Traps
- `ResponseBody::File` is owned by the caller: delete it after use (CLI uses a drop guard).
- h2 response headers come grouped by name (hyper), not true wire order.
- hyper cannot send user header casing — that's why HTTP/1.1 is hand-written; don't route h1 through hyper.
- Body buffering in `SpillWriter`, the fixed `[h2, http/1.1]` ALPN and TLS for `https` only hold for `send`; `send_streaming` and `connect_upgrade` stream, offer `http/1.1` only and accept `wss`.
- Dropping `Upgraded.leftover` loses the server's first frame when it arrives with the 101.
- There is no transport observer/hook: the request console sees only what `send` returns (`Outcome::Completed { response, sent }`, or the error/cancel). A send that fails mid-exchange has no `SentRequest` in the console. Adding wire-level events means changing `send`'s signature for every caller.
- Header provenance is decided before the transport and carried through it; never re-derive an origin from a header name after sending (a redirect may drop rows, two levels may send the same name).
- Redirects never leave `exchange`, so anything per hop (cookies, SigV4, Digest, client cert) must live inside the hop loop, not in the engine.
- A new connection is opened per hop (no pool). `proxy-watch` reads can block seconds on macOS: keep them on the blocking pool. Never `std::env::set_var` in tests: inject `ProxyConfig.env`.
- `127.0.0.1` cookies are host-only, and `*.localhost` does not resolve on macOS: domain rules are unit-tested, not end-to-end.
- OAuth1 signatures are computed once by the engine for the first URL (no wire auth): a same-origin redirect sends a stale signature, like curl.
- Form bodies (`body::form_encode`) encode a space as `%20`, not `+`, so the wire body equals the cURL export's `--data-raw` payload; both decode the same. Keep `declared_length` and `encode` on that one helper. Its byte set (ASCII alphanumerics and `*-._` kept, the rest `%XX`) is shared with `sendrook_import::export::lit::form_encode`, which every snippet uses: change both together.

## Verify
`cargo test -p sendrook-http` — local servers only (raw capture, keep-alive, TLS via rcgen, HTTP/SOCKS5 proxies; `--test header_origin --test auto_headers --test wire_auth --test cookie_jar --test proxy --test client_certs --test send_options`; streams and upgrades: `--test send_stream --test send_transport` (module `send_transport/ws_connect`), SSE parser unit tests in `src/sse/tests.rs`; helpers in `tests/common`).
