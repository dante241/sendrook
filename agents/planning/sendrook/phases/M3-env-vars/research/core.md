# M3 backend research

## Findings

### 1. Current model versus planned model
- `Request` (`crates/model/src/lib.rs`) has `id`, `name`, `method`, `url`, `params`, `path_params`, `headers`, `disabled_auto_headers`, `body`, `auth`, `settings`, `description`, `extra`. No variable fields or request-kind field yet.
- `KeyValue` (same file) is `{ key: String, value: String, enabled: bool, description: Option<String>, extra: Extra }`; `enabled` defaults true. Request headers/params/path params are ordered `Vec<KeyValue>`, not maps. Disabled rows currently disappear during resolution.
- `Collection` / `Folder` (same file) have id/name/auth/settings/description/items/extra; neither has variables or inherited headers. `Workspace` has id/name/format_version/settings/collections/examples/extra; no globals or environments.
- `Auth` (same file) is exactly `Inherit` (default) or `None`; Basic/Bearer/etc. are architectural plans, not implemented types. Current `resolve` never applies auth. M3 can establish inheritance/interpolation seams, but interpolation of credential fields cannot be implemented against nonexistent variants; coordinate that concrete behavior with M3B rather than claiming it exists.
- `ResolvedRequest` (`crates/model/src/resolved.rs`) contains method/url, enabled params/headers as `Vec<(String,String)>`, disabled_auto_headers, ResolvedBody, EffectiveSettings. No auth, variable context, diagnostic field, or provenance. Its comment promises variables/inheritance applied, but current implementation only resolves settings/path params/files and enabled rows.
- `SentRequest` (`crates/model/src/response.rs`) contains method/final URL/version/exact wire header pairs/body_size. No header-source metadata.
- No `Environment`, `Variable`, or `VarScopes` implementation was found: graph search followed by literal search across `crates` and `Cargo.toml`. Directory listing and root manifest confirm only model/workspace/http/import/i18n/engine/cli; neither `sendrook-template` nor `sendrook-store` exists.
- `Diagnostic` (`crates/model/src/diagnostic.rs`) is `{ code: String, args: BTreeMap<String,String>, message: String }`, with `new` and chainable `arg`; suitable for undefined-variable warnings, but editor spans need a separate typed result.

### 2. Persistence and local state
- ARCHITECTURE §4 prescribes `environments/dev.env.yaml`, `prod.env.yaml` (not bare `<name>.yaml`), collection metadata `_collection.yaml`, folder metadata `_folder.yaml`, and `.sendrook/local.yaml` for active env/tabs/personal variable overrides. §3 explicitly gives folder variables even though §4's folder comment omits them. Globals' exact persisted field/file and `.env` parsing semantics are not specified there.
- Actual `ManifestFile` (`crates/workspace/src/lib.rs`) persists id/name/format_version/settings/order/extra. `NodeFile` persists id/name/auth/settings/description/order/extra for both collection and folder. Add typed metadata in BOTH model and disk structs/conversions; changing only `Collection` will not persist it.
- `MANIFEST`, `COLLECTION_META`, `FOLDER_META`, `REQ_EXT`, `LOCAL_DIR`, `LOCAL_FILE` match the prescribed request/container/local layout. There are no environment file constants, loader, or saver branches yet.
- `LocalState` (`crates/model/src/tree.rs`) ALREADY contains `active_env: Option<Id>` at workspace scope, plus legacy tabs, `windows: BTreeMap<String,WindowLocalState>`, and flattened extra. No typed personal-variable overrides. `migrate_legacy` moves tabs into `windows["main"]`, not env selection.
- `read_local` / `write_local` (`crates/workspace/src/lib.rs`) and `Engine::window_local` / `set_window_local` (`crates/engine/src/settings.rs`) are existing local-state persistence seams. Preserve active_env on every window update; environment selection must be shared across windows, not another per-window setting.
- `ensure_gitignore` currently adds ONLY `.sendrook/`; it exits once that line exists. Root workspace `.env` needs a separate independently ensured ignore rule; merely changing the constant would regress existing workspaces.
- `Loader::read` records fingerprints, `Loader::items` honors parent order then scans extras, `Loader::claim` handles duplicate ids. `FileIndex` owns tracked files and manifest version; `changed_on_disk` feeds engine refresh/conflict handling.
- `save` / `Plan::node` plan moves, delete only owned removed files, then `write_if_changed` → same-directory temp/fsync/rename via `write_atomic`. This is per-file atomicity, not a transactional multi-file commit. Environment files must join ownership/fingerprinting/rename/delete logic rather than use a separate ad-hoc writer.
- `Extra = serde_json::Map<String,Value>` and `#[serde(flatten)]` preserve unknown data keys on model/container/request/local structs. This is semantic unknown-field preservation, not a YAML concrete-syntax/comment-preserving editor. New typed keys must not also remain duplicated in `extra`.
- Workspace map documents deterministic byte-identical re-save, property round-trip, and unknown example fields. `CURRENT_FORMAT_VERSION = 2`, creation starts at 1; examples raise version to 2 and never lower it. New env files are not safe for an old writer to ignore silently: adopt feature-triggered format version 3 for M3 metadata, with new-reader support for v1/v2 and old-reader read-only protection.

### 3. Send pipeline and response ownership
- `Engine::execute(&self, id: Id, cancel: CancellationToken) -> Result<ExecutionResult,EngineError>` and `send_for_tab` converge on `Engine::run` (`crates/engine/src/send.rs`). `execute_blocking` wraps execute and refuses invocation inside an async runtime.
- `run` snapshots user settings, locks session, calls private `resolve`, releases session, starts console entry with warnings, checks referenced file containment on blocking pool, calls `sendrook_http::send`, then finishes console and returns response/sent/warnings. Cancellation returns `ExecutionResult::Cancelled`.
- `resolve(session: &Session, id: Id, user: &RequestSettings) -> Result<Resolved,EngineError>` selects draft-or-saved request (`current`), merges user/workspace/collection/folder/request settings, materializes enabled body rows and root-relative files, fills path parameters, and copies enabled headers/params. `locate` / `find_in` return merged settings, NOT ancestors/auth/header/variable scopes.
- Insert inherited-header composition and interpolation before enabled rows become wire pairs, before root-relative file joining/check_files, and before console.begin. Expand the traversal once to collect ancestor scopes/settings instead of traversing independently per variable/header.
- ARCHITECTURE §5 requires pre-script → template → inherited auth → cookies → HTTP → post-script → history. M3 should occupy the template/inherited-header portion and establish a prepared-request boundary; do not add scripts/auth implementations/cookies/proxy/keychain work. AR-31 is global < collection < folders outer-to-inner < environment < data < local.
- `auto_headers` and `export_curl` also invoke private `resolve`. They must use the same pure preparation logic, but must never trigger prompt dialogs, dependency resends, or fresh send-side effects just to render/export a preview.
- `ResponseStore` / `ResponseSnapshot` (`crates/engine/src/response.rs`) exist IN engine. Store is tab-keyed current+previous snapshots; snapshots contain request_id (currently explicitly unused), status/reason/header pairs/version/body/wire, but no completion timestamp/environment key.
- `send_for_tab` builds snapshots AFTER `run`; CLI `execute` never inserts one. Two successful later sends or tab close release a snapshot; failed/cancelled sends do not rotate. `Drop for ResponseSnapshot` deletes owned spill files after the last Arc reader.
- Therefore current store is NOT a latest-response-per-request store for UC40. Populate a request-keyed live-response cache on the common successful `run` path, independent of tab rotation; use completion age and execution context. Do not use redacted/truncated ConsoleStore or persisted examples as chain inputs.
- Ownership is the critical cutover: current CLI consumes raw `Response` and deletes its spilled body (`write_response`), while GUI transfers body ownership into snapshot. A shared cache cannot shallow-clone a file path then let CLI delete it. Move response body ownership into one Arc snapshot/owner used by CLI, GUI, and chain cache; update all consumers together and avoid copying whole bodies.
- `request_headers` / `exchange` (`crates/http/src/lib.rs`) build auto rows before user rows and return `ex.sent_headers` from the final hop. Provenance must survive auto headers, duplicate headers, redirect stripping/rewrites and HTTP/2 casing; guessing source afterward from header name alone is incorrect.

### 4. CLI contracts and exits
- `Command::Send` (`crates/cli/src/main.rs`) currently accepts positional file, `-i/--include`, `--timing`; `command` adds global `--lang`, help/version and localized help from `cli.ftl`.
- `send` calls Engine::new → open_request_file → execute_blocking. It currently discards both sent metadata and warnings (`Completed { response, .. }`). Add translated warning emission to stderr, preserving response bytes alone on stdout.
- `main`: success 0; Engine and output failures 1; cancellation 130. Clap exits on argument errors (conventional 2). There is no dedicated strict/HTTP-status failure code; a received non-2xx response is not itself an engine failure.
- Add repeated `--var KEY=VALUE`, optional `--env NAME_OR_ID`, optional `--env-file PATH`, boolean `--strict` to Command::Send and localized `command` help. Split override at first `=`; permit empty values, reject empty key/missing separator. Last duplicate override wins. Parse user-facing env selector once to stable Id; ambiguous names must error, not pick first.
- CLI must pass options through engine, NOT depend directly on workspace/template/store. `crates/engine/tests/layering.rs::allowed` currently permits CLI/app only engine+model and rejects unknown workspace crates. Add template to matrix (and pure-runtime ban); amend mirrored acceptance layering tests too.
- Recommend strict resolution warning failure BEFORE transport (exit 1), rather than sending a side-effecting request and only changing exit status afterward. Keep token text plus warning in non-strict preparation; a malformed unresolved URL/header may still be rejected by transport, so expose warnings on the error/console path as well.

### 5. Existing JSONPath/jq
- `Engine::response_filter(job: Id, source: ResponseRef, spec: FilterSpec) -> Result<Option<TransformView>,EngineError>` (`crates/engine/src/transform.rs`) resolves snapshot/example, rejects non-text, runs work off async thread, and produces a paged display document. Not a scalar template-value API.
- Private `json_path(snapshot: &ResponseSnapshot, expression: &str, deadline: Instant) -> Result<Vec<u8>,EngineError>` uses `serde_json_path::JsonPath`, reads/parses the entire body, queries `.all()`, serializes a pretty JSON ARRAY, then checks deadline. Reuse the parser/query dependency, not its display serialization or whole-body-per-reference work.
- Chain extraction should parse a body once per snapshot per preparation, select JSON values, and define zero/multiple result behavior explicitly. Suggest exactly one result for scalar interpolation; strings unquoted, other JSON compact; missing path warning, multiple matches diagnostic unless explicit array selection.
- jq uses jaq in an isolated worker, with cancellation/deadline/process environment isolation. UC40 asks JSONPath/header/status, not jq chaining: no new jq worker path is needed. CLI main currently does NOT call run_worker_if_requested, unlike app main; routing chain extraction through jq would introduce an avoidable worker integration problem.

### 6. Tests and commands (not executed in this investigation)
- Model: `crates/model/tests/model_serde.rs`; workspace: `workspace_fs.rs`, `roundtrip_prop.rs`, `save_faults.rs`, `local_state.rs`, `watch.rs`, `examples.rs`. Extend seeded/proptest fixtures for new metadata, absent defaults, nested extra preservation, and byte-stable second save.
- Engine: `execute.rs`, `send_m1.rs`, `path_outside.rs`, `settings.rs`, `watch.rs`, `response_store.rs`, `snapshots.rs`, `transform.rs`, `console.rs`, `window_local.rs`, `layering.rs`, `i18n_codes.rs`; performance budgets in `perf_*` are release-gated.
- CLI uses assert_cmd/predicates/tempfile; feature-gated `acceptance_m1` in cli and engine is configured via explicit Cargo `[[test]]` paths to `tests/acceptance_m1/main.rs`.
- Actual M2 Rust acceptance location is `app/src-tauri/tests/acceptance_m2/`, NOT a root `tests/acceptance/m2`: main harness uses real engine/local HTTP plus Tauri MockRuntime, tests named by proven behavior, clause map in phase plan. UI has its own `app/ui/tests/acceptance/` tree.
- Targeted commands: `cargo test -p sendrook-model`; `cargo test -p sendrook-workspace`; `cargo test -p sendrook-engine`; `cargo test -p sendrook-cli`; `cargo test -p sendrook-http` when provenance changes transport. For new template crate: `cargo test -p sendrook-template` after registration.
- Existing acceptance commands: `cargo test -p sendrook-engine --features acceptance --test acceptance_m1`; same for sendrook-cli; `cargo test -p sendrook-app --features acceptance --test acceptance_m2`. M3 needs a new explicitly registered acceptance target, not an assumed existing command. Full policy gate: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --all-features -- -D warnings`, `cargo test --workspace`, release all-features acceptance/perf, and cargo deny (main agent runs).

## Proposed insertion points / contracts

These are proposed API contracts, not present implementations. Keep IO/randomness/time/prompt orchestration in engine and template pure.

```rust
// model (persisted types derive serde/specta; add flattened Extra to each)
pub struct Environment { pub id: Id, pub name: String, pub variables: Vec<Variable>, pub extra: Extra }
pub struct Variable { pub key: String, pub value: String, pub enabled: bool,
    pub source: VariableSource, pub description: Option<String>, pub extra: Extra }
pub enum VariableSource { Literal, OsEnv { name: String }, Prompt }
// Workspace: global_variables, environments; Collection/Folder: variables, headers.
// LocalState: variable_overrides; retain existing active_env.
pub type Variables = BTreeMap<String, String>;
pub struct VarScopes<'a> { pub global: &'a Variables, pub collection: &'a Variables,
    pub folders: &'a [Variables], pub environment: &'a Variables,
    pub data: &'a Variables, pub local: &'a Variables }
pub enum EnvironmentSelection { Active, None, Id(Id) }
pub struct SendContext { pub environment: EnvironmentSelection, pub overrides: Variables,
    pub env_file: Option<PathBuf>, pub prompt_values: Variables, pub strict: bool }
pub enum HeaderSource { Collection(Id), Folder(Id), Request(Id), Automatic }
pub struct SourcedHeader { pub name: String, pub value: String, pub source: HeaderSource }
pub struct TemplateIssue { pub field: String, pub start: u32, pub end: u32, pub diagnostic: Diagnostic }
pub struct TemplateResolution { pub request: Request, pub issues: Vec<TemplateIssue> }
// template: explicit supplied inputs keep this crate free of IO, time and RNG.
pub fn resolve(request: &Request, scopes: &VarScopes<'_>,
    values: &TemplateValues) -> TemplateResolution;
pub fn analyze(request: &Request, scopes: &VarScopes<'_>) -> Vec<TemplateIssue>;
// TemplateValues: occurrence-keyed dynamic values + extracted response values,
// prepared by engine; compiler exposes required dynamic/response expressions.
// Engine methods: migrate existing callers, not a second send pipeline.
pub async fn execute(&self, id: Id, context: SendContext,
    cancel: CancellationToken) -> Result<ExecutionResult, EngineError>;
pub async fn send_for_tab(&self, tab: &str, id: Id, context: SendContext,
    cancel: CancellationToken) -> Result<Option<ResponseView>, EngineError>;
pub async fn select_environment(&self, id: Option<Id>) -> Result<(), EngineError>;
pub async fn prepare_send(&self, id: Id, context: &SendContext)
    -> Result<SendPreparation, EngineError>;
// SendPreparation exposes unresolved prompt keys + issues without networking;
// actual execute revalidates captured context and performs dependency policy.
```

- Prefer a pure template result with diagnostics over ROADMAP's stale `resolve(&Request,&VarScopes)->ResolvedRequest`: file-root resolution/effective settings/auth/header origins require engine inputs not represented by those two arguments. Record the revised export explicitly for M4/M5, including the data and folder scopes missing from ROADMAP shorthand.
- Recommended persisted placement: workspace globals in `ManifestFile.global_variables`; collection/folder variables+headers in `NodeFile`; environments in `environments/<slug>.env.yaml`; personal overrides in LocalState; workspace `.env` as external source, never folded into shared YAML. Register environments in loader/index/save/watch/read-only behavior.
- Source placement proposal: `.env` supplies defaults to the environment layer; selected env enabled literals/source bindings override it; explicit `--env-file` overrides those environment values; personal local overrides then prompt answers then `--var` occupy local layer, with `--var` highest. OS env is opt-in per `VariableSource::OsEnv`, NOT an automatic import of the process environment. This is a proposed policy requiring plan approval, not an existing contract.
- Header merge proposal: case-insensitive keys for cross-level override; preserve casing/order/duplicates within the winning level. A disabled child row is a tombstone suppressing ancestors, not simply an ignored row. Keep auto-header disabling distinct. Attach sources to actual emitted headers through transport, with one origin per wire row; update SentRequest and all constructors/console/UI bindings.
- Chain cache proposal: `LatestResponse { snapshot: Arc<ResponseSnapshot>, completed_at: Instant }` keyed by request Id plus effective environment/context identity. Keep engine-local (not global shared console), invalidate on workspace replacement. Resolve names unambiguously within current collection first, reject ambiguous names, support stable request-id references. Define rename behavior in grammar/UX.
- Dependency policy: `DependencyPolicy { resend_missing: bool, max_age: Option<Duration> }`; `None` means no age-triggered resend. Build/validate dependency graph, reject cycles with paths, deduplicate dependencies per send, propagate cancellation and same env/overrides, and invoke the common pipeline. Never hold session mutex while sending/prompting. Cache only completed live responses; classify HTTP error statuses explicitly rather than silently treating every 500 as a valid token source.
- Editor analysis must share template tokenizer/grammar with execution, preserve unknown `{{x}}`, and return field+range for each issue. Choose/document UTF-8 byte offsets versus JS UTF-16 offsets and convert at the boundary. Preview must not consume randomness; generate UUID/timestamp/randomInt only for a real execution and make test values injectable. Specify randomInt range and timestamp units (suggest Postman-compatible 0..=1000 and Unix seconds).

## Risks/traps
- ROADMAP M3 exports still include auth/cookie/store promises from before the split; ARCHITECTURE §3/§10 includes secret persistence. Do not implement plaintext `secret: true` values just to satisfy the sketch: secrets/keychain/auth belong to M3B, while M3 must not claim credential interpolation coverage prematurely.
- Header tombstones vanish if current enabled-only filter runs first. Provenance by name loses duplicates and redirected wire changes. New fields affect constructor literals, import/export, auto_headers, console redaction, and generated bindings.
- Undefined substitutions in URL authority/header syntax can fail transport even in non-strict mode; never substitute empty string or silently drop those rows. Strict preflight must cover dependencies before initiating avoidable network side effects.
- `.sendrook/` is watcher-ignored; active-env/local overrides require explicit engine events. Workspace `.env` changes need a reload/event path even though values do not enter shared Workspace YAML. Env-only changes must trigger useful notifications, not merely an empty changed-id list.
- No IO under session lock; no OS env mutation (`set_var`) in the multithreaded Rust 2024 process. Read selected keys into execution context; subprocess-isolate environment-dependent tests.
- Response cache must be independent of tab lifetime yet bounded and released on close/reopen; avoid caching full JSON and byte copies permanently. Body spill ownership and concurrent sends completing out of order need tests. Stale result from a prior environment must not satisfy a new-context dependency.
- New source values can contain sensitive data despite M3B deferral; diagnostics show keys/locations, never resolved values, and existing console redaction must remain intact. Do not add environment contents to debug logs or export metadata.
- Minimum acceptance matrix: full precedence (including folders/data/local), disabled vars, empty values, undefined retention+warning/strict no-network, URL/query/form/multipart interpolation, dynamic syntax, Unicode span mapping, inherited header override/disable/duplicates/provenance, env persistence/watch/version/unknown keys, prompt cancel/noninteractive CLI, .env gitignore, chain JSONPath/header/status/missing/stale/cycle/ambiguity/context isolation, CLI flags/exits/stdout/stderr, and spill-file lifetime across cache/tab/CLI consumers.

## Bổ sung bản đồ
- Add `docs/knowledge/modules/model.md`: `Request`, `KeyValue`, `Auth` currently only Inherit/None; ResolvedRequest versus actual SentRequest; typed variables/environments after M3. Link it from INDEX.
- Update workspace map: “add env → Environment/Workspace → ManifestFile/NodeFile → Loader/Plan/FileIndex → watch::merge”; document `.env` ignore independently of existing `.sendrook/`, active_env workspace scope, feature-triggered format bump, unknown-key versus YAML-comment distinction.
- Update send-flow map: “interpolation → ancestor scopes from locate/find_in → pure template resolve/analyze → inherited header rows → path validation → transport”; list auto_headers/export_curl as side-effect-free consumers, not just execute/send_for_tab.
- Update engine map: “chain → request/context-keyed latest cache in run → shared ResponseSnapshot ownership → dependency DAG → normal run”; explicitly contrast with current tab-keyed ResponseStore and document completion-age/cancellation/eviction behavior.
- Add header recipe: “source attribution → SourcedHeader/HeaderSource → HTTP request_headers/exchange → SentRequest → ConsoleStore redaction/budget → Sent tab”; warn never infer per-row provenance by name after sending.
- Add CLI recipe: “new flag → Command::Send → localized command → SendContext → engine preparation/run → stderr Diagnostic translation”; record current exits 0/1/130, clap syntax 2, and current warning-discard bug.
- Update response-tools map: `json_path` is a display-array serializer with whole-body parsing, not scalar extraction; reuse serde_json_path beneath both features, keep JSON extraction and paged viewer formatting separate.
- Add test map: feature-gated Cargo acceptance registrations, actual M2 path under app/src-tauri, behavior names + phase clause maps, localhost fixtures, and release-only performance budgets.
