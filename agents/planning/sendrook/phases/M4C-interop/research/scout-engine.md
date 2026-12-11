I couldn't write `agents/planning/sendrook/phases/M4C-interop/research/scout-engine.md` because this session is read-only and has no write tool. The full report is below; it needs to be saved to that path.

---
# M4C-interop — scout: engine/crate side

## 1. How `sendrook_import` is laid out now
- **Pure crate, no IO.** The only dependencies are `sendrook-model[gen]`, serde, serde_json and thiserror, plus an empty `acceptance` feature (`crates/import/Cargo.toml:10-20`). Modules: `curl`, `detect` (private, re-exported), `export`, `format`, `insomnia`, `openapi`, `postman`, `value` (`crates/import/src/lib.rs:12-21`).
- **`parse(format, bytes) -> Result<Imported, ImportError>`** dispatches on the format (`lib.rs:60-79`). `Imported {collections, environments, globals, examples: Vec<ImportedExample{example, body}>, secrets: Vec<ImportedSecret{scope, key, value}>, warnings}` (`lib.rs:24-47`).
- **`ImportError` codes** (`lib.rs:83-150`): `import.{curl_not_curl, curl_syntax, curl_missing_url, unknown_format, empty, json, yaml, unsupported_version, invalid}`.
- **`ImportFormat` lives in the model** (`crates/model/src/interop.rs:11-19`), serde snake_case: `PostmanCollection, PostmanEnvironment, PostmanGlobals, Insomnia4, Insomnia5, OpenApi3, Curl`. Note that `OpenApi3` serializes as `"open_api3"` (`app/ui/src/lib/bindings.ts:1498`).
- **`ExportFormat { Postman }` only** (`interop.rs:113-115`). `Exported {text, warnings}` and `ExportSaved {path, bytes, warnings}` (`interop.rs:120-133`). The UI hard-codes `'postman'` (`app/ui/src/lib/components/docs/docs-view.ts:12`, `docs-m4r.test.ts:140`).
- **`detect(bytes, file_name)`** (`crates/import/src/detect.rs:8-21`) checks for an empty input, then for `curl`, then runs `value::decode` (JSON, or YAML via `sendrook_model::from_yaml`, which uses serde-saphyr; `value.rs:8-30`). Today:
  - `swagger` → `unsupported("swagger")` (`detect.rs:85-87`).
  - HAR → `unknown_format`.
  - A `.bru` text would fail as `import.yaml` because it is decoded as YAML first. Bruno needs a check before `decode`.
- **Warnings are `Diagnostic {code, args, message}`** with an arg `location` (`crates/model/src/diagnostic.rs:13-18`). OpenAPI uses `"METHOD path"` as the location (`openapi.rs:166-172`); Postman export uses `"Coll / Folder / Req.field"`. Every new code must be added to `WARNING_CODES`/`ERROR_CODES` (`crates/engine/src/error.rs:206,330`) and get en+vi Fluent keys. Two tests scan that list: `crates/import/tests/import_limits.rs:64-92` and `postman_export_ship.rs:442`.
- **Goldens (AR-92):**
  - `tests/common/mod.rs:17-38` `renumber()` swaps ids for fixed ULIDs.
  - `assert_golden` (`mod.rs:71-88`) compares `to_yaml(Imported)` with `*.expected.yaml`; `SENDROOK_BLESS=1` rewrites the file.
  - Fixtures sit in `crates/import/tests/fixtures/<fmt>/`, and acceptance copies in `tests/acceptance_m4/fixtures/` (with `SOURCE.txt` licences).
  - `detect/har.json` and `detect/swagger_2.json` already exist and can be reused.

## 2. How the engine applies an import, and where bulk import fits
- **Preview.** `Engine::import_preview(bytes, file_name)` runs detect and parse on the blocking pool, then stores a single `Pending{id, imported}` in `session.import` (`crates/engine/src/import.rs:30-47`; `crates/engine/src/lib.rs:289`). A new preview replaces the old one.
  - `import_preview_file(path)` reads at most 50 MB (`LIMIT`, `import.rs:19`, `:50-57`).
  - `import_preview_text` passes `file_name = ""`.
- **Commit.** `import_commit(id, parent, expected_vars_revision)` (`import.rs:68-207`) does this:
  - Returns `ImportPreviewExpired` or `StaleVarsRevision` when the preview or revision is stale.
  - Existing globals win.
  - Checks that the secret store opens before writing anything.
  - Runs `leaks::scan`, which produces `secret.plaintext`.
  - One `write_vars`:
    - Collections go to the workspace root, or become a folder via `folder_of` under `ParentRef::{Collection, Folder}`.
    - Environment name clashes get `free_env_name`, i.e. `Dev (2)`, with `import.env_renamed`.
    - Duplicate globals get `import.global_exists`.
  - Then: secrets go to the store, example bodies are written with rollback, and the result is an `ImportReport{created, environments, tree, warnings}`.
- **Preview counts.** `preview_of` counts per `Imported` (`import.rs:211-240`). The DTO carries a single `format: ImportFormat` (`interop.rs:24-35`).
- **IPC.** `import_preview_file(path)`, `import_preview_text(text)` and `import_commit(id, parent, expectedVarsRevision)` are in `app/src-tauri/src/commands/import.rs:9-49`.
- **UI.** `ImportDialog.svelte:84` uses `open({multiple: false, directory: false})`. **Multiple files are not accepted anywhere today** (engine, IPC, UI and CLI).
- **Where bulk import plugs in [INFERENCE].** Add a new `Engine::import_preview_paths(Vec<PathBuf>)`:
  - It expands directories (a directory holding `bruno.json` counts as one Bruno collection) and parses each file.
  - It merges everything into one `Imported` and keeps it as one `Pending`, so `import_commit` and undo (`delete_items(created)`) stay unchanged.
  - A file that fails becomes a warning (e.g. `import.file_skipped {file, code}`) and does not abort the batch.
  - Locations get a `file:` prefix.
  - The 50 MB limit is applied per file plus a total cap.

## 3. Model and existing export, and what the HAR/OpenAPI exporters must decide
- **`Request`** (`crates/model/src/lib.rs:285-309`): `method, url ({{var}}, :path), params, path_params, headers, disabled_auto_headers, body, auth, settings, description, extra`.
  - Body variants (`:340-366`): `None | Raw{lang,text} | FormUrlencoded | Multipart | Binary{path}`.
  - `Collection`/`Folder` (`:229-275`) carry `auth`, `variables`, `headers` (inherited by requests below), `items` and `description`.
  - `Example {request_id, name, response{status, reason, version, headers, body: File{path}}}` (`crates/model/src/example.rs:9-35`).
- **Collection export** goes through `export_items(id, format)` → `container()` (a folder becomes a collection) → `render(root, collection, examples, format)` (`crates/engine/src/export_collection.rs:22-68, 168-207`).
  - `render` is **unresolved**: `{{var}}` is kept, and `mask_items` masks literal sensitive auth/header/query values to `***` with `export.credential_masked` for every format.
  - Collection/folder headers are **not** masked, because Postman drops them (`:165-167`). HAR/OpenAPI would emit them, so they must be masked too.
  - `mask_example` masks response headers.
  - The Postman exporter writes secret variables as `""` (`crates/import/src/export/postman.rs:1-8`).
  - The match at `export_collection.rs:208-209` gets the new arms.
- **Snippets/cURL** take the other path: they resolve through `ResolvedRequest` with an env (secrets stay `{{name}}`). This is irrelevant to collection export.
- **HAR exporter decisions:**
  - Resolved values or templates.
  - Whether inherited headers and auth are folded in.
  - The required `response`/`timings` when a request has no example: use status 0 and timings 0.
  - Binary and file parts have no content.
- **OpenAPI exporter decisions:**
  - Path conversion: `:id` → `{id}`, and the `{{baseUrl}}` prefix becomes `servers[0]`.
  - Folders become tags; how to handle nesting.
  - What happens when two requests share the same method+path.
  - Body becomes an example only, or a schema is inferred.
  - Auth mapping to `securitySchemes`: Digest/SigV4/NTLM produce a warning.
  - Version (3.0.3 or 3.1) and text format (JSON or YAML).

## 4. Format facts
- **Bru** (docs.usebruno.com/bru-lang/overview). The docs now say *"OpenCollection YAML is now the recommended format for new collections"*, while `.bru` keeps full support. This scope question is listed under Open decisions.
  - Blocks: `meta{name,type,seq}`, then one of `get|post|put|delete|patch|options|head{url, body, auth}`.
  - `params:query{}`, `params:path{}`, `headers{}`; a row prefixed `~` is disabled.
  - `auth:basic|bearer|apikey|digest|oauth2|awsv4|ntlm`.
  - `body:json|text|xml|sparql|graphql|graphql:vars|form-urlencoded|multipart-form` (`@file(...)`); body text is the block content indented by 2.
  - `vars:pre-request`, `vars:post-response`, `assert`, `script:pre-request`, `script:post-response`, `tests`, `docs`, `settings`.
  - Collection folder: `bruno.json` (`{version:"1", name, type:"collection", ignore}`), `collection.bru` (headers/auth/vars/script/docs), `<dir>/folder.bru` (meta/headers/auth/script/vars).
  - `environments/*.bru` contain `vars{}` and `vars:secret [a, b]`. **Secret values are not in the files** [INFERENCE: stored in Bruno app storage], so they import as `secret: true, value: ""` with a warning.
  - Variables are `{{x}}`, the same as ours.
  - Script, test and assert blocks are kept verbatim in `extra` with a warning, as Postman scripts were.
- **Parser options:**
  - No Rust `.bru` parser crate turned up. `tropel-input-bru` 0.6 reads only Bruno's *JSON collection export*, not `.bru` files (docs.rs/tropel-input-bru).
  - Other parsers are Go (`chirag-bruno/bruno-lang`) and tree-sitter (`luca-trifilio/tree-sitter-bru`).
  - The `deny.toml` licence allow-list permits MIT and Apache-2.0, but a dependency adds no value here.
  - **A hand-written block parser** is about 300 lines and matches existing practice: `$ref` was hand-written in M4 and the crate has only 4 dependencies.
- **HAR 1.2:**
  - Structure: `log{version, creator, pages?, entries[{startedDateTime, time, request{method, url, httpVersion, cookies, headers[{name,value}], queryString, postData{mimeType, params[{name, value, fileName, contentType}], text}, headersSize, bodySize}, response{status, statusText, httpVersion, cookies, headers, content{size, mimeType, text, encoding?:"base64"}, redirectURL, headersSize, bodySize}, cache, timings{send, wait, receive ≥0}}]}`.
  - Detection: `log.entries` is an array and `log.version` exists.
  - Chrome HAR files contain HTTP/2 pseudo-headers (`:authority` and similar), which must be dropped, and real Cookie/Authorization values. The existing `secret.plaintext` scan covers the leak warning.
- **Swagger 2.0 compared with the M4 importer** (`crates/import/src/openapi.rs`):
  - `openapi::parse` rejects `swagger` (`:35-37`). The internals (`Parser::{deref, operation, parameters, request_body, response, generate, security}`, `:144-676`) assume `servers`, `requestBody.content`, `components.securitySchemes` (`:613`) and `parameter.schema`.
  - Swagger 2 uses `host + basePath + schemes[0]`; `in: body` / `in: formData` plus `consumes`; `responses.*.schema` and `examples{mime}`; `securityDefinitions` with `basic | apiKey | oauth2`; `definitions`; and inline `type` on parameters.
  - `deref` uses a generic JSON pointer (`:180-196`), so `#/definitions/X` resolves as-is.
  - **Reuse is possible** by converting the Swagger 2 Value into an OpenAPI 3 Value and feeding the existing Parser. This needs `openapi::parse` split into `decode` + `from_value(&Value)`.
- **Lockfile:** no `serde_yaml`, `openapiv3`, `oas3` or HAR crate. YAML comes from `serde-saphyr = "2.1"` (`Cargo.toml:70`, model).

## 5. CLI
- `ImportArgs{file: PathBuf, --workspace, --dry-run}` (`crates/cli/src/main.rs:47-53`). `import()` handles one file only (`:285-310`).
- `export_ids()` lists the 12 snippet ids plus the `POSTMAN` constant (`:103, 254-260`). The `export()` fallback assumes Postman: "the parser admits nothing else" (`:314-341`).
- **M4C adds:** `import FILE|DIR...` (`num_args = 1..`) through the bulk preview, `--as har|openapi3`, and a mapping from id to `ExportFormat`. Tests: `crates/cli/tests/interop_cli{,_r2,_ship}.rs`.

## Bổ sung bản đồ
- `crates/model/src/interop.rs`: add `ImportFormat::{Bruno, Har, Swagger2}`, `ExportFormat::{Har, Openapi3}`, and decide whether `ImportPreview` keeps one `format` or carries a per-file list. Regenerate `app/ui/src/lib/bindings.ts`.
- `crates/import/src/{lib.rs, detect.rs}`: new modules `bruno.rs`, `har.rs`, `swagger2.rs`, `export/{har, openapi}.rs`; detect the HAR shape, `.bru` before `decode`, and route `swagger` 2.x.
- `crates/import/src/openapi.rs`: expose `from_value`.
- **Tests that pin contracts this phase changes and must be updated:**
  - `crates/import/tests/detect.rs:133-150` (swagger rejected / HAR unknown).
  - `crates/import/tests/acceptance_m4/detect.rs:60`.
  - `crates/import/tests/acceptance_m4/openapi.rs:223` (still valid if it checks `openapi::parse`, but it calls `detect`).
- `crates/engine/src/import.rs`: bulk/dir preview. `crates/engine/src/export_collection.rs` `render`: new match arms and masking of collection/folder headers. `crates/engine/src/error.rs`: new codes, plus Fluent en/vi keys.
- `app/src-tauri/src/commands/{import,collection}.rs`: new bulk command, going through `collect_commands!` → `build.rs COMMANDS` → capability → `tests/contract.rs`.
- `ImportDialog.svelte` (multi/dir picker and drag-drop), `docs-view.ts` (format picker).
- `crates/cli/src/main.rs` (`ImportArgs`, `export_ids`, `export`).

## Open decisions
1. **Bruno scope.** Options: `.bru` only, `.bru` plus OpenCollection YAML, or also Bruno JSON export. → Recommended: `.bru` folders plus single `.bru` files now, with OpenCollection deferred in a note.
2. **Bruno API shape** under the pure-crate rule, since `parse(format, bytes)` takes one buffer. → Recommended: `bruno::parse_collection(&[(rel_path, bytes)])`, fed by the engine walking the directory; `parse(Bruno, bytes)` handles a single `.bru` request.
3. **Bulk preview DTO.** → Recommended: one merged `Pending`, plus `ImportPreview.files: Vec<{name, format | error}>`, keeping `format` as the first file's format.
4. **HAR import grouping.** → Recommended: one collection named after the file, folders by host, responses become `Example`s, pseudo-headers dropped with a warning.
5. **HAR export values.** → Recommended: unresolved `{{var}}` plus masking, matching the Postman export; inherited headers and auth folded in; examples as the response, otherwise status 0 and timings 0.
6. **OpenAPI export.** → Recommended: 3.0.3 YAML, `{{baseUrl}}` → `servers`, top-level folder → tag, `:p` → `{p}`, a JSON body as `example` (no schema inference), duplicate method+path warned and the first kept.
7. **Swagger 2.** → Recommended: convert to OpenAPI 3 and reuse the M4 Parser, rather than writing a second parser.

---
I could not run tests, builds or git; every finding comes from reading code and two web lookups (Bruno's docs and docs.rs).