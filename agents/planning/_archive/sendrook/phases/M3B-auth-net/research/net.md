# M3B research — Network: cookie jar (UC14) + enterprise network (UC42)

Scope: UC14, UC42; rules AR-30/33/40–43/72/80/83/86/101. Research only; anchors are symbol names.
Sources read: `docs/knowledge/modules/{http,engine,app,workspace}.md`, `flows/send-request.md`, `crates/http/src/{lib,connect,tls}.rs`, `crates/engine/src/{send,settings,console_redact}.rs`, `crates/model/src/{settings,user,cookie,vars}.rs`, `crates/http/tests/common/mod.rs`, `SettingsScreen.svelte`, Cargo.lock, registry sources of `hyper-util 0.1.21` and `cookie_store 0.22.1`, crates.io/lib.rs pages for `proxy-watch`, `proxyparser`, `p12-keystore`.

## 1. Current state

### Transport (`sendrook-http`)
- `send(&ResolvedRequest, &SendOptions, CancellationToken)`; `SendOptions { dns_servers, extra_roots: Vec<PathBuf> }` (lib.rs). No other per-process inputs.
- `exchange`: loop per `Hop`. Every hop calls `connect::open(&hop.url, &req.settings, opts)`, so **each hop opens a new connection**. There is no pool (no `reused` flag, so AR-41 is still open). Redirects are followed **inside** http (`redirect_target` + `Hop::follow`). `CROSS_ORIGIN_DROPPED` = authorization, cookie, proxy-authorization, host.
- `request_headers(&hop, host, disabled_auto_headers)` builds the wire list per hop with origins (`HeaderOrigin::auto()` for auto rows). This is where a per-hop jar `Cookie` row would go.
- Proxy: `connect::open` → `via_proxy(proxy: &str, …)`, where the string is `EffectiveSettings.proxy`. Supported: `http://` (absolute-form for plain HTTP, `connect_tunnel` CONNECT for https) and `socks5://` / `socks5h://` via `tokio-socks`. **Not supported:** proxy credentials (it returns the error "proxy credentials are not supported yet"), `https://` proxies (TLS to the proxy), env vars (`HTTP_PROXY`/`NO_PROXY` are not read anywhere), system proxy, PAC, NO_PROXY, and failover lists.
- TLS: `tls::handshake(tcp, host, verify, client_cert: Option<&ClientCert>, extra_roots)` → `config(...)` builds a **new `ClientConfig` per handshake**. It uses the ring provider, `Verifier::new` or `Verifier::new_with_extra_roots(pem_certs(...))` (rustls-platform-verifier 0.7), `AcceptAnyCert` when `verify_tls=false`, and a client cert from PEM only (`pem_certs` + `PrivateKeyDer::from_pem_file`). There is no PKCS#12 and no encrypted keys. The single client cert is presented to **every hop's host**, cross-origin redirects included.
- Errors: `HttpError::Proxy(String)` → `http.proxy`, `Tls` → `http.tls`. Proxy userinfo is stripped from messages (`without_userinfo`).

### Model / settings
- `RequestSettings { timeout_ms, follow_redirects, max_redirects, verify_tls, proxy: Option<String>, client_cert: Option<ClientCert>, spill_bytes, extra }`, with `overlay` and `effective` → `EffectiveSettings` (model/settings.rs). `ClientCert { cert_path, key_path, extra }`. `explain.rs` `SettingsSources.{proxy,client_cert}`.
- `UserSettings` (machine-local `<data_dir>/settings.json`): `defaults: RequestSettings` (the lowest layer), `ca_cert_path: Option<String>` (**one** PEM bundle), `allow_outside_workspace`. Writes go through the CAS `set_user_settings_checked(settings, expected_revision)` → `settings://changed` (engine settings.rs, app `commands/settings.rs` `settings_get`/`settings_set`/`settings_set_level`).
- Cookies: only `sendrook_model::cookie::{CookieInfo, parse_set_cookie}`, used for display (`ResponseView.cookies` in `engine/response.rs`, and examples). **There is no jar.** `console_redact::HEADERS` already masks `cookie`, `set-cookie` and `proxy-authorization`. `examples.rs` strips cookie and set-cookie from saved examples. The curl importer turns `-b` into a `Cookie` header.
- `HeaderOrigin { kind: HeaderOriginKind::{Collection, Folder, Request, Auto}, id, name }` (model/vars.rs).

### Engine wiring
- `Engine::send_one` (send.rs): `resolve(...)` → `console.begin` → `check_files` (unless `allow_outside_workspace`) → `SendOptions { extra_roots: user.ca_cert_path… }` → `sendrook_http::send` on the engine runtime → `template.hide_values(e, &request)`.
- `resolve`: `workspace_cert = layered.client_cert.is_some()`. A cert from the workspace or tree is joined to the root and then checked under the root by `check_files` → `checked` → `EngineError::PathOutside` (`workspace.path_outside`). AR-86 is therefore already enforced for tree-level client certs. A user-level cert (from `user.defaults`) is not checked, which is correct because it is machine-local.
- `SharedOptions { settings_path, transform_worker, transform_deadline, dynamic_values }`: there is **no data dir** for other per-machine stores. The CLI uses `Engine::new()` (settings in memory → no CA, no proxy except the per-request one).

### UI
- `SettingsScreen.svelte`: a `settings-proxy` text field (writes `defaults.proxy`), a `ca_cert_path` file picker, default `client_cert` cert/key paths, and `allow_outside_workspace`. `RequestSettings.svelte`: per-node `proxy` and `client_cert`.
- `ResponseViewer.svelte` shows the response's Set-Cookie list. There is no cookie manager.

### Test harness (`crates/http/tests/common/mod.rs`)
It already provides `http_proxy()` (CONNECT tunnel + absolute-form forwarder, with a `ProxyLog`), `socks5_proxy()`, `tls_acceptor(alpn, client_ca)`, `client_auth()` (an rcgen CA + client cert with ClientAuth EKU, used for mTLS), `route_server`, `redirect`, `capture_server` and `keep_alive_server`. Existing tests: `send_options.rs` `ac08_client_certificate_is_presented` and `ac09_*proxy*`; `tls_info.rs` `ac20d_extra_root_ca_file_verifies_server_cert`; `send_hardening.rs` `proxy_errors_do_not_leak_proxy_credentials`.

## 2. Gaps vs scope

| Need | State |
|---|---|
| UC14 store Set-Cookie automatically (incl. 3xx hops), send by domain/path/secure/expiry | missing (no jar) |
| UC14 view/edit/delete cookies | missing (no store, commands, or UI) |
| AR-33 jar `Cookie` on the sent wire with its origin | missing (`HeaderOriginKind` has no `CookieJar`) |
| UC42 system proxy (macOS SCDynamicStore, Windows Internet Settings, Linux env/GNOME/KDE) | missing |
| UC42 PAC (URL or file), WPAD | missing |
| UC42 NO_PROXY / bypass list | missing |
| Proxy auth (Basic on CONNECT and absolute-form); enterprise proxies need it | explicitly rejected today |
| UC42 custom CA "added to the system store" | **done** for one PEM file (`ca_cert_path` → `new_with_extra_roots`). Gaps: a single file only, the PEM is re-read on every handshake, and the CLI has no way to set it |
| UC42 client cert per host/pattern in Settings | missing (only one layered `client_cert`; no host matching; PEM only; no PKCS#12) |
| Per-hop client-cert and proxy choice (redirect to another host) | missing (decided once per request) |
| CLI: system/env proxy, CA, cookie jar | missing |

## 3. Insertion points

**Cookie jar (UC14)**
1. To apply and store cookies on every hop: `SendOptions` gets `cookies: Option<Arc<CookieJar>>`. `exchange` reads the jar `Cookie` value for `hop.url` before `request_headers` (passing it in as one extra auto-like row with origin `HeaderOrigin::cookie_jar()`). After each `h1::exchange`/`h2::exchange`, the hop's `Set-Cookie` lines are stored against `hop.url`, **before** `redirect_target`, so login 302s keep their cookies. This must be in http, because redirects never leave `exchange` (see Traps in http.md).
2. Model: `HeaderOriginKind::CookieJar` + `HeaderOrigin::cookie_jar()` → UI `originLabel` + i18n en/vi. New DTOs `CookieRow { domain, path, name, value, expires: Option<String /*RFC3339*/>, secure, http_only, same_site, host_only, persistent }` and `CookieSnapshot { revision, cookies }` (specta). Optional `RequestSettings.cookie_jar: Option<bool>` (default on, layered like `verify_tls`) → `overlay` / `effective` / `SettingsSources` / `RequestSettings.svelte` (Postman's "disable cookie jar").
3. Engine: `Engine` (one per workspace root, shared by its windows) holds `cookies: Arc<CookieJar>` plus a revision. It is loaded lazily from `<data_dir>/cookies/<workspace_id>.json` and saved atomically in `blocking` after a send that changed it. `send_one` passes it in `SendOptions`. New methods `cookies_list(filter)`, `cookie_set(row, expected_revision)`, `cookie_delete(domain, path, name, expected_revision)`, `cookies_clear(domain: Option)`, plus an event `CookiesChanged { revision }` (same pattern as `ConsoleChanged`). `SharedOptions` gets `data_dir: Option<PathBuf>`; `None` keeps the jar in memory (CLI, tests).
4. App: `commands/cookie.rs` with `cookie_list`, `cookie_set`, `cookie_delete`, `cookie_clear` (AR-61 naming, thin wrappers), registered in the specta builder and capabilities, then regenerate `bindings.ts`. Emit `cookies://changed` to every window of that workspace.
5. UI: `stores/cookies.ts` (revision CAS, follows `cookies://changed`) and `components/cookies/CookiesDialog.svelte` (list grouped by domain, edit value/expiry/flags, delete one/domain/all, add). Entry points: a "Cookies" link near Send, a palette command `cookies.open`, and a shortcut in `DEFAULTS`. i18n `cookies.ftl` en + vi. `data-testid`s.
6. Preview: `Engine::auto_headers` (`request_auto_headers`) should list the jar `Cookie` row so the editor shows it as auto (AR-42). `export_curl` must **not** embed jar cookies silently; this is UC44's job (warn on export).
7. CLI: an in-memory jar per run, shared across chained dependencies (a login dependency then the target). Optional `--cookie-jar <FILE>` (`SendArgs` + `cli.ftl` en/vi) loads the file before the run and saves it after. Format = cookie_store JSON. Netscape/curl format can be added later.

**System proxy / PAC / NO_PROXY (UC42)**
1. `sendrook-http` new `proxy.rs`: `ProxyRoute = Direct | Http(Url) | Socks5(Url)` (an ordered `Vec` for PAC failover), and `ProxyResolver` (process-wide, `Arc`) with `async fn route(&self, url: &Url) -> Result<Vec<ProxyRoute>, HttpError>`. Its config: `ProxyMode::{Off, Env, System, Manual { url, no_proxy }, Pac { url }}`.
2. `connect::open` changes from `settings.proxy: Option<String>` to: explicit `settings.proxy` (tree layer) wins; otherwise `opts.proxy.route(url)` **per hop**. On a connect failure it tries the next route, so the PAC `PROXY a; PROXY b; DIRECT` semantics hold. `via_proxy` gains Basic proxy auth: `Proxy-Authorization` on CONNECT and on absolute-form requests, from URL userinfo or the keychain (never in errors; `without_userinfo` already exists). A 407 maps to a new code `http.proxy_auth`.
3. An explicit "go direct" at tree level: today `proxy: None` means inherit, so a request cannot opt out of a system proxy. Accept the literal `proxy: direct` (the PAC vocabulary), or change the field to a tagged enum (AR-13). This is a **decision**; see §6.
4. `UserSettings` gets `network: NetworkSettings { proxy_mode, proxy_url (moves from defaults.proxy, or stays), no_proxy: String, pac_url: Option<String>, ca_cert_paths: Vec<String> (replaces ca_cert_path), client_certs: Vec<HostClientCert> }`, with the migration kept in `#[serde(default)]` and `extra`. Engine `send_one` builds `SendOptions { proxy: shared.proxy_resolver(&user.network), extra_roots, client_certs, cookies }`. The resolver is cached in `EngineShared` keyed by the settings `revision`.
5. New error codes `http.pac` (fetch/eval failure) and `http.proxy_auth` → `HttpError` variants + `code()` + `locales/{en,vi}/errors.ftl` + the `i18n_codes` test.
6. UI `SettingsScreen.svelte` → a "Network" section: mode radio (No proxy / System / Manual / PAC URL), manual URL, NO_PROXY textarea, CA list, and a per-host client cert table. A "Test" button → command `network_test_proxy(url)` returns the route for a URL (debug aid; optional).

**Client cert per host (UC42)**
1. Model `HostClientCert { host: String /* "api.corp.com", "*.corp.com", optional ":8443" */, cert_path, key_path: Option<String>, pkcs12: bool or by sniffing, passphrase_key: Option<String> /* keychain ref, AR-80 */ }`.
2. `SendOptions.client_certs: Vec<HostClientCert>`. `tls::handshake` gets the cert for **this hop's host**. Precedence: tree `settings.client_cert` (workspace/collection/folder/request) > first matching host rule > `user.defaults.client_cert`. The pattern matcher is a pure fn (exact host, or `*.` = one-or-more labels suffix; port optional).
3. PKCS#12 → `p12-keystore` → `CertificateDer` chain + `PrivateKeyDer::Pkcs8`. The passphrase comes from the keychain via the M3B secret store (UC12, `keyring`), never from settings.json.
4. AR-86: user-level host certs are machine-local → **no** root check (the same as `user.defaults` today). If host rules are ever allowed in workspace settings, they must go through `check_files` → `checked`.

**CA bundle**: keep `Verifier::new_with_extra_roots`. Allow `Vec` (`ca_cert_paths`), and cache the built `ClientConfig`/verifier per `(verify, client cert, roots)` in the resolver/`EngineShared` instead of re-reading the PEM per handshake. The CLI gets `--cacert <PATH>` (and optionally `--cert/--key`, `--proxy`, `--noproxy`, like curl).

## 4. Recommended design + crates (licences vs `deny.toml` allowlist)

### Cookie jar → `cookie_store = { version = "0.22", default-features = false, features = ["serde_json"] }`
- Licence: MIT OR Apache-2.0 ✔. Dependencies: `cookie 0.18` (already in Cargo.lock), `time`, `url`, `idna`, `serde_json`; all are MIT/Apache.
- It implements RFC 6265: domain/path matching, host-only, Secure, expiry/Max-Age, and replacement. Its API maps 1:1 to our needs: `get_request_values(&url)`, `store_response_cookies(iter, &url)`, `iter_any`, `remove(domain, path, name)`, `insert(cookie, &url)`, `clear`, `save_json`/`load_json` (persistent only), and the `save_incl_expired_and_nonpersistent_json` variants.
- `public_suffix` is off: it needs a bundled PSL (`publicsuffix` + a list file). Without it, `Domain=com` supercookies are accepted. That is acceptable for an API client and is documented as a trap.
- Wrap it as `sendrook_http::CookieJar(std::sync::Mutex<CookieStore>)`, never locked across `.await`. The engine owns persistence and the list/edit API (app/cli never see cookie_store, per AR-03).
- Rejected: **own RFC 6265 impl**: about 1–2k lines of edge cases (date formats, domain/IP rules, path defaults) for no gain. **reqwest `Jar`**: AR-40 bans reqwest, and the jar is opaque (cannot be listed or edited).
- Persistence: `<data_dir>/cookies/<workspace_id>.json` (app data, 0600 on unix), **not** `.sendrook/cookies.json`. Cookies are live session tokens. `.sendrook/` sits inside the repo checkout, so it can be zipped, synced, or `git add -f`'d, which conflicts with the spirit of AR-80/83. Session (non-persistent) cookies live only in memory for the app run, as in browsers. Decision: Postman keeps everything; that option is listed in §6.

### System proxy + PAC
**Recommended: `proxy-watch = { version = "0.3", default-features = false, features = ["resolve", "linux-gnome", "linux-kde", "pac-quickjs", "tokio"] }`, wrapped behind our `ProxyResolver`.**
- Licence: MIT/Apache ✔. Dependencies (crates.io API): `system-configuration ^0.8` (macOS), `windows ^0.62` (Windows), `ipnet`, `url`, `thiserror`; optional `rquickjs ^0.14` (the PAC engine), `configparser` (KDE), `libloading` (GNOME GLib opened at run time, so no build-time C library), `notify`, and `tokio`.
- It covers the full matrix in one dependency: macOS manual/SOCKS/exceptions/PAC/WPAD, Windows ProxyServer/ProxyOverride/AutoConfigURL/WPAD, Linux env/GNOME/KDE, NO_PROXY, a change watcher (`watch_channel`), and `resolve(&config, &url) -> ordered steps`.
- Its PAC engine is `rquickjs` 0.14, the **same engine M5 plans** for scripts (PROJECT.md decision 2026-11-15), so QuickJS is linked only once. Use the bundled engine rather than `pac-native`, so PAC behaves the same on all three OSes and can be tested in CI.
- Risks: the crate is young (0.1.0 Sep 2026, 0.3.1 Oct 2026, about 12.5k downloads/month, single maintainer). Its README says macOS GUI changes, location switches and MDM are "unverified". `read()` can block for seconds on macOS, so call it in `spawn_blocking` or keep a watcher. Mitigation: everything sits behind `sendrook_http::proxy`, so swapping to option B is local.
- PAC fetch: proxy-watch evaluates a PAC **body you supply**. We fetch it ourselves: `http(s)://` via `sendrook_http::send` with `ProxyMode::Off` (DIRECT, verify on), `file://` read directly. It is cached per URL with a TTL (about 10 min) and invalidated when the settings revision or the watcher changes. A fetch or eval failure → `http.pac`, **not** a silent DIRECT (silently going direct bypasses the admin's proxy; proxy-watch's own pitfall note says the same).

**Alternative B (fallback): own `proxy.rs` reader.** It would use `system-configuration 0.7` (already in Cargo.lock) keys `HTTP*/HTTPS*/SOCKS*/ExceptionsList/ExcludeSimpleHostnames/ProxyAutoConfigEnable/ProxyAutoConfigURLString`, `windows-registry 0.6` (in the lock) `HKCU\…\Internet Settings` `ProxyEnable/ProxyServer/ProxyOverride/AutoConfigURL`, and env vars plus a best-effort `gsettings` call on Linux, with PAC through `rquickjs` and our own `pac_utils.js` (`dnsResolve`, `isInNet`, `shExpMatch`, `myIpAddress`, …). NO_PROXY matching could reuse `hyper_util::client::proxy::matcher::Matcher::builder().http().https().all().no().build().intercept(&uri)` (hyper-util is already a dependency; feature `client-proxy`, curl-compatible: domains, IPs, CIDR, `*`). About 500–700 lines plus tests; there are more corners to own (WPAD, KDE, location changes).

**Rejected:**
- `hyper-util` `Matcher::from_system()` (feature `client-proxy-system`): checked in the 0.1.21 source. On macOS it reads only HTTP/HTTPS enable+host+port: **no ExceptionsList, SOCKS, or PAC**. On Windows it reads ProxyServer/ProxyOverride only. On Linux it reads env only.
- `proxyparser` 0.2: MIT, but PAC runs on `boa_engine`, which would be a second JS engine next to M5's rquickjs and is heavy to compile. It shells out to `gsettings`/`kreadconfig`. Only two releases.
- `pacparser`: C, LGPL, banned by `deny.toml`.
- OS-native PAC only (CFNetwork/WinHTTP): there is nothing on Linux, behaviour differs per OS, and CI cannot test it.
- WPAD auto-discovery: include it only if the proxy-watch path is chosen (it is free there); with option B, keep it out of M3B (decision).

### Client cert PKCS#12 → `p12-keystore = "0.4"`
- MIT/Apache ✔, pure Rust (RustCrypto: des/rc2/aes/pbkdf2/hmac), about 970k downloads/month.
- Limits: MD5-based schemes are unsupported and unencrypted stores are rejected; map these to `http.tls` with a clear reason.
- Rejected: `p12` (older and unmaintained); `openssl`/`native-tls` (a second TLS stack; `deny.toml` keeps ring as the single rustls provider).
- Encrypted PEM keys (`ENCRYPTED PRIVATE KEY`) are not supported by `rustls-pki-types`. Option: `pkcs8 = { features = ["encryption", "pem"] }` (MIT/Apache). Otherwise state "unencrypted PEM or PKCS#12".

### Proxy auth
Basic only, through `Proxy-Authorization` on CONNECT and absolute-form. NTLM/Negotiate (Kerberos) is out of M3B: it needs `sspi`/GSSAPI, is a large surface, and is a decision for Main. The password is a keychain entry (UC12 store; key such as `sendrook/app/proxy/<host>`), not settings.json plaintext.

## 5. Testability (AR-101: local servers, no internet)

| Feature | Automated test |
|---|---|
| Jar store/send, path/secure/expiry/host-only | http integration: a `route_server` that sets `Set-Cookie` and asserts the request `Cookie`. Expiry via `Max-Age=0`/past `Expires`. Domain/subdomain rules as **unit tests on `CookieJar` with fake URLs** (no DNS needed) |
| Cookies on redirect hops | `redirect(302)` with `Set-Cookie` → the 2nd hop carries it. A cross-origin redirect does not leak a user `Cookie` but does get jar cookies that match the new host |
| AR-33 origin | `SentRequest.headers` contains `Cookie` with `HeaderOriginKind::CookieJar` (`header_origin` test) |
| Persistence + CAS + events | engine test with a temp `data_dir`: send → file has persistent cookies only → `cookie_delete` with a stale revision → `cookies.stale_revision` |
| Console/log masking | existing `console_redact` covers cookie and set-cookie; add an assert that jar-sent cookie values are masked in `ConsoleEntry` |
| CLI `--cookie-jar` | `crates/cli/tests`: local server, two runs, the file reused |
| Manual proxy + NO_PROXY | existing `http_proxy()`/`socks5_proxy()` + `ProxyLog::connections()`: a host in NO_PROXY → 0 proxy connections |
| PAC | the PAC body served by `route_server` or a `file://` temp file, returning `PROXY 127.0.0.1:<port>; DIRECT` → `ProxyLog` sees the CONNECT. Failover: first proxy port closed → second used. Bad JS → `http.pac`. Unit tests on PAC helpers (`isInNet`, `shExpMatch`) with no network |
| Env mode | inject the env map into the resolver; never `std::env::set_var` in parallel tests |
| System-proxy parsing | (option B) pure parse fns fed with fake dicts/registry values. (proxy-watch) trust upstream; only test our mapping |
| Proxy Basic auth / 407 | extend `http_proxy()` to require `Proxy-Authorization` → 407 → `http.proxy_auth`; credentials never appear in the error (extend `proxy_errors_do_not_leak_proxy_credentials`) |
| mTLS per host | `client_auth()` + `tls_acceptor(alpn, Some(ca))` on two listeners (`localhost` vs `127.0.0.1` as the two "hosts"), rules matching one → presented only there. PKCS#12 fixture: build it in the test with `p12-keystore` writer from the rcgen key/cert (no binary fixture) |
| CA bundle list | the existing `ac20d_*` extended to two PEM files |
| AR-86 | the existing `path_outside` test extended: a workspace-level PKCS#12 path outside the root → `workspace.path_outside` |

**[manual]** (needs a real OS setting, checklist in the phase VERIFY):
- macOS System Settings → Network → Proxies: manual HTTP/HTTPS/SOCKS, bypass list, "Automatic Proxy Configuration" URL, changing it while the app runs (watcher).
- Windows Internet Options proxy + AutoConfigURL.
- GNOME/KDE proxy.
- A real corporate proxy with Basic auth.
- WPAD.
- A real client cert from a smartcard/keychain identity (out of scope, but users will ask).
- The UI Cookies dialog look (screenshot).

## 6. Risks / traps / decisions for Main
1. **The jar must live inside the transport hop loop.** AR-30 draws "cookies from store → send → store Set-Cookie" as engine steps, but redirects are followed inside `exchange`. An engine-only jar misses 3xx Set-Cookie (login flows). The jar is owned by the engine and *injected*; document this in http.md "Traps".
2. **User `Cookie` header vs jar** (decision). RFC 6265 §5.4 forbids two `Cookie` fields on h1. Recommended: when the user set a `Cookie` row (or disabled the jar), the jar row is not added on that hop. The jar still stores Set-Cookie. This mirrors the AR-42 override of auto headers. The Postman alternative merges both into one row, which blurs origin.
3. **"Direct" opt-out**: `RequestSettings.proxy: None` means inherit. A request has no way to bypass a system/PAC proxy without a sentinel (`direct`) or a tagged enum (AR-13). If it becomes an enum, that is a format change, so check `format_version` rules in workspace.md.
4. **A PAC URL must be user-level only.** PAC is JS executed in-process; a PAC URL coming from a shared workspace would run untrusted code (AR-82 trust). Keep `pac_url` in `UserSettings` only. Workspace/tree `proxy` stays a plain URL.
5. **Do not fall back to DIRECT on PAC failure**: it bypasses the corporate proxy silently. Return `http.pac` instead.
6. Client-cert identity leak: today one cert is presented to every redirect hop, including cross-origin ones. With host rules, choose the cert per hop.
7. `ClientConfig` is rebuilt and PEM files are re-read on every handshake. Fine now (no pool), but a PKCS#12 decrypt (PBKDF2) per hop is slow. Cache the parsed identity keyed by path + mtime.
8. `proxy-watch` `read()` can block for seconds on macOS. Never call it on the Tauri main thread or inside the engine session lock; use a watcher or `spawn_blocking` with cache.
9. AR-72/83: never log the `Cookie`/`Set-Cookie`/`Proxy-Authorization` values, PAC URL query strings (they may carry `?key=`), or proxy userinfo. History (M4) and export must exclude the jar. The cookie manager UI shows values (local user), but its IPC payloads must not be logged.
10. Cookie tests: `127.0.0.1` cookies are host-only, and `Domain=` on IP hosts is rejected by RFC rules. `*.localhost` is not resolved by the macOS system resolver, so test subdomain rules at unit level, not over the network.
11. `cookie_store` without a PSL accepts `Domain=co.uk`-style supercookies. This is low risk for an API client; document it.
12. Concurrency: two windows of one workspace share one `Engine` → one jar (good). Two parallel sends race only on the `Mutex` (short critical sections). Save after send with dirty/revision so the file is not rewritten on every request.
13. CLI has no user settings (`Engine::new()` keeps them in memory). Default the CLI to `ProxyMode::Env` (curl-like `HTTP(S)_PROXY`/`NO_PROXY`, for CI) and the app to `System`. Document the difference.
14. `http.md` "no transport observer" trap: injecting the jar via `SendOptions` is the only callback-like thing. Keep it a narrow type (`CookieJar`), not a general hook.

## 7. Bổ sung bản đồ (knowledge-map additions)
- http.md: `exchange` opens a **new connection per hop** (no pool; AR-41 `reused` is not implemented). `connect::open` → `via_proxy` supports http (absolute-form/`connect_tunnel`) and socks5/socks5h only. Proxy userinfo is rejected. There are no env vars, system proxy, PAC or NO_PROXY.
- http.md: `tls::config` is rebuilt per handshake. `extra_roots` → `Verifier::new_with_extra_roots`. The client cert is PEM only (`pem_certs`, `PrivateKeyDer::from_pem_file`) and is presented on every hop, cross-origin included.
- http.md test harness: `common::{http_proxy, socks5_proxy, ProxyLog, tls_acceptor, client_auth, route_server, redirect}` are the building blocks for proxy, mTLS and cookie tests.
- engine.md: `send_one` builds `SendOptions` (only `extra_roots` from `UserSettings.ca_cert_path`). `resolve` sets `workspace_cert`, and `check_files` → `checked` enforces AR-86 for tree-level `client_cert` only (a user-level cert is never checked).
- engine.md: `SharedOptions` has no data dir (only `settings_path`). A per-machine store (cookies) needs a new field.
- model.md: `cookie::{CookieInfo, parse_set_cookie}` is display-only (ResponseView, examples); there is no jar. `HeaderOriginKind` = Collection/Folder/Request/Auto.
- engine.md: `console_redact::HEADERS` already masks cookie, set-cookie and proxy-authorization. `examples.rs` drops cookie and set-cookie from saved examples.
- ui.md: `SettingsScreen.svelte` holds the proxy (`defaults.proxy`), `ca_cert_path` and default `client_cert` fields. `RequestSettings.svelte` has the per-node proxy and client_cert.
- Cargo.lock: `cookie 0.18`, `system-configuration 0.7`, `windows-registry 0.6`, `ipnet`, `time` and `idna` are already transitive dependencies. `hyper-util 0.1.21` has `client::proxy::matcher` (features `client-proxy` / `client-proxy-system`), but its macOS reader ignores exceptions, SOCKS and PAC.
