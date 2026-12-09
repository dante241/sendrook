# sendrook-import

Pure import/export of foreign request formats: bytes in, model values out (and back). No IO, no async, no secret store, no environment resolution — the engine reads files, resolves and masks ([engine.md](engine.md#import--export)). Depends only on `sendrook-model` (with `gen`: parsers mint ids), `serde`, `serde_json`, `thiserror`. Rules: AR-04 (no business logic in the UI), AR-83 (masking), AR-90 (Postman first), AR-91 (pure importer, no silent drops) in `agents/planning/sendrook/ARCHITECTURE.md`.

## Import
- `detect(bytes, file_name) -> Result<ImportFormat, ImportError>` (`detect.rs`): content first, `file_name` only breaks ties (`""` for pasted text). `ImportFormat` (model): `PostmanCollection`, `PostmanEnvironment`, `PostmanGlobals`, `Insomnia4`, `Insomnia5`, `OpenApi3`, `Curl`.
- `parse(format, bytes) -> Result<Imported, ImportError>` dispatches to `postman::{parse, parse_environment}`, `insomnia::parse`, `openapi::parse`, `curl::parse`.
- `Imported { collections, environments, globals, examples: Vec<ImportedExample { example, body }>, secrets: Vec<ImportedSecret { scope, key, value }>, warnings }`. Secret values travel **only** in `ImportedSecret` (its `Debug` prints `***`); the variable rows themselves carry `secret: true` and `value: ""`.
- Warnings are `Diagnostic`s with a `location` arg (path of the source value); anything that cannot be mapped becomes one, never a silent drop. Codes `import.*` (e.g. `import.auth_unsupported`, `import.auth_param_unmapped` (arg `key`: a Postman OAuth2 param with no model field), `import.script_kept`, `import.var_flattened`, `import.ref_cycle`, `import.file_outside_workspace`, `import.example_truncated`, `import.duplicate_id`, `import.parent_cycle`, `import.too_deep`).
- `ImportError` (`code()` = `import.<kind>`, `args()`): `NotCurl`, `Syntax { position }`, `MissingUrl`, `UnknownFormat`, `Empty`, `Json { line, column }`, `Yaml { line, column }`, `UnsupportedVersion { format, version }`, `Invalid { location, reason }`.
- cURL: `curl::parse` (a collection of one request, used by import) and `curl::parse_request` (one request, used by pasting into the URL bar → `Engine::import_curl`). `-u` maps to `Auth::Basic` (with `--digest` → Digest), `--oauth2-bearer` → Bearer, `--aws-sigv4` → SigV4.
- OpenAPI examples (`openapi.rs`): generated from schemas within `MAX_DEPTH` (8) and a budget of `MAX_EXAMPLE_NODES` (10,000) nodes per example; an example cut short → `import.example_truncated`.
- Insomnia (`insomnia.rs`): a repeated `_id` keeps the first resource, the duplicate is skipped (`import.duplicate_id`, arg `id`); a resource whose `parentId` chain loops is skipped (`import.parent_cycle`, arg `id`); folders nested deeper than `MAX_NESTING` (64) are skipped (`import.too_deep`, arg `limit`).
- `value.rs`: raw import bytes as a JSON value (JSON or YAML text, via `sendrook_model::from_yaml`); `format.rs`: `pretty_json` / `pretty_xml` (body formatting, unrelated to import).

## Export
- `export::curl::render(&ResolvedRequest) -> Snippet` and `export::snippet::render(SnippetLang, &ResolvedRequest) -> Snippet` (one module per language under `export/snippet/`; `export/lit.rs` holds the shared literals: `quote` for POSIX shell words, `form_encode` / `form_payload` (the one form encoder, byte-equal to the transport's body), `mask_proxy_password` (`user:***@host`, user info runs to the **last** `@`, so a password holding `/`, `?`, `#` or `@` is masked whole; every language uses it), `comment_text` (control chars and U+2028/U+2029 escaped so user data cannot end a one-line comment)). Input is an already resolved **and masked** request — renderers never resolve or mask. Digest/SigV4 arrive as `ResolvedRequest.auth` (`WireAuth`) built by the engine's `preview_wire_auth` with secrets already `***`. A setting/auth/header a language cannot express → note in the code + warning `export.setting_unsupported` / `export.auth_unsupported` / `export.header_unsupported`.
- `SnippetLang` (model, `ALL`, stable `id()`): `curl`, `httpie`, `wget`, `rust-reqwest`, `js-fetch`, `python-requests`, `go-nethttp`, `php`, `java`, `csharp`, `swift`, `kotlin`.
- `export::postman::export(&Collection, &[ExampleIn]) -> Exported` (Postman v2.1 JSON from the stored tree, `{{var}}` kept, no secret values). Writes `protocolProfileBehavior` (redirects, TLS, … merged over one kept in `extra`) and OAuth2 `tokenRequestParams`; a field v2.1 has no place for → `export.field_dropped`. Example `originalRequest.auth` values and imported example `cookie[]` values (kept in `extra`) are masked `***` with `export.credential_masked`.

## Want to change X → touch
| Want | Change |
|---|---|
| New import format | module in `crates/import/src/` returning `Imported` → `ImportFormat` variant (model, specta) → `detect` branch + `parse` arm → fixture `tests/fixtures/<format>/<name>.<ext>` + `<name>.expected.yaml` → new codes in engine `WARNING_CODES`/`ERROR_CODES` + `locales/{en,vi}/errors.ftl` |
| Map one more foreign field (e.g. a Postman auth type) | model type exists → map it in the format module; otherwise emit a `Diagnostic` with `location` |
| New snippet language | `SnippetLang` variant (model, specta) → `export/snippet/<lang>.rs` + arm in `snippet::render` → golden → option in `CodeSnippetDialog` (label `export-lang-<id>` in `locales/{en,vi}/export.ftl`) → regen bindings |
| New collection export format | `ExportFormat` variant → `export/<format>.rs::export` → arm in `Engine::export_items` → sidebar `ctx-export-<format>` + default file name |

## Traps
- Golden files must renumber ids (parsers mint fresh ULIDs).
- Unsupported auth → `Auth::None` (not `Inherit`) + `import.auth_unsupported`.
- `from_yaml` into a `Value` loses number shape (`1.50` → `1.5`).
- Postman file paths are absolute → sending trips the path-outside-workspace guard; import only warns (`import.file_outside_workspace`), it does not rewrite them.
- The Content-Type a snippet shows is decided by the engine (`sendrook_http::auto_headers`), never guessed in a renderer.
- Escaping per language: Kotlin `$`, JS `${`, Go backtick, Rust `"#`, PHP trailing `\\`, Swift `\(`. `curl -X HEAD` waits for a body → render `-I`.
- HTTPie reads a dash-leading word as an option anywhere: the method is always quoted; a dash-leading method, or header/form/multipart key, gets a `--` that ends options before it (`--raw` goes before the `--`).
- `lit::form_payload` must stay byte-equal to `sendrook_http`'s `body::form_encode` (same byte set: ASCII alphanumerics and `*-._` kept, everything else `%XX`, space `%20`); the `form_dup_keys` snippet goldens and `curl_export` pin it.
- `ResolvedRequest` is not `Serialize`: snippet golden cases are built in Rust.
- Every new `import.*`/`export.*` code must be in `ERROR_CODES`/`WARNING_CODES` and both `errors.ftl` (parity test).

## Verify
`cargo test -p sendrook-import` (`--test postman --test insomnia --test openapi --test curl --test detect --test curl_export --test postman_export --test snippet_main --test snippet_extra_a --test snippet_extra_b --test import_limits --test postman_export_ship --test snippet_security --test ship_m4`), acceptance `cargo test -p sendrook-import --features acceptance --test acceptance_m4` (includes a purity check).
