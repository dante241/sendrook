# M3B research — secrets (UC12, UC44, AR-80, AR-83)

Scope: secret variables in the OS keychain (UC12), plaintext-secret leak warning + 1-click convert (UC44), masking rules (AR-80, AR-83). Research only; anchors are symbol names.

## 1) Current state

### Model (`crates/model/src/vars.rs`)
- `Variable { key, value, enabled, prompt, description?, extra }` — **no `secret` flag**. `prompt` is the closest analogue (value = default, never substituted by template, recorded in `References.prompts`). ARCHITECTURE.md §model already sketches `Variable { …, secret: bool, … }`.
- `Environment { id, name, variables, extra }`; `Workspace { id, …, variables (globals), environments }`; `Collection`/`Folder.variables`.
- `VarScopes` layers: `global < collection < folders < environment < env_file < prompt < overrides < data < local`.
- `VariableInfo { name, layer, value: Option<String>, prompt }` — `value` is `None` only for prompt rows. `VariableContext`, `EnvironmentSnapshot { environments, globals, active, revision }`, `ItemConfig { id, variables, headers, revision }` all carry raw values to the UI.
- `SendContext { environment, env_file_vars, overrides, prompt_answers, strict }`.
- `bindings.ts` already splits `Variable_Serialize` / `Variable_Deserialize` (specta), so a serialize-side omission is expressible.

### Workspace (`crates/workspace/src/lib.rs`)
- Variables are serialized verbatim with serde into `workspace.yaml` (globals, `ManifestFile`), node files (`NodeFile` container vars) and `environments/<slug>.env.yaml` (`Plan::environments`). `VARS_FORMAT_VERSION = 3`, raised only when used (`uses_vars`). Unknown keys survive via `extra`.
- `GITIGNORE_LINES = [".sendrook/", ".env"]` — `.sendrook/` is already ignored, so an age fallback file there never reaches git.
- `.sendrook/local.yaml` (`LocalState`) holds no values.

### Engine
- `vars.rs::scopes` clones every layer into `VarScopes`; `interpolate` → `Interpolated { request, origins, warnings, secrets }`. `secrets` today = values inserted from `process.env`/`.env` + `ctx.prompt_answers` (**not** environment/global values).
- `send.rs::resolve` → `Resolved { request, warnings, workspace_cert, name, secrets, template }`; `send_one` passes `secrets` to `ConsoleStore::begin`; HTTP errors go through `Template::hide_values` (error args carry the template text, never values).
- `console_redact.rs`: `MASK = "***"`, `HEADERS` (authorization, proxy-authorization, cookie, set-cookie, x-api-key, api-key), `QUERY` (token, access_token, refresh_token, api_key, apikey, password, client_secret), `MIN_SECRET = 3`, `Secrets::{add_value, learn, scrub, scrub_in_place, longest}`, `learn_header`, `headers()`, `url()`.
- `examples.rs::SENSITIVE` — same 6 header names as `console_redact::HEADERS`, duplicated list; `example_save(.., keep_sensitive)` strips them from the saved **response** headers (`Example` stores only the response).
- `vars.rs::variable_context` — winning rows with values (prompt rows → `None`); process.env values never included.
- `config.rs`: `environments`, `create_environment`, `save_environment`, `delete_environment`, `set_globals`, `item_config`, `set_item_config` → all through `write_vars` (CAS on `vars_revision`, `vars_event`).
- `send.rs::preview` (active env, no dynamic) feeds `auto_headers` and `export_curl` (Copy cURL → full resolved values).
- No `tracing`/`log` calls in engine/http/app today (AR-72 is future-proofing).
- `vars.rs::SendFiles` reads root `.env` (`dotenv`, `dotenv_warnings`) per call; `read_env_file` for CLI `--env-file`.

### App / CLI / UI
- Tauri `commands/env.rs`: `env_list`, `env_select`, `env_create`, `env_save(environment)`, `env_delete`, `globals_set(variables)`, `vars_context`, `item_config_*` — full `Variable` (with value) both ways.
- CLI `send`: `--env`, `--var KEY=VALUE` (→ `overrides`), `--env-file PATH` (→ `env_file_vars`), `{{process.env.X}}` from `.env`/OS env, `--strict`. Warnings printed as `[code] message` (no values).
- UI: `ManageEnvironments.svelte` (env list + `KvTable promptColumn`, globals), `ItemConfigDialog.svelte` (container vars, `KvTable promptColumn`), `KvTable.svelte` (prompt checkbox column `data-testid="kv-prompt"`, bulk text via `request_bulk_to_text`/`request_bulk_from_text` keeps `prompt` by key), `stores/env.ts`, `stores/vars.ts`, `TemplateOverlay.svelte` + `cm/variables.ts` (hover `tokenTitle` shows values from `VariableInfo.value`). Warnings render in `ResponseViewer.svelte` (`data-testid="response-warnings"`), `ConsolePanel.svelte` detail, toasts; editor template issues come from `VariableContext.issues` (UTF-16 spans).

## 2) Gaps vs scope
| Need | Missing |
|---|---|
| UC12 secret flag | `Variable.secret`; save path that never writes the value; keychain/fallback store; load into scopes at send |
| Secret value masking | `Interpolated.secrets` lacks secret var values; `EnvironmentSnapshot`/`ItemConfig`/`VariableInfo`/bulk text expose them; `export_curl` copies them; Sent tab (`ResponseView.sent`) shows them |
| Keychain key | AR-80 key `sendrook/<workspace_id>/<env_id>/<var_key>` covers env only; globals/collection/folder secrets need a scope id |
| CLI in CI | no keychain on headless Linux; no message telling which secret is missing |
| UC44 | no detector, no diagnostic code, no UI marker, no convert command |
| AR-83 export | no export exists before M4; only Copy cURL is an "export" today |
| One sensitive-name list | `console_redact::HEADERS` vs `examples::SENSITIVE` duplicated; UC44 would be a third copy |

## 3) Insertion points
- **Secret flag:** model `Variable` add `#[serde(default, skip_serializing_if = "is_false")] secret: bool` → regen bindings → workspace: no new file kind; in `Plan::node`/`Plan::environments`/manifest mapping write secret rows with `value: ""` (or omit `value`), never the real one → round-trip proptest in `crates/workspace/tests/vars.rs` (`arb_var`) asserting a secret row's value never reaches bytes on disk.
- **Store:** new `crates/engine/src/secrets.rs`: trait `SecretStore { get, set, delete }` (blocking, called via `Engine::blocking`) + `SharedOptions.secret_store: Option<Arc<dyn SecretStore>>` (tests inject memory store; `None` = platform default). Key builder `secret_key(workspace_id, scope_id, var_key)`.
- **Write path:** `config::write_vars` (all of `save_environment`, `set_globals`, `set_item_config`, `create/delete_environment`) → before the YAML write, for every secret row whose incoming value is a *new* value: `store.set`, then blank it in the model; key renamed/row deleted/env deleted/`secret` unticked → `store.delete` (unticked = value moves back to plain YAML only on explicit user action). Ordering: keychain first, YAML second; YAML failure leaves an orphan keychain entry (harmless, overwritten next time) — never the reverse.
- **Read path (send):** `vars.rs::scopes` → fill `value` of secret rows from the store (lazily: only names in `references(..)`; avoid N keychain prompts) → `Interpolated.secrets.extend(secret values used)` → `ConsoleStore::begin` already masks them. Same in `send_inputs`/`chain::plan` (dependencies share `SendContext`; secret values must reach dependency sends too).
- **Read path (preview/editor):** `variable_context` → `VariableInfo.value = None` for secret rows + new `VariableInfo.secret: bool`; `preview` (auto_headers / export_curl) → keep secret tokens literal `{{name}}` (treat like prompt) **or** resolve and warn; recommend literal (safer, deterministic, no keychain prompt on every keystroke).
- **IPC DTOs:** `environments()` / `item_config()` return secret rows with `value: ""` + `secret: true` (+ optional `has_value: bool` so UI can show "•••• set" vs "empty"). New commands (AR-61 `<domain>_<verb>`): `secret_set { scope, key, value, expected_revision }`, `secret_reveal { scope, key }` (explicit eye button; returns value once; never cached in store) — or fold set into `env_save` with a sentinel. Recommend dedicated commands: env_save/globals_set never carry secret values → no accidental round-trip of `""` wiping the keychain.
- **CLI:** `send` → engine resolves secrets from store; on `NoStorage`/locked/missing → secret row treated as undefined: new warning `vars.secret_unavailable {name}` (template keeps literal; `--strict` fails before network). `--var`/`--env-file`/`process.env` already outrank the environment layer, so CI supplies secrets as `--env-file .ci.env` or `--var token=$TOKEN` with no new flag.
- **UC44 detection:** new pure module `crates/engine/src/leaks.rs` (no IO; could later move to its own pure crate) `scan(&Request, merged headers) -> Vec<TemplateIssue>` with code `secret.plaintext {kind, field, index?}` → appended to `variable_context(..).issues` (spans already converted by `to_utf16`) → UI marks them like template warnings; no send-time noise.
- **1-click convert:** engine `Engine::secret_extract(request_id, field: TemplateField, start, end, name, scope, expected_revision)` → (1) `store.set` (2) `write_vars` adds `Variable { key: name, secret: true, value: "" }` to scope (active env, else globals) (3) `edit_request` replaces the span with `{{name}}` in the draft (existing `RequestEdit::{Url, Params, Headers, Body}`) → returns `(RequestDraft, EnvironmentSnapshot)`. Tauri `secret_extract` command → UI quick-fix on the marker (popover: name prefilled from header/param key or `kind`, scope select).
- **Single list of sensitive names:** move `HEADERS`/`QUERY` to one `pub(crate)` module (e.g. `console_redact::{SENSITIVE_HEADERS, SENSITIVE_QUERY}`), used by console, `examples::SENSITIVE` and `leaks`.

## 4) Recommended design + crates

### Storage
- **Keychain:** `keyring-core 1.0` + per-OS store crates: `apple-native-keyring-store 1` (macOS), `windows-native-keyring-store 1` (Windows), `zbus-secret-service-keyring-store 1` (Linux, pure Rust zbus; pick its Rust-crypto feature, not openssl). Licences: all MIT OR Apache-2.0 (allowlisted); zbus stack MIT. Run `cargo deny check` after adding — confirm no `aws-lc-rs` and no openssl pulled. The `keyring 4.2` umbrella crate only re-exports these + v1 API; depend on `keyring-core` + stores directly (umbrella's `cli` feature drags extra stores). `keyring 3.x` (the version AR-80 implied) is superseded — note the version change in ARCHITECTURE.md AR-80.
  - Do **not** use `keyring_core::set_default_store` (process-global; parallel tests in one process would collide). Build an `Arc<CredentialStore>` once and pass it inside `EngineShared` behind our own trait.
  - Entry naming: service `sendrook`, user `<workspace_id>/<scope_id>/<var_key>` where `scope_id` = environment id, collection id, folder id, or `globals` (extend AR-80's `<env_id>` — ids are stable ULIDs; renaming a container never moves entries). Two clones of the same repo share `workspace_id` → share secrets on one machine (acceptable; document).
- **Fallback (no keychain: headless Linux, locked/absent secret-service):** `age 0.11` (MIT OR Apache-2.0, scrypt passphrase recipient) file `.sendrook/secrets.age` = encrypted YAML map `key → value`, decrypted into memory once per process.
  - Passphrase GUI: a modal "unlock secrets" dialog on first secret access (reuse `PromptVariablesDialog` pattern: engine returns `secret.locked`, app asks, calls `secret_unlock { passphrase }`), kept in memory in `EngineShared` for the process lifetime.
  - Passphrase CLI: env var `SENDROOK_SECRETS_PASSPHRASE`; absent → `vars.secret_unavailable` warnings (no interactive prompt — CI must not hang).
  - **Minimal viable for M3B:** ship keychain + memory test store + the CLI override path; implement the age file only if the plan has room, because CI already works via `--env-file`/`--var`/`process.env` and desktop Linux normally has secret-service. If the age fallback is deferred, record it as an AR-80 deviation and make `secret_set` fail with `secret.store_unavailable` (no silent plaintext).
- Rejected alternatives: (a) storing values encrypted inside workspace YAML (key management problem, still leaks in git history if key leaks; violates AR-80); (b) `keyring 3` with `mock` feature (old line, mock tied to process-global default builder); (c) Tauri stronghold plugin (app-only, CLI could not read; heavy).

### Masking rules (AR-83 now, export M4)
- Secret var values join `Interpolated.secrets` → console masked at write (existing path). Also feed them to `Secrets` for warnings/errors scrubbing (already does free-text scrub).
- Sent tab (`ResponseView.sent`): AR-33 wants the real wire; recommend masking secret values in the **view** (reuse `console_redact::headers`/`url` with this send's `Secrets`) and a "reveal" toggle is **not** needed in M3B — decision for planner. `ExecutionResult.sent` to CLI stays unredacted (CLI `-i` prints only the response).
- `export_curl`: secrets stay `{{name}}` (preview treats secret rows like prompts).
- Examples: `Example` stores only the response; `SENSITIVE` strip stays. A response body echoing a secret is not scrubbed (optional: scrub known secret values of the source send — needs the send's secrets kept on `ResponseSnapshot`; recommend defer).
- History (AR-85) does not exist yet → AR-83 history part is M-later.

### UC44 patterns (`regex::RegexSet`, `regex` already an engine dep)
| kind | rule |
|---|---|
| `bearer` | header `Authorization` value `Bearer <literal ≥ 8 chars>` / `Basic <b64>` with no `{{` |
| `sensitive_header` | header in shared sensitive list, value literal, ≥ 8 chars |
| `sensitive_query` | param in shared sensitive list, value literal |
| `aws_access_key` | `\b(AKIA|ASIA)[0-9A-Z]{16}\b` |
| `jwt` | `\beyJ[A-Za-z0-9_-]{8,}\.eyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}` |
| `github_token` | `\bgh[pousr]_[A-Za-z0-9]{36,}\b`, `\bgithub_pat_[A-Za-z0-9_]{60,}` |
| `slack_token` | `\bxox[abposr]-[A-Za-z0-9-]{10,}` |
| `stripe_key` | `\b[sr]k_live_[A-Za-z0-9]{20,}` |
| `google_api_key` | `\bAIza[0-9A-Za-z_-]{35}\b` |
| `private_key` | `-----BEGIN (?:[A-Z]+ )?PRIVATE KEY-----` |
Scan URL, enabled params, headers (request's own rows — index = own row, as `variable_context` does), raw body (cap 1 MiB like template budget), form/multipart text. Skip spans inside `{{…}}` (use `sendrook_template::tokenize` spans). AWS secret key (40-char b64) skipped — too many false positives. Auth fields (M3B `Auth` variants from ScoutAuth) also scanned: literal `token`/`password` in `Auth::Bearer`/`Basic`/`ApiKey` → same warning, convert writes `{{name}}` into the auth field.

## 5) Testability
- Engine: `SharedOptions.secret_store = Some(Arc::new(MemoryStore))` (own impl of the trait, or `keyring_core::mock` store wrapped) — every engine/app/CLI acceptance test runs with no OS keychain. CLI tests: hidden env `SENDROOK_SECRET_STORE=memory` or `--secret-store` test-only? Prefer: CLI tests use `--env-file`/`--var` path + assert `vars.secret_unavailable` when store is unavailable (inject an "unavailable" store via env var read only under `cfg(debug_assertions)` or a feature flag — keep it out of release).
- Workspace: proptest that serializing any `Variable { secret: true }` never contains its value; byte-identical re-save.
- Leak scanner: pure table tests (each pattern positive/negative, template-skipped spans, UTF-16 spans).
- Masking: console test with a secret env var (existing `console` test style, local server); `variable_context`/`env_list` DTO tests assert no value; `export_curl` keeps `{{name}}`.
- age fallback: round-trip with tempdir + passphrase; wrong passphrase → `secret.bad_passphrase`.
- UI: vitest with IPC mock for secret toggle, masked cell, reveal, quick-fix convert flow.
- **[manual]:** real macOS Keychain (prompt/ACL for unsigned dev build vs signed app), Windows Credential Manager, Linux GNOME Keyring/KWallet via secret-service, locked keyring behaviour, CI ubuntu headless (no D-Bus) → fallback/unavailable path. A gated `#[ignore]` test `real_keychain_roundtrip` run by hand per OS.

## 6) Risks / traps
- **Empty-value round-trip wipes secrets:** if DTOs return `value: ""` and `env_save` writes back, a naive engine would store `""`. Never take secret values from `env_save`/`globals_set`/`item_config_set`; only from `secret_set`/`secret_extract`.
- **Older app versions:** they read `secret: true` into `extra` and keep it on save, but would send the empty value silently. Decide: bump manifest to 4 when any secret exists (old versions open read-only — `workspace.format_too_new`) vs no bump. Recommend bump (`SECRETS_FORMAT_VERSION = 4`, raised only when used, same pattern as `VARS_FORMAT_VERSION`).
- **Hand-edited YAML with `secret: true` and a value:** load warning `vars.secret_in_file {name}` (+ UC44-like "move to keychain" action); never silently use/keep it.
- **Keychain latency/prompts:** macOS may prompt per item for unsigned builds; fetch lazily only referenced names, cache per session (`Session`, cleared on reopen), never per keystroke (preview keeps secret tokens literal).
- **Keychain calls are blocking** (D-Bus/Security.framework) → `Engine::blocking`; never on the async thread.
- **Chained sends** need the same secret values (dependencies) — load in `chain::plan` path, not only in `send_one`.
- **Short secrets** (< `MIN_SECRET` 3) are masked only as whole header/query values, not in free text — document.
- **Env var `--var`** puts secrets in shell history / `ps`; docs should steer CI to `--env-file` or `process.env`.
- **Clipboard:** Copy cURL, `console_copy`, bulk text (`request_bulk_to_text` of variable rows) must not include secret values.
- **UI memory:** a revealed value lives in the webview until the dialog closes; do not put it in stores.
- **Leak scanner false positives** in docs/examples bodies → warning only, never blocking; per-request dismiss is out of scope (note).
- `keyring-core` default store is process-global — don't use it in tests.
- Settings secrets (ScoutAuth: OAuth tokens/refresh tokens, AI keys AR-131) should share the same `SecretStore` trait with a different key namespace (`sendrook/<workspace_id>/auth/<item_id>`).

## 7) Bổ sung bản đồ (map additions)
- model.md: `Variable.secret` (value never on disk; DTOs carry `""` + `has_value`), `VariableInfo.secret`, new codes `vars.secret_unavailable`, `vars.secret_in_file`, `secret.plaintext`, `secret.locked`, `secret.store_unavailable`.
- workspace.md: secret rows serialized without value; `SECRETS_FORMAT_VERSION` raised only when used; `.sendrook/secrets.age` fallback (already gitignored via `.sendrook/`).
- engine.md: `secrets.rs` (`SecretStore`, `secret_key`, `MemoryStore`, `SharedOptions.secret_store`), `config::write_vars` keychain-first ordering, `scopes` fills secret values lazily + `Interpolated.secrets`, `preview` keeps secret tokens literal, `leaks.rs::scan` → `variable_context.issues`, `Engine::secret_extract`, one shared sensitive-name list (`console_redact` ⇄ `examples::SENSITIVE` ⇄ `leaks`).
- app.md: commands `secret_set`, `secret_reveal`, `secret_extract`, (`secret_unlock` if age fallback).
- ui.md: `KvTable` `secretColumn` (lock toggle beside `promptColumn`; masked value cell `type="password"`-like, reveal button, bulk text shows `***` and keeps the secret flag by key like `prompt`), `ManageEnvironments`/`ItemConfigDialog` enable it, leak marker quick-fix in `TemplateOverlay`/`cm/variables.ts`, hover `tokenTitle` shows "secret" not the value.
- flows/send-request.md: step "load secret values (keychain) → Interpolated.secrets → console mask"; CLI: secrets via `--env-file`/`--var`/`process.env` in CI, `vars.secret_unavailable` otherwise.
- ARCHITECTURE.md AR-80: key format extended with `<scope_id>`; crate = `keyring-core` + per-OS stores (not `keyring 3`).
