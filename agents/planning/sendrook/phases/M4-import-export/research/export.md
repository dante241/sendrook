# M4 research — Export (UC17, UC45 export, UC66)

Scope: request → cURL + snippets (reqwest, fetch, requests, Go net/http; HTTPie, wget, PHP, Java, C#, Swift, Kotlin); collection → Postman v2.1, HAR, OpenAPI 3.

## Current state (symbols that exist)
- `sendrook_import::curl::export(&ResolvedRequest) -> String` (crates/import/src/curl.rs): POSIX shell, one `\`-continued flag per line. Helpers `quote` (bare word when `[A-Za-z0-9-_./:=@,+%]`, else `'…'` with `'\''`), `percent_encode`, `base64` (all private). Emits `-X` (when not GET or has body), `-H`, `--data-raw` / `--data-urlencode k=v` / `--form-string` + `-F name=@path;type=` / `--data-binary @path`, `-k`, `-L`, `-m secs`, `-x proxy`, `--cert/--key`. Ignores `WireAuth` (Digest/SigV4) and `max_redirects` **silently**.
- `sendrook_import::curl::{parse, parse_request}` + `ImportError { NotCurl, Syntax, MissingUrl }` (`code()`, `args()`); warnings are `sendrook_model::Diagnostic` (`import.curl_unsupported_option`). Crate deps: `sendrook-model` (`gen`) + `thiserror` only. `format::{pretty_json, pretty_xml}` are hand-written (no serde_json in import yet; model already pulls `serde_json` + `serde-saphyr`, so adding them to import costs no new license/deny entry).
- Engine: `Engine::export_curl(id)` = `curl::export(&self.preview(id).await?.request)`; `Engine::auto_headers(id)` uses the same private `preview` (crates/engine/src/send.rs). `preview` = `SendContext::default()` (active env), `oauth2::warm_preview`, `resolve(..., dynamic None, SecretFills::new())`. Result: env/collection vars substituted, **secret vars stay `{{name}}`** (store never read), dynamic/prompt/`response()` tokens stay literal, auth from the Auth tab via `auth::preview_auth` as `***` (Basic/Bearer/ApiKey/JWT/OAuth1 header, OAuth2 only when a token is cached; Digest/SigV4 → nothing in headers, they sit in `ResolvedRequest.auth: WireAuth`). File paths are **root-joined absolute** (`resolve`: `root.join(path)`); `Engine::workspace_relative_path` exists.
- Contract tests on export: `ac05c_export_curl_round_trips_and_parse_gives_one_request` (send_m1), `ac08_d_export_curl_and_auto_headers_use_the_resolved_request` (vars_send + acceptance_m3), `ac04_d_previews_keep_template_without_store_reads` (secrets_send), `ac09_k_preview_never_calls_provider_and_masks_cached_token` (oauth2), `ac15_g_…`, `ac07_d_…`; pure `ac_05_c_export_round_trips…`, `export_quotes_single_quotes_posix_style` (crates/import/tests/curl.rs).
- App: `request_export_curl(id) -> String` (app/src-tauri/src/commands/request.rs), registered in `lib.rs`. UI: `Sidebar.svelte` context entry `ctx-copy-curl` → `copy(await ipc.call('request_export_curl', {id}))`, label `sidebar-copy-curl`; mocks in `dev/fixture.ts`, sidebar/tree-keys/tabs/conflict/foundation tests.
- Masking primitives (engine only): `sensitive::{HEADERS, QUERY}` (one list), `console_redact::{Secrets, headers, url, MASK}`, `leaks::scan(&Request, &Auth)` (plaintext-secret finder, `secret.plaintext`), `WireAuth` `Debug` masks secrets.
- Model inputs: `ResolvedRequest { method, url, params, headers: Vec<ResolvedHeader{name,value,origin}>, disabled_auto_headers, body: ResolvedBody{None|Raw{lang,text}|FormUrlencoded|Multipart(ResolvedPart{name, value: Text|File{path,file_name,content_type}})|Binary(path)}, settings: EffectiveSettings{timeout_ms, follow_redirects, max_redirects, verify_tls, proxy, client_cert, ..}, auth: WireAuth }` — **not Serialize**. Tree: `Collection`/`Folder { id, name, auth, settings, description, variables, headers, items }`, `Request { method, url (no query), params, path_params, headers, disabled_auto_headers, body: Body, auth, settings, description, extra }`, `Example { request_id, name, response: ExampleResponse { status, reason, version, headers, body: ExampleBody::File{path} } }`.
- No CLI export (`Command` = `Init`, `Send`). No snippet UI. `MenuEntry` (native-menu.ts) has no submenus. `UserSettings` has no snippet preference.

## Recommended design

### Which request is exported
- **Snippets (cURL + all languages, HAR):** the resolved preview (`Engine::preview`), exactly what `export_curl` uses today — same resolve path as the transport (engine.md trap "do not resolve anywhere but `interpolate`"). Draft edits included. Secrets stay `{{name}}`, auth `***`, dynamic/prompt tokens literal.
- **Postman / OpenAPI:** the stored tree (`Collection`/`Folder` with `{{var}}` kept), never resolved; secret variables already carry `value: ""` in the model.
- Engine adds one thing before calling the pure renderer: the active auto `Content-Type` (from `sendrook_http::auto_headers(&req)`, not overridden, not disabled) for `Raw`/`FormUrlencoded`/`Binary` bodies, pushed as a `ResolvedHeader` with `HeaderOrigin::auto()`. Today `curl --data-raw '{…}'` without a user Content-Type sends `application/x-www-form-urlencoded` while Sendrook sends `application/json` → wire mismatch (AR-04 spirit). Not for multipart (libraries set the boundary).

### Masking (AR-83) — one engine function `export_mask(&mut ResolvedRequest) -> Vec<Diagnostic>`
- Values of headers in `sensitive::HEADERS` and query params in `sensitive::QUERY` → `***`, **unless** the value still contains `{{` (a kept secret reference is the useful hint) or is already `***`. Warning `export.credential_masked {location}`. Changes current copy-cURL behaviour for literal `Authorization:` headers typed by hand — decision for Main (alternative: keep runnable, rely on `secret.plaintext`).
- Pure renderers always print `WireAuth` passwords / `secret_key` / `session_token` as `***`, and a proxy URL's userinfo password as `***`.
- Postman/OpenAPI: credential fields of `Auth` (password, token, client_secret, private key, key value, secret_key, session_token, consumer/token secrets) → kept if the whole value is one `{{…}}` reference, else `***` + `export.credential_masked {location: "<item path>.auth.<field>"}`. Secret variables → `""` (already). Opt-in "include secret values" (store read) is **not** recommended for M4; AR-83 only demands the default.

### Pure modules in `sendrook-import` (AR-02; one module per foreign format, both directions, so the mapping table lives once — coordinate with ScoutImport)
```
src/curl.rs        parse/parse_request (exists) + export (exists, fixed: HEAD→-I, --max-redirs, --digest/--aws-sigv4)
src/snippet/mod.rs pub enum SnippetLang; pub fn render(lang, &ResolvedRequest) -> Snippet
src/snippet/lit.rs string-literal writers per language (+ shell quote moved here, curl.rs uses it)
src/snippet/{httpie,wget,rust,js,python,go,php,java,csharp,swift,kotlin}.rs
src/postman.rs     parse (ScoutImport) + export(&Collection, &[ExampleIn]) -> Exported
src/har.rs         parse (UC45 import) + export(&[HarEntry]) -> Exported
src/openapi.rs     parse (UC16) + export(&Collection, &OpenApiOptions) -> Exported
```
Shapes:
```rust
#[derive(Clone, Copy, Serialize, Deserialize, specta::Type)] #[serde(rename_all = "snake_case")]
pub enum SnippetLang { Curl, Httpie, Wget, RustReqwest, JsFetch, PythonRequests, GoNetHttp,
                       PhpCurl, JavaHttpClient, CsharpHttpClient, SwiftUrlSession, KotlinOkHttp }
pub struct Snippet { pub lang: SnippetLang, pub text: String, pub warnings: Vec<Diagnostic> }   // model type (IPC)
pub struct Exported { pub text: String, pub warnings: Vec<Diagnostic> }                          // collection formats
pub struct ExampleIn<'a> { pub example: &'a Example, pub body: Option<&'a str> }                // engine reads the file
pub struct HarEntry<'a> { pub name: &'a str, pub request: &'a ResolvedRequest, pub response: Option<HarResponse<'a>> }
```
`SnippetLang`/`Snippet` belong in `sendrook-model` (IPC types, `specta`); renderers in import. `curl::export` keeps its signature but returns via `snippet::render(Curl, …)` (`Snippet` with warnings). Every warning carries a location (AR-91 "nothing dropped silently" applied to export).

### Language targets + escaping
| Lang | API | String literal rule (body, header, URL) |
|---|---|---|
| curl / HTTPie / wget | `curl`, `http`, `wget --method --header --body-data/--body-file` | POSIX `quote` (single quotes, `'\''`); multi-line body stays inside `'…'` |
| Rust | `reqwest::blocking::Client` (comment: features `blocking`,`multipart`) | `r#"…"#` with hash count = longest `"#…` run + 1; else `"…"` with `\\ \" \n \r \t \u{…}` |
| JS | `fetch` (+ `URLSearchParams`, `FormData` with `fs.openAsBlob` comment) | `JSON.stringify`-style `"…"`: `\\ \" \n \r \t \u2028 \u2029`, `\u00XX` for controls; never template literals (`${`) |
| Python | `requests` (`data=` list of tuples for duplicate keys, `files=` for multipart) | `"…"` with `\\ \" \n \r \t \xNN`; `\N` traps avoided by escaping every `\` |
| Go | `net/http`, `strings.NewReader`, `url.Values`, `mime/multipart` | backtick raw string when no `` ` `` and no `\r`; else `strconv.Quote` rules |
| PHP | ext-curl (`curl_setopt_array`) | single-quoted: only `\\` and `\'` escape; binary-safe |
| Java | `java.net.http.HttpClient` (JDK 11+, multipart hand-built comment + warning) | `"…"` with `\\ \" \n \r \t \uXXXX`; no text blocks (JDK 15+) |
| C# | `HttpClient` + `StringContent`/`FormUrlEncodedContent`/`MultipartFormDataContent` | verbatim `@"…"` (`"`→`""`) |
| Swift | `URLSession` + `URLRequest` | `"…"` with `\\ \" \n \r \t \u{XX}`; no raw `#"` (delimiter edge cases) |
| Kotlin | OkHttp (`Request.Builder`, `FormBody`, `MultipartBody`) | `"…"` with `\\ \" \n \r \t \$` (`$` must be escaped!) |
Headers that the language/stack forbids or sets itself (JS fetch: `Host`, `Content-Length`, `Cookie` in browsers; Java HttpClient: `Host`, `Content-Length`, `Connection` restricted) → comment line + `export.header_unsupported {lang, name}`.

### Body kinds
- Raw → string literal body. FormUrlencoded → native form API where it keeps order + duplicates (reqwest `.form(&[(k,v)])`, `URLSearchParams`, `url.Values` (order lost → build encoded string instead), requests list of tuples), else pre-encoded string. **curl**: `--data-urlencode k=v` encodes only the value → a key with `&`, `=`, `+`, space breaks (bug today); emit `--data-raw` with every pair fully percent-encoded (`percent_encode` on key and value).
- Multipart → text parts + file parts by path (`File{path,file_name,content_type}`: keep `file_name` when it differs from the path's name — curl `;filename=`). Binary → read file by path (`--data-binary @path`, `open(path,'rb')`, `fs.readFileSync`, `os.Open`…).
- Paths: absolute (as resolved) so the copied snippet runs; decision noted for Main (relative avoids leaking `/Users/<name>`).
- Settings → per language: timeout, follow_redirects/max_redirects, verify_tls=false, proxy, client cert. Unsupported combos → `export.setting_unsupported {lang, setting}` (e.g. client cert in fetch/wget, max_redirects in Go without CheckRedirect code).
- WireAuth: curl `--digest -u 'user:***'`, `--aws-sigv4 'aws:amz:<region>:<service>' -u 'AKID:***'`; HTTPie `-A digest`; others → `export.auth_unsupported {lang, auth}` + comment.

### Postman v2.1 export (`postman::export`)
`info { _postman_id: collection.id, name, description, schema: ".../collection/v2.1.0/collection.json" }`, `item[]` (folders = `item` with nested `item`), `request { method, header[] (disabled → "disabled": true), url { raw, host[], path[], query[], variable[] ← path_params }, body { mode: raw(options.raw.language)|urlencoded|formdata(type text|file, src)|file{src} }, auth, description }`, `response[]` ← examples (`originalRequest`, `code`, `status`, `header`, `body`), container `variable[]`, `auth`, collection headers → Postman has none at folder level ⇒ copy inherited container headers onto each request? No: emit as warning `export.postman_container_headers {location}` and push them into each request with `"disabled": false` (Postman ≥10 also lacks them). Settings → `protocolProfileBehavior { followRedirects, maxRedirects, strictSSL }`. Auth types: basic, bearer, apikey(in header|query), digest, oauth1, oauth2, awsv4, jwt; `Inherit` → omit (Postman inherits by default), `None` → `{type:"noauth"}`. Tokens: `{{$uuid}}`→`{{$guid}}`, `{{$timestamp}}`/`{{$randomInt}}` same; `{{process.env.X}}` and `response(…)` → kept + `export.template_unsupported {location, token}`. Re-emit Postman-only fields the importer stored in `extra` (agree key with ScoutImport, e.g. `extra.postman`). Output: `serde_json::to_string_pretty` (deterministic order: build `serde_json::Value` with `preserve_order`).

### HAR 1.2 (`har::export`)
`log { version "1.2", creator { name "Sendrook", version }, entries[] }`; entry `request { method, url (with query), httpVersion "HTTP/1.1", headers, queryString, postData { mimeType, text | params[] }, headersSize -1, bodySize }`, `response` (collection source: `{status: 0, statusText: "", httpVersion: "", headers: [], cookies: [], content: {size: 0, mimeType: ""}, redirectURL: "", headersSize: -1, bodySize: -1}`), `timings {send 0, wait 0, receive 0}`, `startedDateTime` passed in (pure: engine gives the time). Collection source = preview of each request (+ masking). Natural second source: M4 history records (real response + timings) — share `HarEntry` with ScoutHistory. Multipart file part → `params[{name, fileName, contentType}]` without content; binary → `export.har_file_body {location}`.

### OpenAPI 3.0.3 (`openapi::export`)
`servers` from the longest common `{{base}}`/scheme+host prefix (`{{var}}` → server variable `{var}` with default = collection variable value, empty for secrets); `paths` key: path with `:id`/`{{id}}` → `{id}` + `parameters in: path` (from `path_params`); query → `in: query`, headers (minus `Content-Type`, `Accept`, auth-generated) → `in: header`; body → `requestBody.content.<mime>.example` (raw JSON parsed with serde_json; invalid JSON → `example` as string), form → `application/x-www-form-urlencoded` schema of string props, multipart → `format: binary` for files; `operationId` = slug of request name (dedupe), `summary`/`description`, `tags` = folder path; examples → `responses.<status>.content.<mime>.example`, else `responses.default`. Auth → `components.securitySchemes` (basic, bearer, apiKey, oauth2 flows from grant, Digest/SigV4/JWT/OAuth1 → `export.openapi_auth_unsupported`). Same method+path twice → second kept as `export.openapi_duplicate_operation {method, path}` (dropped with warning, not silently). URL without host → `export.openapi_relative_url`. Output JSON (YAML option via serde-saphyr if wanted; default JSON = one fewer code path).

### Engine (sendrook-engine, new `export.rs`)
```rust
pub async fn export_snippet(&self, id: Id, lang: SnippetLang) -> Result<Snippet, EngineError>
pub async fn export_items(&self, id: Id /* collection|folder */, format: ExportFormat) -> Result<Exported, EngineError>
pub async fn export_items_to(&self, id: Id, format: ExportFormat, path: &Path) -> Result<ExportSaved, EngineError> // atomic write on blocking pool, returns bytes + warnings
```
`ExportFormat { PostmanV21, Har, Openapi3 }` (model, specta). `export_curl` removed; callers migrated to `export_snippet(id, SnippetLang::Curl).text` (clean cutover, ~10 test sites listed above). Errors: `export.not_a_request`, `export.not_a_container`, `export.write {path}`. Register every new code in `ERROR_CODES`/`WARNING_CODES` (error.rs) + `locales/{en,vi}/errors.ftl` (i18n coverage tests).

### App / UI / CLI
- Tauri: `request_export_snippet(id, lang) -> Snippet` (replaces `request_export_curl`), `collection_export(id, format, path) -> ExportSaved` (path from UI `saveDialog`, like `response_save`). Registration chain: `collect_commands!` → `build.rs` `COMMANDS` → capability `allow-*` + `tests/contract.rs` set → regen `bindings.ts`.
- UI: `CodeSnippetDialog.svelte` (Modal testid `snippet-dialog`): native `<select data-testid="snippet-lang">` (12 options → not `Segmented`), read-only `<pre data-selectable data-testid="snippet-code">`, `button` `snippet-copy`, warnings listed under the code, translated with `tCode`; language remembered in `UserSettings.snippet_language` (settings store, `settings.ftl` not needed). Entry points: new `CommandId` `request-code` (palette `palette-cmd-request-code`, default shortcut optional) + a `</>` icon button next to the cookies button + sidebar `ctx-copy-snippet` ("Generate code…") after `ctx-copy-curl` (which stays: one-click curl, calls `request_export_snippet` with `curl`). Collection/folder rows: flat entries `ctx-export-postman`, `ctx-export-openapi`, `ctx-export-har` (no submenus) → `saveDialog({defaultPath: "<slug>.postman_collection.json"})` → `collection_export` → toast `export-saved {path, count}` + warnings toast. Keys in `locales/{en,vi}/sidebar.ftl` + new `export.ftl` (`snippet-*`, `export-*`, `snippet-lang-<id>`). Mocks: `dev/fixture.ts`, `tests/acceptance/harness.ts`.
- CLI: `sendrook export <FILE|DIR> --as <curl|httpie|…|postman|har|openapi> [--env NAME] [-o FILE]` — request file → snippet to stdout, collection/folder dir → file/stdout; warnings to stderr via `cli.ftl`. Uses engine only (AR-03).

## Risks / traps
- AR-90 says "Insomnia/OpenAPI/cURL **import only** (cURL also export)" but UC45 asks OpenAPI 3 + HAR export → update AR-90 in M4-CONTEXT.
- `ResolvedRequest` has no serde: golden inputs must be built in Rust (`fixtures.rs` builders), or golden-load a `Request` YAML and resolve with the test helper `resolve` already in crates/import/tests/curl.rs.
- Preview with OAuth2 calls `warm_preview` per request → collection HAR over N requests = N previews under the session lock; fine for hundreds, measure if a team collection has thousands.
- Kotlin `$`, JS `${`, Go backtick, Rust `"#`, PHP `\\` at end of single-quoted string, C# `{` only matters in interpolated strings (don't use `$@`), Swift `\(` interpolation — each literal writer must escape these; proptest each writer against a per-language unescape oracle in tests.
- Non-UTF-8 / NUL in body text: Raw is `String` already; still escape controls (`\u0000`) — PHP single-quote keeps NUL raw (binary safe), others escape.
- `curl -X HEAD` hangs waiting for a body → emit `-I` (`--head`); `-X GET` with body must stay. Fix in `curl::export` + round-trip test.
- `--data-urlencode k=v` encodes only `v`; keys with `&`/`=`/space break today.
- Masking change may break `ac05c`/`ac08_d` style asserts only if they use sensitive headers (current SAMPLE_CURL does not).
- Postman importer and exporter must agree on `extra` keys and auth field names; one module per format avoids drift. Template tokens: if `sendrook-import` starts using `sendrook-template::tokenize` (Postman/Insomnia token mapping), add `sendrook-import: {model, template}` to `allowed` in crates/engine/tests/layering.rs (both pure).
- Example bodies are files (`ExampleBody::File`) → engine reads them (cap, e.g. 1 MB, else `export.example_body_skipped`), the pure exporter gets `&str`.
- Absolute file paths in snippets leak the home dir; relative ones are not runnable outside the root — pick once (recommend absolute for snippets, stored relative for Postman `src`).

## Suggested task split
| # | Task | Files | Depends | Verify |
|---|---|---|---|---|
| E1 | Literal writers + `SnippetLang`/`Snippet` (model) + `snippet::render` skeleton; move `quote` | model `lib.rs`/new `export.rs`, import `snippet/{mod,lit}.rs`, `curl.rs` | — | `cargo test -p sendrook-import --test snippet_lit` (proptest oracles) |
| E2 | curl fixes (HEAD, max-redirs, urlencode keys, digest/sigv4, warnings) | import `curl.rs`, tests/curl.rs | E1 | `cargo test -p sendrook-import --test curl` |
| E3 | UC17 languages reqwest/fetch/requests/Go + goldens | import `snippet/{rust,js,python,go}.rs`, `tests/snippet.rs`, `tests/fixtures/snippet/<case>.<lang>` | E1 | `cargo test -p sendrook-import --test snippet` |
| E4 | UC66 languages HTTPie/wget/PHP/Java/C#/Swift/Kotlin + goldens | `snippet/{httpie,wget,php,java,csharp,swift,kotlin}.rs` | E1 | same |
| E5 | Engine `export_snippet` + `export_mask` + auto Content-Type; remove `export_curl`, migrate tests | engine `export.rs`, `send.rs`, `error.rs`, locales errors.ftl, engine tests | E2 | `cargo test -p sendrook-engine --test export --test send_m1 --test secrets_send --test oauth2 --test vars_send` |
| E6 | Postman v2.1 export (+ round-trip through `postman::parse`) | import `postman.rs`, fixtures | ScoutImport postman parse, E1 | `cargo test -p sendrook-import --test postman` |
| E7 | HAR + OpenAPI export | import `har.rs`, `openapi.rs` | E1 (HAR shares `HarEntry` with history) | `cargo test -p sendrook-import --test har --test openapi_export` |
| E8 | Engine `export_items(_to)` (examples read, masking, atomic write) | engine `export.rs` | E5, E6, E7 | `cargo test -p sendrook-engine --test export` |
| E9 | Tauri commands + bindings + capabilities | app `commands/{request,collection}.rs`, `lib.rs`, `build.rs`, capabilities, `tests/contract.rs`, `bindings.ts` | E5, E8 | `cargo test -p sendrook-app --test contract` |
| E10 | UI dialog, command, ctx entries, settings field, i18n | `CodeSnippetDialog.svelte`, `Sidebar.svelte`, `commands.ts`, `App.svelte`, `export.ftl`/`sidebar.ftl`/`palette.ftl` en+vi, harness | E9 | `pnpm -C app/ui check && pnpm -C app/ui test -- snippet sidebar` |
| E11 | CLI `sendrook export` | cli `main.rs`, `cli.ftl` | E5, E8 | `cargo test -p sendrook-cli --test export` |
| E12 | Optional exec proof: run generated snippets (curl, python3, node, go when installed) against a local echo server and compare bytes with Sendrook's own send; `#[ignore]` when the tool is missing | engine `tests/snippet_exec.rs` | E5 | `cargo test -p sendrook-engine --test snippet_exec -- --include-ignored` |

Golden approach: `tests/fixtures/snippet/<case>.rs` builders (get, json_post, form_dup_keys, multipart_file, binary, unicode_quotes, head, digest, sigv4, proxy_cert) × each lang → `<case>.<ext>` expected text; `SENDROOK_BLESS=1` rewrites; Postman/HAR/OpenAPI goldens from a fixture workspace → expected JSON compared as `serde_json::Value`; Postman round-trip `parse(export(c)) ≅ c` (ids/extra aside); OpenAPI output validated structurally (required keys) — no validator crate (deny.toml).

## Bổ sung bản đồ
- Entry points: `sendrook_import::curl::export` (pure renderer), `Engine::export_curl` → `Engine::preview` (crates/engine/src/send.rs), `auth::preview_auth` (masked auth rows), `request_export_curl` (app), `Sidebar.svelte` `ctx-copy-curl`.
- To add a snippet language → `SnippetLang` variant (model, specta) → `snippet/<lang>.rs` + arm in `snippet::render` → goldens → `snippet-lang-<id>` in `locales/{en,vi}/export.ftl` → regen bindings.
- To change what an export shows → `Engine::preview` (resolve) → `export_mask` (engine) → pure renderer; never resolve or mask in the UI (AR-04) or in import (no secrets list there).
- To add a collection export format → `ExportFormat` variant → `<format>.rs::export` in import → `Engine::export_items` arm → `ctx-export-<format>` + default file name in Sidebar.
- Traps: preview keeps secrets as `{{name}}` and auth as `***` — do not "fix" that by reading the store; `WireAuth` values must never be printed (use `***`); auto Content-Type is decided by `sendrook_http::auto_headers`, never guessed in import; flat native menus only (no submenus in `MenuEntry`).
