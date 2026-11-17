# sendrook-http

`send(&ResolvedRequest, &SendOptions, CancellationToken) -> Result<Outcome, HttpError>`; `Outcome::{Completed { response, sent }, Cancelled}`. Errors have stable `HttpError::code()` (`http.dns|connect|tls|timeout|io|protocol|body|proxy|too_many_redirects|invalid_url|invalid_request|read_file`). `ResolvedRequest.headers` are `ResolvedHeader { name, value, origin }` (inheritance already applied by the engine); `SentRequest.headers` are `SentHeader { name, value, origin }`.

## How it works
1. `send` races cancel (biased first) against `exchange` wrapped in the timeout (`timeout_ms = 0` → none).
2. `validate`: method + header names must be tokens (`is_token`), values without CR/LF/NUL → `http.invalid_request` before connecting.
3. `exchange` loop per hop (`Hop`): `request_url` (params percent-encoded) → `connect::open` (DNS: system resolver, or hickory with `SendOptions.dns_servers`; TCP tries every address; proxy via `via_proxy`: HTTP absolute-form / `connect_tunnel` for https / SOCKS5; TLS in `tls.rs`) → `h1.rs` own codec (head written byte-exact: user casing/order/duplicates) or `h2.rs` (hyper, when ALPN picks h2) → `redirect_target` + `Hop::follow` (Fetch method rules; cross-origin drops `CROSS_ORIGIN_DROPPED` incl. user `Host`).
4. `request_headers`: auto `Host`, `User-Agent: sendrook/<ver>`, `Accept`, `Accept-Encoding`, `Content-Type`, `Content-Length` (origin `HeaderOrigin::auto()`) unless the user set the same name or listed it in `disabled_auto_headers`, then the user rows with the origin they came with. The codecs write that list in order (h2 lowercases names), so `exchange` zips the written headers with the origins into `SentRequest.headers`. `auto_headers(&ResolvedRequest)` previews the same auto rows; `Content-Length` has a value when `body::declared_length` knows it without reading files (raw, urlencoded), else `None`.
5. Body: `body::encode` (raw content types, form, own multipart, binary file → `http.read_file`). Response bytes stream into `SpillWriter` (`spill.rs`): RAM up to `spill_bytes`, then a `sendrook-*` temp file. `body::finish` decodes gzip/deflate/br in `spawn_blocking` into a second `SpillWriter`; the file is only kept after the await, and `StopOnDrop` stops decoding on cancel.
6. Timing (µs): dns/connect/tls of the last hop, ttfb from request write to first byte, `total` = whole chain.

## Want to change X → touch
| Want | Change |
|---|---|
| New auto header | `request_headers` |
| New proxy scheme | `connect::open` / `via_proxy` |
| New content coding | `body::finish` decoder match |
| New TLS option | `tls.rs` config builder (ring provider only) |

## Traps
- `ResponseBody::File` is owned by the caller: delete it after use (CLI uses a drop guard).
- h2 response headers come grouped by name (hyper), not true wire order.
- hyper cannot send user header casing — that's why HTTP/1.1 is hand-written; don't route h1 through hyper.
- There is no transport observer/hook: the request console sees only what `send` returns (`Outcome::Completed { response, sent }`, or the error/cancel). A send that fails mid-exchange has no `SentRequest` in the console. Adding wire-level events means changing `send`'s signature for every caller.
- Header provenance is decided before the transport and carried through it; never re-derive an origin from a header name after sending (a redirect may drop rows, two levels may send the same name).

## Verify
`cargo test -p sendrook-http` — local servers only (raw capture, keep-alive, TLS via rcgen, HTTP/SOCKS5 proxies; `--test header_origin --test auto_headers`).
