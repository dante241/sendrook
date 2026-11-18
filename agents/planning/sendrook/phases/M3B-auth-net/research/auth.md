# Research — M3B auth (UC13 + UC43, AR-11/30/33)

Scope: request auth schemes, inheritance, where auth goes in the send pipeline, signing crates, OAuth2 flows, UI.
Secret storage itself (keychain / age fallback, AR-80) and leak warnings (UC44) are researched in separate reports; this one only says what auth needs from them.

## 1. Current state

### Model (`crates/model/src/lib.rs`)
- `Auth` exists: `#[serde(tag = "type", rename_all = "snake_case")] enum Auth { #[default] Inherit, None }` + `Auth::is_inherit`. Tagged enum (AR-13), and `Inherit` is the default (AR-11).
- `Collection.auth`, `Folder.auth`, `Request.auth` are all `#[serde(default, skip_serializing_if = "Auth::is_inherit")]`, so today's YAML stores nothing for `inherit` and `auth: { type: none }` for `None`. `docs/knowledge/modules/model.md` says "auth fields are not interpolated".
- `HeaderOriginKind { Collection, Folder, Request, Auto }` (`crates/model/src/vars.rs`). `HeaderOrigin { kind, id?, name? }` goes from `merge_headers` to `ResolvedHeader` to `SentHeader`. There is **no auth origin**.
- `TemplateField` = `Url | Param | Header | Body | Form | Multipart | BinaryPath`. No auth field.
- `RequestEdit` (`crates/model/src/edit.rs`) has no `Auth` variant, so a draft cannot change auth. `ItemConfig { id, variables, headers, revision }` has no auth.
- `ResolvedRequest { method, url, params, headers: Vec<ResolvedHeader>, disabled_auto_headers, body: ResolvedBody, settings }` (`crates/model/src/resolved.rs`). No auth field.
- `CURRENT_FORMAT_VERSION = 3`, `CREATE_FORMAT_VERSION = 1`.

### Workspace (`crates/workspace/src/lib.rs`)
- `auth` is copied through the meta files of nodes, collections and folders (the `auth: c.auth.clone()` / `auth: n.auth` sites).
- Lazy version bump: `save` computes `format_version = ws.format_version.max(index.3)`, then bumps to `EXAMPLE_FORMAT_VERSION` (2) when examples exist and to `VARS_FORMAT_VERSION` (3) when `uses_vars(ws)`. A newer file than `CURRENT_FORMAT_VERSION` opens read-only (`workspace.read_only`). A new auth type should copy this pattern: add `AUTH_FORMAT_VERSION = 4` + `uses_auth(ws)`.

### Engine (`crates/engine/src`)
- `send.rs`: `Engine::run` plans the chain (`chain::plan`), sends the dependencies, then `send_one`. Inside `send_one`, under the session lock, `resolve(&s, id, …)` → `Resolved { request, warnings, workspace_cert, name, secrets, template }`. Then **`console.begin(…, &secrets)`** → `check_files` (blocking pool, AR-86) → `SendOptions { extra_roots }` → `sendrook_http::send` spawned on the engine runtime → `template.hide_values` → `console.finish` → `ChainCache` insert.
- `resolve` (private, sync) calls `vars::interpolate` (ancestry, `scopes`, `request_headers` → `merge_headers`, `sendrook_template::resolve`, strict, secrets = `.env`/`process.env` values + prompt answers). It then layers settings (`inherited.overlay`, user defaults, client cert joined to root), builds `ResolvedBody` and fills path params.
- `headers.rs`: `merge_headers(ancestors: &[(HeaderOrigin, &[KeyValue])], request_origin, request) -> MergedHeaders { headers, origins, inherited }`. The ancestor walk lives in `vars.rs` (`ancestry(ws, id)` → `Ancestry { collection, folders… }`, `request_headers`, `origin(kind, id, name)`). `Engine::inherited_headers(id)` serves the editor's inherited-headers list.
- `preview` (used by `auto_headers` and `export_curl`) uses the same `interpolate`, with no dynamic values and no chained sends.
- `console_redact.rs`: `HEADERS` (authorization, proxy-authorization, cookie, set-cookie, x-api-key, api-key) and `QUERY` (token, access_token, refresh_token, api_key, apikey, password, …) are masked. Values in `Secrets` are masked anywhere.
- `examples.rs` `SENSITIVE` headers are stripped from saved examples.
- `SharedOptions.dynamic_values: Option<DynamicSource>` (`Arc<dyn Fn(DynamicVar) -> String>`) is the existing test-injection pattern for non-deterministic values.

### HTTP (`crates/http/src/lib.rs`)
- `send(&ResolvedRequest, &SendOptions, CancellationToken) -> Result<Outcome, HttpError>`. `SendOptions { dns_servers, extra_roots }` derives `Default, PartialEq, Eq`.
- `exchange`: `validate` → `Hop { method, url: request_url(req) (params encoded), headers, body: body::encode(&req.body).await? }` → loop: `connect::open` (**a new connection every hop; no pool**) → `request_headers` (auto rows plus user rows with their origins) → `h1::exchange`/`h2::exchange` → `redirect_target` + `Hop::follow`. `CROSS_ORIGIN_DROPPED = ["authorization","cookie","proxy-authorization","host"]`.
- The body is fully encoded into memory **inside** `exchange`. The multipart boundary is random and a binary file is read here. So the exact body bytes exist only inside http.
- **No hook for 401.** The loop only continues for redirects. `SentRequest` records the last hop only. `Response.redirects: Vec<Redirect { url, status }>` lists the earlier hops.

### Template (`crates/template/src/lib.rs`)
- `Ctx::request(&mut Request)` walks url, params, headers and body. `resolve`, `analyze` and `references` all go through it. Auth is **not walked**.

### Import (`crates/import/src/curl.rs`)
- `-u/--user` becomes an `Authorization: Basic …` **header**, not `Auth::Basic`. `Auth::Inherit` is set on imported requests.

### App + UI
- Commands: `request_inherited_headers`, `request_auto_headers` (`commands/request.rs`), `item_config_get/set` (`commands/item.rs`), `app_open_link` (`commands/app.rs`, `tauri_plugin_opener::open_url`, http/https only). `tauri-plugin-opener` is a dependency, and the `open` 5.4.5 crate (MIT) is already in `Cargo.lock` through it.
- `app/ui/src/lib/components/editor/request-tabs.ts`: `RequestTab = 'params'|'headers'|'body'|'settings'|'docs'|'examples'`, `REQUEST_TABS` order. `RequestEditor.svelte` has a panel branch per tab (`{:else if tab === 'headers'}` …).
- `config/ItemConfigDialog.svelte`: `Segmented` with `variables | headers`; one `item_config_set { id, variables, headers, expectedRevision }`.
- `sent/origin.ts` `originLabel(origin)` is used by `SentPanel.svelte` and `InheritedHeaders.svelte`.

### Deps / licences
- Present: `ring 0.17.14` (rustls provider; HMAC SHA1-legacy/256/384/512, SHA-1/256/384/512/512_256 digests, RSA PKCS#1 v1.5 + PSS signing SHA-256/384/512, ECDSA P-256/P-384, Ed25519, `SystemRandom`), `sha2 0.10.9`, `digest`, `base64 0.22` (workspace), `serde_json`, `url`, `rustls-pki-types` (PEM → `PrivateKeyDer`), `open 5.4.5`.
- Absent: `hmac`, `sha1`, `md-5`, `rsa`, `p256`, `jsonwebtoken`, `aws-sigv4`, `oauth2`, `keyring`.
- `deny.toml` allows MIT/Apache-2.0/ISC/BSD/Unicode-3.0/Zlib/MPL-2.0/CC0/CDLA and bans `aws-lc-rs` ("single rustls crypto provider: ring").

### Rules
- `crates/engine/tests/layering.rs` `allowed()` matrix: every workspace crate must be listed ("crate not in the layering matrix"). `FORBIDDEN_IN_PURE` covers tokio for model/import/i18n/template.
- ARCHITECTURE §1 diagram already plans `AUTH[sendrook-auth<br/>OAuth2 flows]` as **infra** with `AUTH --> HTTP` and `ENG --> AUTH`.

## 2. Gaps vs scope
| Need | Gap |
|---|---|
| UC13 schemes Basic/Bearer/ApiKey/Digest/OAuth2 | `Auth` has only `Inherit`/`None`; no fields, no UI, no apply step |
| AR-11 inherit | No effective-auth walk. Collection `Inherit` must mean `None`. The editor has no "inherited from X" view |
| Auth interpolation | `Ctx::request` skips auth, there is no `TemplateField::Auth`, and model.md says it is not interpolated |
| AR-30 "auth (refresh if expired)" | No step between interpolate and transport. The step needs async IO (token fetch), but `resolve` runs sync under the session lock |
| AR-33 wire shows auth headers | Fine for static headers (they become `ResolvedHeader`s). For Digest only the final hop is in `SentRequest`, and there is no auth origin kind |
| Digest | http cannot retry on 401; there is no challenge parser |
| SigV4 / OAuth1 body hash / Digest auth-int | They need the exact encoded body and final URL, which only `exchange` has |
| OAuth2 | No token request builder, no cache, no refresh, no loopback listener, no device poll, no commands/events, no CLI behaviour |
| UC43 JWT / SigV4 / OAuth1 | No signers; no injectable clock or nonce |
| Console / secrets | Custom API-key header names (e.g. `X-Token`) are not in `HEADERS`, so their values must go into `Secrets`. Token requests have no console entry |
| Drafts / config | No `RequestEdit::Auth`, `ItemConfig.auth` or `item_config_set` auth param |
| Format | Old builds would fail to parse `type: basic`. Needs a lazy bump to v4 |

## 3. Insertion points
- **Model types**: `Auth` variants + per-scheme structs (each with `extra: Extra`, AR-12) in `crates/model/src/lib.rs` (or a new `auth.rs` re-exported) → `HeaderOriginKind::Auth` (origin `id`/`name` = the item that owns the effective auth) → `TemplateField::Auth { key: String }` → `RequestEdit::Auth(Auth)` + `Request::apply` → `ItemConfig.auth` → regen specta bindings (AR-60).
- **Format**: `crates/workspace/src/lib.rs` → `AUTH_FORMAT_VERSION = 4`, `uses_auth(ws)` (any `Auth` other than `Inherit`/`None` anywhere) next to `uses_vars` in `save` → `CURRENT_FORMAT_VERSION = 4` in model → round-trip + proptest (AR-102) with the new variants.
- **Interpolate auth**: `sendrook-template` `Ctx::request` → walk `request.auth` fields with `TemplateField::Auth { key }`. Then in `vars::interpolate`, before `resolve`, set `request.auth = effective_auth(&anc, &request)`, so inherited auth is resolved with the **request's** scopes (Postman semantics) and `references` sees `{{secret}}` / prompt / `process.env` tokens in auth.
- **Effective auth (AR-11)**: new `fn effective_auth(anc: &Ancestry, req: &Request) -> (Auth, HeaderOrigin)` in a new `crates/engine/src/auth.rs`, next to `request_headers` (same `Ancestry`, same `origin()` helper). Walk request → folders inner→outer → collection; the first non-`Inherit` wins; all `Inherit` → `None`. Expose `Engine::inherited_auth(id) -> InheritedAuth { auth_type, origin }` for the editor, beside `inherited_headers`.
- **Apply auth in the send (AR-30)**: `resolve` returns `Resolved.auth: (Auth, HeaderOrigin)`, already interpolated. In `send_one`, after the session lock is released and **before `console.begin`**, call `async fn apply_auth(&self, &mut ResolvedRequest, auth, origin, ctx, cancel) -> Result<AuthSecrets, EngineError>`. It:
  1. Adds the static schemes: Basic, Bearer, ApiKey header or query param, JWT (signed now), OAuth2 (cached, refreshed or fetched token), OAuth1 (signed from `ResolvedRequest.params` + form fields).
  2. Sets `ResolvedRequest.auth = WireAuth::{Digest, AwsSigV4}` for the schemes http must finish per hop.
  3. Pushes every produced value (token, header value, password) into `secrets`, so `console.begin` masks it.
  4. Appends the header names to `Template.headers`, so `hide_values` still matches positions.

  Then come cookies (cookies scout) and `check_files` (AR-86 also covers the JWT key file path).
- **Wire auth in http**: `ResolvedRequest.auth: WireAuth` (model, default `None`). In `exchange`, after `body::encode` and per hop before `request_headers`:
  - `AwsSigV4` → `sendrook_auth::sigv4::sign(&canonical_request_from(&hop), creds, now)` adds `X-Amz-Date`, `X-Amz-Security-Token?`, `X-Amz-Content-Sha256?` and `Authorization` with `HeaderOriginKind::Auth`.
  - `Digest` → after `ex.status == 401` with a `WWW-Authenticate: Digest` challenge and no retry yet on this hop: `sendrook_auth::digest::respond(challenge, user, pass, method, uri, body, cnonce, nc)` → push `Authorization` → record `Redirect { url, status: 401 }` (or a new `auth_retries` field) → `continue`. At most 1 retry per hop. Later same-origin hops reuse the challenge with `nc+1`.
  - A cross-origin hop clears `WireAuth`, matching `CROSS_ORIGIN_DROPPED`.
- **OAuth2 token fetch**: `crates/engine/src/auth.rs` builds the token request as a `ResolvedRequest` (POST form, `Accept: application/json`). It uses the **same effective settings** as the main request (proxy, TLS verify, CA, client cert, timeout) and goes through `sendrook_http::send` on the engine runtime with the caller's cancel child token. It gets its own console entry (origin = the request, redacted with client_secret/code/refresh_token/access_token in `Secrets`). The response is parsed by `sendrook_auth::oauth2::parse_token_response`. Cache: `Session.tokens` (in memory) plus the secret store (below).
- **Interactive flows**: new engine methods:
  - `oauth2_authorize(owner_id, ctx, cancel) -> AuthorizeStart { flow_id, url | device { user_code, verification_uri(_complete), expires_in } }`
  - `oauth2_wait(flow_id) -> TokenInfo`
  - `oauth2_cancel(flow_id)`
  - `oauth2_token_info(owner_id)` (expiry, scope, has_refresh; never the raw value unless the user asks to reveal it)
  - `oauth2_token_clear(owner_id)`

  Tauri commands follow AR-61: `auth_oauth2_authorize`, `auth_oauth2_wait`, `auth_oauth2_cancel`, `auth_oauth2_token_get`, `auth_oauth2_token_clear`. The app opens the URL through the existing `tauri_plugin_opener::open_url` path. Device code polling progress is an event targeted at the window, `auth://<flow_id>`.
- **Preview**: `preview` → `export_curl` adds static auth headers (OAuth2 only when a token is cached; never fetch). Digest → `--digest -u user:pass`; SigV4 → `--aws-sigv4 "aws:amz:<region>:<service>" -u key:secret`. `auto_headers` can show a masked "Authorization (auth)" preview row.
- **Errors/codes**: `EngineError::Auth*` with stable codes (`auth.oauth2_login_required`, `auth.oauth2_token_failed{status,error}`, `auth.oauth2_state_mismatch`, `auth.oauth2_timeout`, `auth.digest_challenge_invalid`, `auth.jwt_key_invalid`, `auth.jwt_claims_invalid`, `auth.sigv4_invalid`, `auth.flow_unknown`) → `ERROR_CODES` + `errors.ftl` en + vi (AR-120..123). An HTTP error from a token request is wrapped so it names the token URL as written (reuse `Template::hide_values`).
- **UI**:
  - `request-tabs.ts`: add `'auth'` after `'params'` (Postman order: Params, Authorization, Headers, Body, …) → `RequestEditor.svelte` `{:else if tab === 'auth'}` → new `components/auth/AuthEditor.svelte`, shared by the request editor and the item config dialog. It has a type select (`Inherit auth from parent` first; for a collection the list starts at `No Auth`) and a per-type form (TemplateOverlay on inputs, password-masked fields).
  - Inherit view: "Using <Type> from <Folder/Collection name>" via `request_inherited_auth`, with a link that opens that container's config.
  - OAuth2 section: "Get new access token", token status/expiry, "Clear token", auto-refresh. Device code shows a dialog with the code + an open-link button.
  - `ItemConfigDialog.svelte`: `Section = 'variables'|'headers'|'auth'` + `item_config_set { …, auth }`.
  - `sent/origin.ts` `originLabel`: kind `auth` → "Auth · <name>".
  - Keys go in `config.ftl` / new `auth.ftl` en + vi; tests use `requestTab('auth')`.
- **CLI**: no new flag is needed for non-interactive schemes. If auth code / device has no valid or refreshable cached token → `error[auth.oauth2_login_required]`, exit 1, nothing sent. Client credentials and password are fetched automatically. Optional later command: `sendrook auth login <request|folder>` (device code prints the user code; auth code opens via the `open` crate plus loopback).

## 4. Recommended design + crates

### Crate layout: new `crates/auth` = `sendrook-auth`, **pure** (no IO, no tokio, no clock, no RNG calls)
- Depends on: `sendrook-model`, `ring` (computation only), `md-5`, `base64`, `serde_json`, `url`.
- Modules:
  - `basic` (b64)
  - `digest` (challenge parse incl. multiple challenges + quoted-string; MD5, MD5-sess, SHA-256, SHA-256-sess, SHA-512-256; qop auth/auth-int; userhash optional)
  - `sigv4` (canonical request/string-to-sign/signing key; headers + query presign; S3 single-encode vs double-encode; `UNSIGNED-PAYLOAD` opt)
  - `jwt` (HS256/384/512 via `ring::hmac`; RS256/384/512 + PS256/384/512 via `ring::signature::RsaKeyPair`; ES256/384 via `EcdsaKeyPair`; EdDSA; PEM via `rustls-pki-types`)
  - `oauth1` (base string RFC 5849 §3.4.1, HMAC-SHA1/SHA256/SHA512, PLAINTEXT, RSA-SHA256/512; header / query / body placement; body_hash opt)
  - `oauth2` (sans-IO: `token_request(grant, cfg) -> FormRequest`, `authorize_url(cfg, state, pkce)`, `pkce::challenge(verifier)` S256, `parse_token_response`, `parse_device_response`, `poll_outcome` (pending / slow_down +5 s / denied / expired), `parse_callback(query, expected_state)`)
- Time, nonce, cnonce, PKCE verifier and state are **parameters**. The engine supplies them from a CSPRNG (`ring::rand::SystemRandom`; **not** `fastrand`) and `SystemTime`. Tests use an injectable `SharedOptions.auth_entropy`/clock (same pattern as `dynamic_values`).
- Layering matrix: `sendrook-auth: {model}`, `sendrook-http: {model, auth}`, engine adds `auth`. Add `("sendrook-auth","tokio")` to `FORBIDDEN_IN_PURE`, plus a check that auth does not reach `sendrook-http`.
- The OAuth2 **IO** (token POST, loopback listener, device polling, cache) lives in the engine (`auth.rs`, `oauth2.rs`). The engine already owns tokio, http and the session; a minimal loopback server with `tokio::net::TcpListener` + manual request-line parse needs no new dependency.
- This deviates from the diagram's "sendrook-auth (infra, OAuth2 flows), AUTH→HTTP". The deviation is downward-only (AR-01 holds), but record it as a Key Decision in PROJECT.md (user) and update the §1 diagram.
- Why pure + http→auth rather than auth→http:
  - SigV4 and Digest must run **inside** the http hop loop (exact body bytes, random multipart boundary, 401 retry, per-redirect re-sign), so http must call the signers.
  - If auth depended on http, http could not call it without a cycle, and the remaining option is a trait object in `SendOptions`, which breaks its derived `Eq`/`PartialEq`/`Default` and hides behaviour behind dynamic dispatch.
  - A pure crate is unit-testable with RFC/AWS vectors exactly like `sendrook-template`.

### Model shape (AR-13 tags, `extra` on every struct)
```text
Auth = inherit | none
     | basic { username, password }
     | bearer { token, prefix? = "Bearer" }
     | api_key { key, value, add_to: header|query }
     | digest { username, password, algorithm?, qop? }                    // realm/nonce come from the challenge
     | oauth2 { grant: client_credentials|authorization_code|device_code|password,
                token_url, auth_url?, device_url?, client_id, client_secret?, scope?, audience?, resource?,
                username?, password?, pkce: bool (default true for auth code), callback_url?,
                client_auth: basic|body, token_prefix? = "Bearer", add_to: header|query, auto_refresh: bool, extra_params: [KeyValue] }
     | aws_sigv4 { access_key, secret_key, session_token?, region, service, add_to: header|query }
     | jwt { algorithm, secret?, secret_base64?, private_key? | key_path?, header_json?, payload_json, add_to: header|query, prefix?, query_key? }
     | oauth1 { signature_method, consumer_key, consumer_secret?, token?, token_secret?, private_key?/key_path?,
                callback?, verifier?, realm?, version?, add_to: header|query|body, include_body_hash?, encode_signature? }
```
- Fields are strings (templates allowed). Secrets should be written as `{{var}}` pointing at secret vars (UC12/UC44).
- The refresh-token "grant" is not a separate type: it runs automatically when an access token expires and a refresh token is cached.
- `WireAuth` (model, `ResolvedRequest.auth`) = `None | Digest { username, password, algorithm?, qop? } | AwsSigV4 { creds, region, service, add_to, session_token? }`. It holds interpolated values; it is never serialized and never in IPC.

### Token cache
- Key: `(owner_item_id, environment id | none)` + `config_fingerprint` = SHA-256 of (grant, token_url, client_id, scope, audience) after interpolation. Changing the client or environment then never reuses a foreign token.
- In memory: `Session.tokens`. Persisted: the secret store from the secrets report, key `sendrook/<workspace_id>/oauth2/<owner_id>/<env_id|none>`, value JSON `{access_token, refresh_token?, token_type, scope?, expires_at?, fingerprint}`. With no keychain → the AR-80 age file in `.sendrook/`.
- Never in YAML, `local.yaml`, the console or logs (AR-72).
- Refresh when `expires_at - 60 s < now`. `invalid_grant` on refresh:
  - client_credentials/password: refetch silently.
  - auth_code/device: `auth.oauth2_login_required`.
  - Token with no `expires_in`: treat as valid until a 401? Do **not** auto-retry on 401 (hidden replays); just keep it.

### Interactive auth code (RFC 8252 §7.3 + RFC 7636)
- System browser via opener, loopback `http://127.0.0.1:<port>/callback`. Port: from `callback_url` if it is loopback, else ephemeral port 0.
- Required: `state` check (CSPRNG 128-bit), PKCE S256, 5 min timeout + cancel, single-shot listener bound to 127.0.0.1 only (AR-132 spirit), success/failure page text from Fluent.
- A non-loopback callback URL (e.g. an https URL registered at the provider) is unsupported in v1 → `auth.oauth2_callback_unsupported`.
- Alternative rejected for v1: an embedded Tauri webview intercepting navigation to any redirect URI. It supports arbitrary callbacks like Postman's, but Google blocks embedded user agents, it needs extra capabilities (AR-84) and RFC 8252 advises against it.

### Crates
| Use | Pick | Licence | Rejected alternative + why |
|---|---|---|---|
| HMAC/SHA/RSA/ECDSA/Ed25519 | `ring` 0.17 (already present) | Apache-2.0 AND ISC — passes the allowlist (already in tree) | RustCrypto `hmac`/`rsa`/`p256`: more deps; `rsa` has the open Marvin timing advisory RUSTSEC-2023-0071 |
| MD5 (Digest) | `md-5` 0.10 (RustCrypto) | MIT OR Apache-2.0 | ring has no MD5; hand-rolling MD5 is pointless |
| SHA-512/256 | `ring::digest::SHA512_256` (or `sha2::Sha512_256`, already present) | — | — |
| JWT | hand-rolled on ring + base64 + serde_json (~150 lines) | — | `jsonwebtoken` 10 needs a crypto backend feature: `aws_lc_rs` (**banned** in deny.toml) or `rust_crypto` (pulls rsa/p256/p384/ed25519-dalek). v9 uses ring but is superseded |
| AWS SigV4 | hand-rolled (~250 lines) on `ring::hmac::HMAC_SHA256` + `ring::digest::SHA256` | — | `aws-sigv4` (Apache-2.0) pulls aws-smithy-runtime-api, aws-smithy-http, aws-credential-types, http 0.2 + time…; heavy for one signer, and its API expects its own request types |
| OAuth1 | hand-rolled on ring (HMAC-SHA1 via `HMAC_SHA1_FOR_LEGACY_USE_ONLY`) | — | `oauth1-request`: small, but extra dep; RSA-SHA1 still unsupported by ring |
| OAuth2 | hand-rolled sans-IO in sendrook-auth | — | `oauth2` crate: brings its own HTTP client abstraction (reqwest default, AR-40) and async traits, and cannot ride our transport/console/settings without adapters |
| PEM keys | `rustls-pki-types` `PrivateKeyDer::from_pem_slice` (already present) | MIT/Apache | `pem` crate: duplicate |
| Opening the browser | app: `tauri_plugin_opener::open_url` (present); CLI (optional login cmd): `open` 5 (in lock, MIT) | — | — |
| CSPRNG | `ring::rand::SystemRandom` in the engine | — | `fastrand` (present) is not cryptographic → must not be used for state/PKCE/nonce |

Known algorithm gaps with ring:
- **RSA-SHA1** for OAuth1 is not supported. ring has signing only for SHA-256/384/512. Options: drop RSA-SHA1 (rarely used), or add `rsa` + `sha1` behind the advisory. **Decision for Main.**
- **ES512** (P-521) is not supported by ring; jsonwebtoken lacks it too. Acceptable.
- ring ECDSA wants a PKCS#8 key. A SEC1 `BEGIN EC PRIVATE KEY` PEM must be rejected with `auth.jwt_key_invalid` (hint: convert with openssl) or wrapped to PKCS#8 by hand (a small DER wrapper).

## 5. Testability (no internet, AR-101)
- **Pure vectors** (`crates/auth/tests`, plain `#[test]`):
  - RFC 7616 §3.9.1: MD5 and SHA-256 responses for `Mufasa`/`Circle of Life`, fixed nonce/cnonce.
  - RFC 2617 §3.5: MD5 example.
  - RFC 5849 §3.4.1.1: base string, then the HMAC-SHA1 signature from the §1.2 example (`tR3+Ty81lMeYAr/Fid0kMTYa/WM=` for the photos.example.net request).
  - RFC 7636 Appendix B: verifier `dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk` → challenge `E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM`.
  - RFC 7515 A.1: HS256, deterministic.
  - RFC 7515 A.2: RS256, deterministic PKCS#1 v1.5; the key is a JWK → convert it to a PKCS#8 PEM fixture.
  - ES256/EdDSA: sign + verify round-trip with `ring::signature` verifiers (ECDSA is randomized).
  - AWS: SigV4 test suite cases (`get-vanilla`, `get-vanilla-query-order-key-case`, `post-x-www-form-urlencoded`, `get-utf8`, `get-space`, `post-sts-token` with session token; AKIDEXAMPLE / `wJalrXUtnFEMI/K7MDENG+bPxRfiCYEXAMPLEKEY`, `20150830T123600Z`, us-east-1, service) vendored as fixtures (Apache-2.0, attribute), plus the S3 single-encode example from the AWS docs.
  - Challenge parser: proptest / fuzz on quoted strings.
- **Engine integration** (hyper server in tests, like `tests/headers.rs`):
  - Basic/Bearer/ApiKey (header + query); inherit at collection → folder → request, folder override, request `None`; `SentRequest` origin kind `auth` with owner id/name.
  - Console masks a custom API-key header value.
  - Digest server: 401 challenge with a fixed nonce → retried request verified by the server, which computes the expected value independently. Covers redirect + digest and cross-origin drop.
  - SigV4: the test server recomputes the signature from received bytes with the same pure fn **and** compares one hard-coded case against a fixture.
- **OAuth2 fake provider** (hyper):
  - client_credentials (basic vs body client auth), password, refresh on expiry (clock injected), `invalid_grant` → refetch / `auth.oauth2_login_required`.
  - Device code: pending → slow_down → token, with interval honoured. Use tokio paused time (`start_paused`) to avoid real waits.
  - Auth code: the test plays the browser. It calls `oauth2_authorize` → GETs the returned authorize URL on the fake provider → follows the 302 to the loopback `redirect_uri?code&state` → `oauth2_wait` returns the token. Also a state mismatch and a timeout/cancel.
  - Token request carries proxy/CA settings: reuse the existing local proxy + rcgen TLS fixtures.
- **Secret store**: in-memory fake behind the store trait from the secrets work, injected through `SharedOptions`. The token is never in workspace files (grep the tempdir after the send).
- **CLI** (`assert_cmd`): auth code with no cached token → stderr `error[auth.oauth2_login_required]`, exit 1, the local server receives nothing. Client credentials works end to end against the fake provider.
- **UI** (vitest + IPC mock): Auth tab present and order; inherit banner text from `request_inherited_auth`; ItemConfigDialog auth section saves via `item_config_set`; `originLabel` for kind `auth`; device code dialog renders code + link.
- **[manual]**: real system browser open + login with a real provider (GitHub/Auth0/Google; PKCE + loopback); macOS keychain prompt / Windows Credential Manager / Linux Secret Service for the token cache; a real AWS call (S3 GET or STS GetCallerIdentity); a real Digest server (httpbin-like) only as a sanity check.

## 6. Risks / traps
- **Session lock**: never fetch a token while holding the `session` mutex (`resolve` runs under it). Do the async auth step after it, before `console.begin`, or the console entry misses auth headers (AR-33).
- **Secrets leak paths**:
  - `Resolved.secrets` must include every auth-produced value, because custom header names are not in `console_redact::HEADERS`.
  - `HttpError` messages must not echo tokens (auth values go only into headers; `validate` reasons name headers by name).
  - Token request bodies (client_secret, code, refresh_token, password) must go through `Secrets`.
  - `examples.rs` `SENSITIVE` misses API-key custom headers. Consider stripping headers with origin `auth`.
- **Template positions**: auth headers appended after the merged list must also extend `Template.headers`, or `hide_values` maps the wrong names. Header warning indices count the merged list; keep auth rows last so existing indices stay valid.
- **Explicit header vs auth**: decide precedence. Recommended (Postman-like): an enabled user/inherited `Authorization` row wins and auth adds nothing, with warning `auth.header_overridden`. The same goes for an ApiKey whose header name collides.
- **SigV4 canonicalization**:
  - Sign the **final** hop URL as http encodes it (`request_url`), with canonical re-encoding (RFC 3986 unreserved, sorted keys, `%20` not `+`).
  - S3 wants single-encoded paths and `x-amz-content-sha256`; other services double-encode.
  - The `Host` header must equal the signed host, including the port.
  - `Content-Length`/auto headers added later must not be in `SignedHeaders` unless they are in the hop before signing.
  - The clock comes from the injected source; machine clock skew of more than 5 min → AWS `RequestTimeTooSkewed` (surface the server error).
- **Digest**:
  - No connection pool (`connect::open` per hop), so the retry is a new connection; fine for Digest, impossible for NTLM (out of scope).
  - auth-int needs the encoded body bytes (available in the hop).
  - Never retry more than once per hop, or a loop.
  - `stale=true` → retry once with the new nonce.
  - Cancellation/timeout already cover the whole exchange.
- **Redirects**:
  - Static auth headers are dropped cross-origin by `CROSS_ORIGIN_DROPPED`. ApiKey in a **custom header name** is NOT dropped. Add headers with origin `auth` to the cross-origin drop rule.
  - The OAuth1 signature is computed once for the first URL; a same-origin redirect resends a stale signature. Acceptable (same as curl); document it.
- **Format compatibility**: an older build reading `type: oauth2` would fail to parse. The lazy v4 bump (only when used) makes old builds open read-only instead of erroring per file. An unknown future auth type in a v4+ file → the file opens read-only through the version check, not a crash.
- **CSPRNG**: `fastrand` is used for `$randomInt`; never reuse it for state/PKCE/nonce/cnonce.
- **Loopback**: bind 127.0.0.1 only; accept exactly one request; check `state`; close on timeout. Providers registering `localhost` vs `127.0.0.1` differ, so honour the user's callback host. IPv6 `[::1]` is optional.
- **Chained dependencies**: they get auth too through `send_one`. Two concurrent sends needing the same token → single-flight per cache key (an async mutex in `Session.tokens`), or refresh-token rotation invalidates one of them.
- **Preview purity**: `preview`/`export_curl`/`auto_headers` must never trigger a token fetch or the loopback; use cached tokens only.
- **Env switch**: the token key includes env id + fingerprint; otherwise a Prod token is sent to Dev.
- **CLI in CI**: no keychain → the age fallback or no persistence. Client credentials must work with no store (memory-only per process) rather than failing.
- **AR-86**: JWT/OAuth1 `key_path` is a workspace file → apply the same `check_files` canonical-root guard as client certs.

## 7. Bổ sung bản đồ (map additions)
- model.md: `Auth` variants + `WireAuth` (in `ResolvedRequest.auth`, never serialized); `HeaderOriginKind::Auth` (id/name = owner of the effective auth); `TemplateField::Auth { key }`; `RequestEdit::Auth`; `ItemConfig.auth`; "auth fields are interpolated with the request's scopes" (replaces "not interpolated").
- workspace.md: `AUTH_FORMAT_VERSION = 4` + `uses_auth`, lazy like `uses_vars`.
- engine.md module map: `auth.rs` (`effective_auth`, `apply_auth`, `Engine::inherited_auth`), `oauth2.rs` (token cache `Session.tokens`, `oauth2_authorize`/`oauth2_wait`/`oauth2_cancel`/`oauth2_token_info`/`oauth2_token_clear`, loopback listener, device poll); `SharedOptions` clock/entropy injection; `Resolved.auth`; trap "no token fetch under the session lock / in `preview`".
- http.md: `ResolvedRequest.auth` handled per hop in `exchange` (SigV4 sign after `body::encode`; Digest 401 → one retry recorded in `redirects`); cross-origin hop clears wire auth and drops `auth`-origin headers.
- New `modules/auth.md`: `sendrook-auth` pure crate — `digest`, `sigv4`, `jwt`, `oauth1`, `oauth2` (sans-IO), `pkce`; time/nonce injected; test vectors list; layering entry `sendrook-auth: {model}` and `sendrook-http: {model, auth}`.
- flows/send-request.md: insert "apply_auth (effective auth → static headers / token cache-refresh-fetch → WireAuth)" between `resolve` and `console.begin`; the token request as its own console entry.
- app.md: `auth_oauth2_*` commands, the `auth://<flow_id>` event, `request_inherited_auth`, `item_config_set` auth param.
- ui.md: `RequestTab` `'auth'` (after params), `components/auth/AuthEditor.svelte` shared by `RequestEditor` + `ItemConfigDialog` (`Section` `'auth'`), `originLabel` kind `auth`, OAuth2 device code dialog.
- import (later): curl `-u` → `Auth::Basic` instead of a raw header, `--oauth2-bearer` → `Auth::Bearer`, `--digest`, `--aws-sigv4`.
