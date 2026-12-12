# sendrook-model

Plain data types shared by every crate (no IO, no async). Persisted structs keep unknown keys in `#[serde(flatten)] extra: Extra`; IPC types derive `specta::Type` behind the `specta` feature (bindings: [app.md](app.md)).

## Features
- `specta`: TypeScript bindings for the app.
- `gen`: fresh ids (`Id::new`, `Default for Id`) through ulid's `std` feature (rand). Without it `Id` only parses, compares and (de)serializes — `Serialize`/`Deserialize` for `Id` are hand-written so they need no ulid `serde`/`std`. `sendrook-template` depends on the model **without** `gen` so it stays free of RNG. `gen` is enabled in the normal dependencies of workspace, import, engine and app (`app/src-tauri`); http, cli and template enable it only in their `[dev-dependencies]` (tests mint ids), i18n not at all. The template purity check (`ac08_b_template_is_pure`) uses `cargo tree -p sendrook-template` per package, because `cargo metadata` unifies features across the workspace and would blame template for `gen`.

## Request side
| Type | Notes |
|---|---|
| `Workspace` | settings, `collections`, global `variables: Vec<Variable>`, `environments: Vec<Environment>`, `examples` (not serialized: loaded from files) |
| `Collection` / `Folder` | `description`, `variables`, inherited `headers: Vec<KeyValue>`, `auth` (default `Inherit`), `scripts`, `items` |
| `Request` | method, `url` (no query), `params`, `headers: Vec<KeyValue>`, `body`, `auth`, `scripts`, `settings`, `description` |
| `Scripts` (`scripts.rs`) | `pre_request`, `post_response` (each written only when non-empty), `postman_events` (Postman events of other kinds, kept verbatim); `is_empty`, `block_count` (non-empty blocks), `from_postman_events` (Postman `event[]` → typed + the unknown events; `exec` arrays joined by `\n`, events of one kind joined in order), `to_postman_events`. Hand-written lenient `Deserialize`: a map → typed, a Postman event array → `from_postman_events`, anything else → serde error (so M4 files and old history rows with `scripts: [events]` still read) |
| `KeyValue` | `key`, `value`, `enabled` (written only when `false`), `description?` |
| `Auth` (`auth.rs`, tag `type`) | `Inherit` (default, not written) / `None` / `Basic` / `Bearer` / `ApiKey` (`AuthPlacement` header\|query) / `Digest` (`DigestAlgorithm`) / `Oauth2` (`OAuth2Grant`, `OAuth2ClientAuth`) / `AwsSigv4` / `Jwt` (`JwtAlgorithm`, `secret` / `private_key` / `key_path`) / `Oauth1` (`OAuth1Method`, `OAuth1Placement`); every struct keeps `extra`. Auth fields are interpolated with the request's scopes (template field `auth.<key>`) |
| `Variable` | `key`, `value`, `enabled` (only when `false`), `prompt` (only when `true`; `value` is then the prompt default), `secret` (only when `true`; the value lives in the secret store, files and DTOs carry `""`), `description?` |
| `Environment` | `id`, `name`, `variables` (one `environments/<slug>.env.yaml` file) |
| `LocalState` (`.sendrook/local.yaml`) | `active_env` (workspace-wide), `windows` per window key |

## Send side
- `ResolvedRequest`: what the transport gets — variables interpolated, inheritance applied, disabled rows dropped. `headers: Vec<ResolvedHeader { name, value, origin }>`: inherited container rows first, then the request's. `auth: WireAuth` (`None` / `Digest` / `AwsSigV4`): the auth http must compute per hop; every other auth type is already in `headers`/`params`. `WireAuth` is never serialized and its `Debug` prints secrets as `***`.
- `SentRequest`: what was really written, built by `sendrook-http` after the exchange. `headers: Vec<SentHeader { name, value, origin }>` in wire order, auto headers (`HeaderOrigin::auto()`) included. A `ResolvedRequest` is the plan, a `SentRequest` the record; the Sent tab and the console show the latter.
- Scripts on the send side: `TestResult { name, passed, error, source: TestSource (script|assertion), owner, elapsed_us }`; `ConsoleScriptLog { level, text, elapsed_us }`; both in `ExecutionResult::Completed` (engine), `ResponseView.tests` / `script_logs`, `ConsoleEntry.script_logs`, `HistoryEntry.tests` / `script_logs`. `SendContext.untrusted_scripts: UntrustedScripts (ask|skip|run)`, default `skip`. `SendContext.data: Variables` (data row, `#[serde(default)]`) and `SendContext.iteration: Option<IterationInfo { index, count }>` (`None` outside a run → scripts see iteration 0 of 1) are set by the collection runner only.
- Trust (`scripts.rs`): `UserSettings.trusted_workspaces: Vec<TrustedWorkspace { id, root, trusted_unix_ms }>`, `WorkspaceTrust { state: TrustState (trusted|unknown|denied), census: ScriptCensus { total, collection, folders, requests }, origin: TrustOrigin (git|folder) }`, `TrustDecision (trust|deny|revoke)`. `ItemConfig.scripts` carries the scripts of a collection/folder.
- `HeaderOrigin { kind: HeaderOriginKind (collection|folder|request|auto|auth|cookie_jar), id?, name? }` travels with each header from the merge to the wire. `auth` = header generated from the effective auth (id/name = the item that owns it), `cookie_jar` = `Cookie` from the jar (`HeaderOrigin::cookie_jar()`). Never infer it later from the header name or the current tree.

## Variables + templates
- `VarScopes`, lowest precedence first: `global` < `collection` < `folders` (outer → inner) < `environment` < `env_file` < `prompt` < `overrides` < `data` < `local` (`data` = `SendContext.data`, the data row of a collection run; `local` is always empty in `VarScopes` — script locals live in the script job). `VarLayer` names the layer of a winning definition.
- `TemplateIssue { field: TemplateField, start, end, diagnostic }`: `TemplateField` = `Url`, `Param|Header|Form|Multipart { index, part: KvPart }`, `Body`, `BinaryPath`, `Auth { key }` (warning field `auth.<key>`). Spans are UTF-8 bytes inside Rust; DTOs sent to the UI carry UTF-16 code units (`utf16_span`). Plaintext-secret findings (`secret.plaintext`) use the same type.
- Editor/IPC DTOs: `VariableContext { request_id, revision, variables: Vec<VariableInfo>, requests, issues }` (`VariableInfo.value` is `None` for prompt and secret variables; `VariableInfo.secret`), `EnvironmentSnapshot { environments, globals, active, revision }`, `ItemConfig { id, variables, headers, auth, revision }`, `InheritedHeader { name, value, origin, state: InheritedState (active|overridden|suppressed) }`, `PromptField { key, default, description }`.
- `WorkspaceEvent` carries `active_env` and `vars_revision` besides the tree diff.
- `RequestEdit::Auth(Auth)` replaces a draft's auth.

## Auth, secrets, network (M3B)
- `InheritedAuth { auth, owner: Option<HeaderOrigin> }`: the effective auth of a request (never `Inherit`) and the container it comes from (`None` = the request's own or none).
- `SecretScope` (tag `type`): `Globals | Environment { id } | Collection { id } | Folder { id } | ClientCert { host } | Proxy { host }` — where a secret lives (store keys: [engine.md](engine.md#auth-secrets-oauth2-cookies-network)).
- `TokenInfo { token_type, scope, expires_at, has_refresh }` (never the token), `OAuth2Flow { flow_id, authorize_url, user_code, verification_uri, interval_secs }`.
- `UserSettings.network: NetworkSettings { proxy_mode: ProxyMode (off|system|env|manual|pac; default system), proxy_url, no_proxy, pac_url, ca_cert_paths, client_certs: Vec<HostClientCert { host, cert_path, key_path? }>, extra }` (`network.rs`). Proxy password and PKCS#12 passphrase are never here (secret store). Tree-level `settings.proxy` / `client_cert` still win per request.
- Cookie jar view: `CookieRow { domain, path, name, value, expires, secure, http_only, same_site, host_only, persistent }`, `CookieSnapshot { revision, cookies }`. `cookie::{CookieInfo, parse_set_cookie}` stays display-only (response cookies, examples); the jar itself is `sendrook_http::CookieJar`.
- Codes added with these types (all in engine `ERROR_CODES` / `WARNING_CODES`): `vars.secret_unavailable`, `vars.secret_in_file`, `secret.plaintext`, `secret.locked`, `secret.store_unavailable`, `auth.*` ([auth.md](auth.md)).

## Import / export (`interop.rs`)
- `ImportFormat` (`PostmanCollection | PostmanEnvironment | PostmanGlobals | Insomnia4 | Insomnia5 | OpenApi3 | Curl | Bruno | Har | Swagger2`; serde snake_case, so `OpenApi3` → `open_api3`), `ImportBatch { id, inputs, sources, secret_names, warnings }` (`id` names the pending batch, `inputs` = paths given or 1 for text, batch warnings carry a `file` arg), `ImportSource { path, name, files, format, error, items, examples, scripts, secrets, warnings }` (exactly one of `format` / `error`; `files` = `.bru` count of a Bruno folder, 1 for a file, 0 for text), `ImportItem { key, kind, name, rename, folders, requests, variables, included_default }` (`key` opaque, unique in the batch, only sent back in `import_commit`'s `include`), `ImportItemKind` (`Collection | Environment | Globals`), `ImportReport { created, environments, tree, warnings }`.
- `SnippetLang` (12 languages, `ALL`, `id()` = serde name, e.g. `rust-reqwest`), `Snippet { text, warnings }`; `ExportFormat` (`Postman | Har | Openapi3`; serde `postman` / `har` / `openapi3`), `Exported { text, warnings }`, `ExportSaved { path, bytes, warnings }`.
- Import/export warnings are plain `Diagnostic`s whose `location` arg points at the source value (AR-91); the parsed payload itself (`Imported`) is not a model type — it lives in `sendrook-import` ([import.md](import.md)).

## History (`history.rs`, `response_tools.rs`, `view.rs`)
- `HistorySettings` (`UserSettings.history`, `#[serde(default)]` + `extra`): `max_days` (30, 1–365), `max_entries` (5000, 1–50 000), `max_body_bytes` (1 MiB, 1024–10 MiB), `per_request` (10, 2–50); `validate()` → first `HistoryLimitError { field, min, max }` (code `settings.invalid_history_limit`). `UserSettings` also has `data_dir: Option<String>` (chosen data folder, `None` = default) and `pending_data_dir: Option<PendingDataDir { target }>` (move waiting for the next start; `target: None` = back to the default); both are written only when set.
- Stored sends: `HistorySummary` (list row: ids, `request_name`, environment id/name, `started_unix_ms`, `elapsed_us`, `method`, `url`, `outcome: HistoryOutcome (completed|failed)`, `status`/`reason` or `error_code`, `body_len` (before any cut), `truncated`, `redacted`, `preview`), `HistoryEntry { summary, parent_id, request, sent, request_body: HistoryBody, response: Option<HistoryResponse>, warnings }`. `HistoryBody` = `None | Text { text, truncated } | Form { fields } | Multipart { parts: Vec<HistoryPart { name, file, text }> } | File { path, size }` (file contents are never kept). `HistoryResponse` = status line, headers, `size`, `timing`, `mime` — the body is read separately.
- Queries and results: `HistoryQuery { text, request_id, before: Option<HistoryCursor { started_unix_ms, id }>, limit }` (0 = 50, max 200), `HistoryPage { entries, next, revision }`, `HistoryClearScope (workspace|all)`, `HistoryStats { entries, bytes }` (also `WorkspaceInfo.history`, `None` when history is off), event payload `HistoryChanged { workspace_id (None = several), revision }`, `HistoryOpened { draft, parent_id, view, warnings }`, `SavedAs { request_id, warnings }`.
- Data folder: `DataDirNotice { moved: Option<DataDirMoved { from, to, warnings }>, warnings }` (what start-up did, shown once).
- Response tools: `ResponseRef::History { id }` (a stored send as filter/diff source), `ResponseSource::History { history_id, truncated }` (viewer badge), `ResponseView.history_id` (the entry this response is or is recorded as; `None` when not recorded), `DiffPart (body|headers)`, `TransformView.changed_headers: Option<u32>` (set by response diffs).
- `Id::monotonic()` (feature `gen`): ids strictly increasing within the process even inside one millisecond — history entry ids sort in send order; `Id::unix_ms()` reads the ULID time (always available).

## Collection runs (`run.rs`)
All `Serialize` + `Deserialize` + `specta::Type`; flow: [../flows/run-collection.md](../flows/run-collection.md).
- Input: `RunTarget` (tag `kind`, content `id`: `workspace` | `item`), `RunOptions { context: SendContext, iterations: Option<u32>, data: Option<RunData { name, rows: Vec<Variables> }>, delay_ms, stop_on_failure, folders: Vec<String>, requests: Option<Vec<Id>> }` (`requests` in the caller's order, chosen after the `folders` filter).
- Report: `RunReport { target: RunTargetInfo { kind: RunTargetKind (workspace|collection|folder|request), id, name }, environment (name), iteration_count, data_file, data_rows, delay_ms, stop_on_failure, request_ids (planned order), started_unix_ms, finished_unix_ms, duration_us, iterations: Vec<RunIteration { index, data, duration_us, items }>, totals: RunTotals, cancelled, stopped, error: Option<Diagnostic> }`. `RunTarget::Workspace` reports the workspace id.
- `RunItem { request_id, name, path ("<collection> / <folder…> / <request>"), method, url, status, reason, elapsed_us, outcome: RunOutcome (passed|failed|error), response_headers: Vec<RunHeader { name, value }>, timing, tests, warnings, script_logs, sent, error }` — secrets masked, never a body. Only sent requests become items; the rest count in `RunTotals.skipped`.
- `RunTotals { requests, passed, failed, errors, skipped, tests, tests_passed, tests_failed }` (`skipped` = planned − `requests`).
- `RunEvent` (tag `kind`, snake_case): `Started { total }`, `RequestStarted { iteration, index, request_id, name }`, `RequestDone { iteration, index, item }`, `IterationDone { iteration }`, `Finished { totals, cancelled }`.

## Want to change X → touch
| Want | Change |
|---|---|
| New persisted field | field with `#[serde(default, skip_serializing_if …)]`, keep `extra`; file mapping in [workspace.md](workspace.md); bump the format only when used |
| New variable layer | field on `VarScopes` + `VarLayer` → `winners` in `sendrook-template` → engine `scopes` / `row_layers` ([template.md](template.md), [engine.md](engine.md)) |
| New header origin kind | `HeaderOriginKind` → producer in engine/http → `originLabel` (UI) + `sent.ftl` |
| New template field | `TemplateField` → template `Ctx::request` → engine `field_text` (UTF-16 conversion) |
| New auth type | `Auth` variant + struct (keep `extra`) → [auth.md](auth.md) "New auth type" row; format 4 is already raised by any auth other than `Inherit`/`None` |
| New run option / report field | `RunOptions` / `RunReport` / `RunItem` in `run.rs` (+ re-export in `lib.rs`) → engine `run_collection` ([engine.md](engine.md#collection-runner--reports)) → serde pins in `tests/model_serde.rs`; `sendrook.run/1` consumers read the serde names, so rename only with a new schema version |
| New script block kind | field on `Scripts` (+ `is_empty`, `block_count`, both Postman converters) → YAML in [workspace.md](workspace.md) → engine `Blocks::of` + trust census ([engine.md](engine.md#scripts--workspace-trust)) |

## Traps
- A crate that calls `Id::new` without enabling `gen` fails to compile only in a build where no other member enables it (features unify in a workspace build): add `gen` to the crate's own dependency line.
- `CURRENT_FORMAT_VERSION` (highest version read/written, 5 since M5A: scripts) lives here; when a feature raises the manifest version is decided in `sendrook-workspace`. Raising it means updating the pins in `crates/model/tests/m2_model.rs` and the tests that use "one above current" as too new.
- Adding a field to `Collection` / `Folder` / `Request` breaks every struct literal without `..` across engine/import/cli/app/tests; count them before adding. Same for `SendContext` (app `commands/request.rs`, CLI `send_context` / `prepare`, engine `export.rs` / `send.rs`, many tests).
- `WireAuth` and the secret-carrying auth structs must never reach a log or error text; `WireAuth` has a masking `Debug`, the console masks generated auth values through the send's secret list (engine).

## Verify
`cargo test -p sendrook-model` (`--test m3_model --test model_serde --test m2_model --test m3b_model --test m4b_model --test scripts_types --test edit_scripts`).
