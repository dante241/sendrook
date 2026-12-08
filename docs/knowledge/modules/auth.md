# sendrook-auth

Pure auth schemes: no IO, no async, no tokio. Clocks, nonces and entropy are parameters, so every scheme is tested against published vectors. Depends only on `sendrook-model` (+ `ring`, `md-5`, `base64`, `url`, `serde_json`). Users: `sendrook-http` (Digest/SigV4 per hop) and `sendrook-engine` (everything else) — layering `sendrook-auth: {model}`, `sendrook-http: {model, auth}` in `crates/engine/tests/layering.rs`. Stored config types (`Auth`, `WireAuth`, …) live in the model ([model.md](model.md)).

## Modules
| Module | Entry points | Notes |
|---|---|---|
| `basic` | `header_value(user, pass)` | `Basic base64(user:pass)` (RFC 7617, UTF-8) |
| `digest` | `parse_challenges(header) -> Vec<Challenge>`, `respond(..)`, `DigestCredentials` | MD5 / SHA-256 and `-sess`, qop `auth` / `auth-int`; cnonce passed in |
| `sigv4` | `sign(&SigV4Input, now) -> SigV4Output` | AWS Signature v4, header or query placement, session token; non-S3 services encode the path twice |
| `jwt` | `sign(&JwtInput, now)` | HS256/384/512, RS256/384/512, ES256/384 via `ring`; key material (PEM/secret) passed in |
| `oauth1` | `sign(&OAuth1Input, now, nonce) -> OAuth1Output`, `base_string` | HMAC-SHA1 + PLAINTEXT; output goes to header, query or form body (`OAuth1Placement`). RSA-SHA1 not implemented |
| `oauth2` | `token_request(&TokenGrant, &OAuth2Auth) -> FormRequest`, `authorize_url`, `parse_token_response -> TokenSet`, `parse_device_response -> DeviceAuthorization`, `poll_outcome -> PollOutcome`, `parse_callback(query, expected_state)` | sans-IO: builds form requests and parses replies; the engine sends them through `sendrook_http::send` ([engine.md](engine.md#auth-secrets-oauth2-cookies-network)) |
| `pkce` | `verifier(entropy)`, `challenge_s256(verifier)` | S256 only |

`AuthError` (thiserror) maps to stable codes through `AuthError::code()` (`auth.digest_challenge_invalid`, `auth.jwt_key_invalid`, `auth.jwt_claims_invalid`, `auth.sigv4_invalid`, `auth.oauth1_invalid`, `auth.oauth2_state_mismatch`, `auth.unsupported`) and to message args through `AuthError::args()` (the detail as `reason`, without the English sentence; none for `Oauth2StateMismatch` / `Unsupported`); messages never carry secret values. `HttpError::Auth` wraps it on the transport side; `HttpError::args` and `EngineError::args` both return `AuthError::args()`, so the localized `auth-*` message gets `$reason` whichever path the error took.

## Want to change X → touch
| Want | Change |
|---|---|
| New auth type | variant on `Auth` (model) + its struct → pure scheme here → engine `apply_auth` / `preview_auth` (and `WireAuth` + http `Hop::authorize` if it must be computed per hop) → `auth-fields.ts` + `AuthEditor.svelte` + `auth.ftl` en/vi |
| New JWT algorithm | `JwtAlgorithm` (model) → `jwt::sign` (ring only; `jsonwebtoken`/`rsa` are not used) |
| New OAuth2 grant | `OAuth2Grant` (model) → `TokenGrant` + `token_request` → engine `oauth2.rs` |
| New `AuthError` variant with detail | variant + `code()` + `args()` (`reason`) → `auth-<name>` in `locales/{en,vi}/errors.ftl` |

## Traps
- Never read the clock or an RNG here: callers pass `now`, nonces and entropy (`SharedOptions.auth_clock` / `auth_entropy` in the engine, `SendOptions.auth_clock` / `auth_cnonce` in http). The purity check is `tests/acceptance_m3b/purity.rs`.
- CSPRNG for state/PKCE/nonce is the engine's `oauth2::entropy` (`SharedOptions.auth_entropy` if injected, else `ring::rand::SystemRandom`), Digest cnonce is http's `cnonce` (`SendOptions.auth_cnonce`, else `SystemRandom`); never `fastrand`.
- `args()` is an exhaustive match: a new variant with a detail must go in the `reason` arm, else its localized message renders an empty `$reason`.
- SigV4 signs the final URL exactly as http encodes it; `Host` must equal the signed host incl. port, and auto headers added after signing must not be in `SignedHeaders`.
- OAuth1 `include_body_hash` is a model field (round-trips in YAML) but `oauth1::sign` ignores it: no `oauth_body_hash` is sent.
- `parse_callback` without a `code` returns `AuthError::Unsupported` (no dedicated variant).

## Verify
`cargo test -p sendrook-auth` (`--test basic --test digest --test sigv4 --test jwt --test oauth1 --test oauth2`; vectors under `tests/fixtures/{jwt,sigv4}`), `cargo test -p sendrook-auth --features acceptance --test acceptance_m3b`.
