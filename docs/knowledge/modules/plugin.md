# WASM plugins

A plugin is a WebAssembly module plus a JSON manifest, installed per machine, that adds auth types, template functions, importers or colour themes. Code it runs sits in a wasmtime sandbox with no WASI: everything outside goes through four host functions, each checked against the permissions the user granted.

Where the code lives:
- `crates/plugin` (`sendrook-plugin`): manifest parsing (`manifest.rs`), module checks (`module.rs`), host globs (`grants.rs`), the sandbox (`runtime.rs`), `PluginError`, `Limits`. Synchronous, no disk IO, no tokio; AR-71 enforced by `#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]` in `lib.rs`. The engine is its only user and re-exports what black-box tests need: `sendrook_engine::plugins::{parse_manifest, embedded_manifest, validate_module, host_allowed, glob_valid, Export, PluginError}`.
- `crates/engine/src/plugins.rs` + `plugins/{store,lifecycle,call,net,vars,auth,functions,import}.rs`: store, registry, host side, the four kinds.
- Model types: `crates/model/src/plugin.rs` (`PluginManifest`, `InstalledPlugin`, `PluginCatalog`, `PluginInfo`, `PluginPreview`, `PluginGrants`…), `Auth::Plugin(PluginAuth)`, `ImportFormat::Plugin` + `ImportSource.plugin: Option<PluginRef>`, `VariableContext.functions`, `UserSettings.plugins`.
- App: `app/src-tauri/src/commands/plugins.rs` ([app.md](app.md#extensions-window)); UI: `stores/plugins.ts`, `components/extensions/Plugin*.svelte` ([ui.md](ui.md#extensions-window)).
- Sample: `examples/plugins/token-auth.wat` (source) and `token-auth.wasm` (= `wat::parse_file` of it, committed; `crates/plugin/src/examples_tests.rs` checks both match).

## Package and manifest
Two forms, both checked by `read_candidate` (`plugins/store.rs`):
- **File** `<name>.wasm`: the manifest is the first custom section named `MANIFEST_SECTION` (`sendrook-plugin`, read by `embedded_manifest`).
- **Folder** with `plugin.json` (`PLUGIN_MANIFEST_FILE`) and `plugin.wasm` (`PLUGIN_MODULE_FILE`); without `plugin.json` the section of `plugin.wasm` is used.

```json
{
  "schema": "sendrook.plugin/1",
  "abi": 1,
  "id": "token-auth",
  "name": "Token Auth",
  "version": "1.0.0",
  "description": "Fetches a token from a URL and sends it as a Bearer token.",
  "provides": {
    "auth": [{ "type": "token", "label": "Token from URL",
               "fields": [{ "key": "token_url", "label": "Token URL" }] }],
    "functions": ["faker.name"],
    "importers": [{ "label": "Acme collection", "extensions": ["acme"] }],
    "themes": [{ "schema": "sendrook.theme/1", "name": "Acme Dark", "dark": { "colors": { "bg": "#101010" } } }]
  },
  "permissions": {
    "network": { "hosts": ["localhost", "*.example.com"], "reason": "Fetches the token" },
    "variables": { "prefix": "acme", "reason": "Caches the token" },
    "secrets": { "reason": "Reads the API key" }
  }
}
```
`parse_manifest(bytes, file)` checks in this order, the first failure wins: size ≤ `MANIFEST_LIMIT` (256 KiB, `plugin.too_large`) → JSON (syntax, missing key, wrong type → `plugin.manifest_invalid {reason: "json"}`) → `schema` = `PLUGIN_SCHEMA` → `abi` = `PLUGIN_ABI` (1, else `plugin.abi_unsupported {abi}`) → `id` `^[a-z0-9][a-z0-9-]{0,63}$` → `name` not blank → each host glob (`glob_valid`) → variable prefix `^[a-z][a-z0-9_]{0,31}$` and not in `RESERVED_PREFIXES` (`process`) → each function `^[a-z][a-z0-9_]*\.[A-Za-z][A-Za-z0-9_]*$` → each auth `type` not blank → each theme ≤ `THEME_LIMIT` (64 KiB serialized). `reason` names the field (`permissions.network.hosts[2]`, `provides.themes[0]`). Unknown top-level keys are kept in `extra`.

## Module checks
`validate_module(wasm, manifest)`: `wasmparser::Validator` with `wasm_features()` (MVP + bulk memory + multi-value + sign extension + reference types, no GC types; the runtime `Config` reads the same set, so nothing validates that cannot run). Any other feature → `plugin.invalid_module`.
- Imports: only module `sendrook`, exactly `log (i32 i32) -> ()`, `var_get` / `var_set` / `http` `(i32 i32) -> i64`. Anything else (WASI included) → `plugin.import_unknown {import: "<module>.<name>"}`.
- Exports, when the manifest has an auth, function or importer: `memory`, `sr_alloc (i32) -> i32`, then per kind `sr_auth` / `sr_function` / `sr_import_detect` + `sr_import_parse`, each `(i32 i32) -> i64`; missing → `plugin.export_missing {export}`. A theme-only plugin needs no export.
- Module size ≤ `MODULE_LIMIT` (16 MiB).

## ABI v1
JSON UTF-8 both ways. A buffer is a packed i64 `(ptr << 32) | len`, both u32 (`pack` / `unpack` in `runtime.rs`; a guest builds it with `i64.extend_i32_u` + `i64.shl` + `i64.or`). A range outside `memory` → `plugin.abi`.
- **Call:** the host calls `sr_alloc(len)` once, writes the input there, calls `sr_<kind>(ptr, len)` and reads the output at the returned pair. No `free`: a bump allocator is enough (each call gets a fresh instance).
- **Host import** `var_get` / `var_set` / `http` `(ptr, len) -> i64`: the host reads the request, calls back into the guest's `sr_alloc(answer_len)` (re-entrant), writes the answer and returns its pair. `log(ptr, len)` returns nothing; invalid UTF-8 becomes U+FFFD.
- **Outputs** (`check_output`): must be a JSON object; `{"error": {"message"}}` → `plugin.failed {plugin, message}`; known keys must have their types, else `plugin.abi`.

| Export | Input | Output |
|---|---|---|
| `sr_auth` | `{"auth_type", "fields": {…interpolated…}, "method", "url", "headers": [[k, v]]}` | `{"headers": [[k, v]], "query": [[k, v]]}` (missing key = none) |
| `sr_function` | `{"name": "faker.name"}` | `{"value": "…"}` |
| `sr_import_detect` | `{"file_name", "text"}` | `{"score": 0..100}` |
| `sr_import_parse` | `{"file_name", "text"}` | `{"collections": [Collection], "environments": [Environment], "warnings": [Diagnostic]}` (strict model types; ids must be ULIDs) |

## Store and registry
- Per machine: `<settings dir>/plugins/<id>/{plugin.json, plugin.wasm}` (`PLUGINS_DIR`, `store_dir`); the CLI uses the same settings file as the app, so it runs the same plugins. No settings path (in-memory engine) → `plugin.no_store` on install.
- Install writes `<plugins>/.<id>.tmp/` then renames it in place (`write_store`); a folder package is stored with a `plugin.json` even when the manifest came from the section. `sha256` = SHA-256 of `plugin.json` bytes + `0x00` + `plugin.wasm` bytes.
- Settings row `InstalledPlugin { id, version, sha256, status, grants, source, installed_unix_ms }` in `UserSettings.plugins`; `status` is `new` / `enabled` / `disabled`; `source` is the canonical path it was installed from.
- `PluginRegistry` sits on `EngineShared` (field `plugins`), so every engine of the process sees the same plugins; other code reads it only through `installed(id)`, `enabled()` and `wasm(id)`. It also holds the wasmtime `Runtime` in a `OnceLock`, created on the first plugin call, never at startup, and `ops: tokio::sync::Mutex<()>`, held by every change of the installed plugins (`plugin_catalog` rescan from reading the rows to `registry.set`, install after `read_candidate`, approve, set enabled / grants, remove), so a rescan never writes back rows read before an install or approval.
- `wasm(id)` reads `plugin.json` + `plugin.wasm` and hashes them again on **every call** (on the blocking pool, inside `call`): a sha that no longer matches the row → `mark_changed` (in memory `new` with no grants, saved by the next rescan) and `plugin.disabled`; it never runs changed files with the old grants.
- Startup: `EngineShared::new` calls `plugins::load(&options, &mut user, &themes)` before settings load. Synchronous, compiles nothing: a row whose files hash differently becomes `new` with no grants (saved, warning `plugin.changed`); a row whose folder is missing or damaged stays in settings but is left out of the catalog (`plugin.missing`); enabled plugins register their themes. `Engine::plugins()` scans again the same way on every call.
- `UserSettings.plugins` changes only through the `plugin_*` methods: `set_user_settings_checked` (`settings_set`) copies the current rows over whatever plugins the caller sent.
- `PluginCatalog`: `plugins` by name (any case) then id; `auth_types` and sorted `functions` of enabled plugins only; `limits`; `warnings`.

## Install, approve, enable, remove
`Engine::{plugins, plugin_preview, plugin_install, plugin_approve, plugin_set_enabled, plugin_set_grants, plugin_remove}` (`plugins/lifecycle.rs`, `plugins/store.rs`).
- Check order (preview and install, first wins): source a link / not a regular file → `plugin.path_unsafe`; sizes → `plugin.too_large`; manifest source → `plugin.manifest_missing`; `parse_manifest`; `validate_module`; each theme through `parse_theme` (`manifest_invalid {reason: "provides.themes[i]"}`); installed id without `replace` → `plugin.exists` (install only; preview fills `replaces`); another plugin's prefix → `plugin.prefix_taken`; another plugin's function → `plugin.function_taken`.
- `PluginReplaces.widens`: a new host (any case), a different variable prefix, or `secrets` newly asked. Replacing without widening keeps the status and the grants still asked for; otherwise the plugin becomes `new` with no grants.
- `plugin_approve(id, grants)`: enabled, grants limited to what the manifest asks (`within`). `plugin_set_enabled(id, true)` on a `new` plugin → `plugin.approval_required`; `plugin_set_enabled(id, false)` on a `new` plugin (Don't Enable, `extensions-plugin-decline`) → `disabled` with no grants, so enabling it later runs it without permissions (only a reinstall asks again). `plugin_set_grants` keeps the status.
- `plugin_remove(id)`: folder to the `TrashBin` (deleted with `workspace.trash_unavailable` when there is none); the row goes; a theme of it in use resets `color_theme` and `PluginRemoved.settings` carries the new snapshot.
- Themes (`plugin_themes`): id `plugin:<plugin id>:<slugify(theme name)>`, a slug already used in the same manifest gets `-2`, `-3`, …; `ThemeSource::Plugin { plugin_id }`; registered while enabled (load, approve, enable), dropped when disabled, `new` or removed ([themes.md](themes.md#external-themes-plugins)).

## Permissions and host functions
Grants (`PluginGrants { network, variables, secrets }`) are per machine, given in the Extensions window; no workspace trust is involved. Answers are `{"ok": …}` or `{"error": {"code", "message"}}`; a refusal also adds the warning `plugin.permission_denied {plugin, permission, target}` to the send.

| Host fn | Request → answer | Rule |
|---|---|---|
| `log` | text | `call` masks the lines with the host's secrets (the send's secrets, seeded by the caller, plus what the call learned) but does not cut them; the caller masks what the output generated (auth: header/query values and credentials after an auth scheme), then `cap_logs` (`LOG_LINE_LIMIT` 4 KiB per line, `LOG_LINES_MAX` 500); console script log `"<plugin id>: <line>"` after the pre-request script logs. Importers drop the lines (no console, no history) |
| `var_get` | `{"key"}` → `{"ok": value \| null}` | `<prefix>.*` needs `variables` (in-memory global overlay of the session); any other key needs `secrets` (resolved value of the request being sent, secret rows included). The value joins the send's secrets |
| `var_set` | `{"key", "value"}` → `{"ok": null}` | only `<prefix>.*` with `variables`; written into the session's global script overlay (never a file or the keychain); keys it set (`ScriptOverlay.plugin_keys`) are secret wherever a send resolves them |
| `http` | `{"method", "url", "headers": [[k, v]], "body"?}` → `{"ok": {"status", "truncated", "headers", "body"}}` | needs `network` and `host_allowed(hosts, url)`; at most `NETWORK_MAX_REQUESTS` (20) per call (`plugin.network_limit`); body read up to `NETWORK_BODY_LIMIT` (8 MiB, `truncated`) |

- `http` is `plugin_send` (`plugins/net.rs`): proxy, TLS and settings of the request's containers; no template, auth, script, history, cookie jar or redirects; recorded in the console as `"<plugin id>: <METHOD> <host>"` of the request being sent. The entry is not finished at once: it waits in `HostCtx.running` (`Ended::{Completed, Cancelled, Failed}`) until the caller runs `HostCtx::close(engine, values, headers)` (sync), which masks it with the call's secrets plus the generated `values` and header credentials (`Recording::learn`). The response body is discarded right after `head()`; the entry keeps only `PREVIEW_KEEP` (`CONSOLE_PREVIEW_MAX_BYTES` + 64 KiB) bytes for its preview. Without a send (importers) `http` closes at once.
- Host globs (`grants.rs`, `host_allowed`): labels of ASCII letters, digits and `-`; `*` matches one or more whole labels and is not allowed in the last two; any case; port ignored; only `http` / `https`; the host is what `url::Url` parses (same parser as the send, so `evil.test\@127.0.0.1` is host `evil.test`); a host ending in `.` matches nothing; an IPv4/IPv6 host matches only a glob that parses to that exact address, never a wildcard (`*.0.0.1` does not match `127.0.0.1`).

## Limits
`Limits { timeout_ms, memory_bytes }`, default 5 000 ms and 64 MiB (`SharedOptions.plugin_limits`, shown in `PluginCatalog.limits`).
- Time: `epoch_interruption` + a lazy ticker thread (10 ms, holds a `Weak` to the wasmtime engine). Each call sets `set_epoch_deadline(1)` and an `epoch_deadline_callback` that interrupts on cancel (`plugin.cancelled`) or when wall time minus time spent in host functions reaches `timeout_ms` (`plugin.timeout {ms}`). Host time does not count, so a slow `http` never times a plugin out.
- Memory: a `ResourceLimiter` around `StoreLimits` (1 memory, 1 table, 1 instance, 10 000 table elements, `trap_on_grow_failure`) sets a flag when memory would pass `memory_bytes` → `plugin.memory {max}`. Errors are classified from these flags, never from error text.
- Stack: `max_wasm_stack` 512 KiB. Other traps → `plugin.trap {reason}`.
- Each call gets a new `Store` + `Instance`; compiled `Module`s are cached by `sha256`.

## Kinds and where they are called
- **Auth** (`plugins/auth.rs`): `Auth::Plugin { plugin, auth_type, fields }` (`type: plugin` in YAML/JSON). The auth arm of `apply_auth` (`auth.rs`) → `target` (plugin installed and enabled, else `plugin.not_installed` / `plugin.disabled`; auth type still provided, else `plugin.auth_type_missing`) → `sr_auth` with interpolated fields (the send's `secrets` seeded into `host.ctx.secrets`, so the plugin's logs, errors and own requests are masked with them) → headers and query added; their values and the manifest's `secret: true` fields are masked everywhere the send shows. These fail closed: the request is never sent without its auth. Cancel during `sr_auth` → the send is cancelled, not failed.
- **Template function** `{{$<ns>.<fn>}}` (`plugins/functions.rs`): `references(request).functions` lists every call in resolve order; `functions::compute(engine, id, ctx, calls, secrets, cancel)` runs `sr_function` once per call before the send resolves (`secrets` = `fill_values(&fills)`, the send's secret values, masked in what the plugins log, fail with and send; only the secrets the plugins add come back in `Computed.secrets`), on the blocking pool, outside the session lock; `TemplateValues.functions` then hands the values out in order (`Computed::next(name)` takes the first value of that name and drops the ones before it, for a request changed while the plugins ran). A name no enabled plugin provides is not called: the token stays literal with one `plugin.function_unknown {name}`. Names reach the UI as `VariableContext.functions` (`{{` suggestions).
- **Importer** (`plugins/import.rs`): asked only when `sendrook_import::detect` fails (`import_preview`, `import_preview_text`, each file of `import_preview_paths`); UTF-8 ≤ `IMPORT_TEXT_LIMIT` (8 MiB). Every enabled importer whose `extensions` fit the file name (any case; pasted text fits all) gets `sr_import_detect`; the highest score > 0 (tie → smaller id) parses; nobody > 0 → the original detect error. The batch row shows `ImportFormat::Plugin` with `ImportSource.plugin = PluginRef { id, label }`.
- **Theme**: data only, no export ([themes.md](themes.md#external-themes-plugins)).
- A call (`plugins/call.rs` `call`): `check` → `PluginRegistry::wasm` (read + re-hash) and `Runtime::call` on the blocking pool; host requests travel over a channel (`ChannelHost`) to the async side, which answers them in a `select!` with the job (`vars::get` / `vars::set` / `net::http`). Errors are masked with the host's secrets (`engine_error`). Build a host only with `EngineHost::new(entry, request)` (auth and functions pass the request being sent, importers `None`) and seed `host.ctx.secrets` with the send's secrets. On success the caller owns the rest: `host.ctx.close(…)` for the running entries, then `cap_logs(host.logs)`; on an error `call` closes them itself.

## Codes
Errors (`EngineError::Plugin*`, `errors.ftl` key `plugin-<kind>`): `plugin.manifest_missing {file}`, `manifest_invalid {file, reason}`, `abi_unsupported {abi}`, `export_missing {export}`, `import_unknown {import}`, `invalid_module {reason}`, `path_unsafe {path}`, `too_large {file, bytes, max}`, `exists`, `prefix_taken`, `function_taken`, `no_store`, `not_installed`, `disabled`, `approval_required`, `auth_type_missing`, `failed`, `abi`, `timeout`, `memory`, `cancelled`, `trap` (call errors carry `plugin`). Warnings: `plugin.permission_denied`, `plugin.function_unknown`, `plugin.changed`, `plugin.missing`. Host answers may also carry `plugin.network_limit` or a send error code.

## Want to change X → touch
| Want | Change |
|---|---|
| New host function | import `sendrook.<name>` and its signature in `module::validate_module` → linker entry in `host_linker` (`runtime.rs`, through `answer`) → method on `Host` → `HostCall` variant + `ChannelHost` method + arm in the `select!` of `call.rs` → handler that checks the grant first (like `vars.rs` / `net.rs`) → new `plugin.*` code in `ERROR_CODES` / `WARNING_CODES` + `errors.ftl` en + vi → a `.wat` fixture under `crates/plugin/tests/fixtures/` |
| New plugin kind | `provides.<kind>` on `PluginProvides` (model, bindings) + its checks in `parse_manifest` → required export in `validate_module` → `Export::<Kind>` + `name()` + its output check in `check_output` → call site in the engine (new `plugins/<kind>.rs` using `call` + `EngineHost::new`, seeding the send's secrets, then `host.ctx.close` and `cap_logs` after masking what the output generated) → Provides card order in `PluginInfoCard.svelte` |
| New auth type from a plugin | no code: the manifest's `provides.auth` (fields with `secret`, `placeholder`). The plumbing, if it ever changes: `Auth::Plugin` (model `auth.rs`) → `PLUGIN_FORMAT_VERSION` + `uses_plugin_auth` (workspace) → arm in `apply_auth` → export arms (`export.auth_unsupported`) → `auth-fields.ts` / `AuthEditor.svelte` read `PluginCatalog.auth_types` |
| New limit | field on `Limits` → `SharedOptions.plugin_limits` → `PluginLimitsInfo` → the epoch callback or `StoreLimits` in `Runtime::call` |
| New permission | `PluginPermissions` + `PluginGrants` (model) → `requested`, `within`, `widens` (`plugins.rs`, `store.rs`) → check in the host handler → `PluginPermissions.svelte` row + `extensions.ftl` |
| New wasm feature | `wasm_features()` only (validator and `Config` share it) |

## Traps
- **Signing (macOS hardened runtime):** wasmtime compiles with Cranelift (JIT, feature `cranelift`), which writes executable memory at run time. A notarized build with the hardened runtime kills the process on the first plugin call unless the app has the entitlements `com.apple.security.cs.allow-unsigned-executable-memory` and `com.apple.security.cs.allow-jit`. Both are in `app/src-tauri/Entitlements.plist` (exactly these two keys), which `tauri.conf.json` `bundle.macOS.entitlements` signs into every hardened-runtime build ([../flows/release.md](../flows/release.md)). Dropping either key, or the `entitlements` line, breaks plugins only in signed builds: unsigned dev builds never show this. The alternative is wasmtime's Pulley interpreter (slower, no JIT).
- Never call wasm while holding the session lock: template functions are computed before `resolve` (`References.functions`), and every call runs on the blocking pool while host requests come back to the async side.
- `Store<T>` and the epoch callback need `'static`; `Runtime::call` erases the lifetimes of `host` and `cancelled` (SAFETY comment as in `crates/script/src/runtime.rs`). Keep the store local to the call and dropped before it returns.
- A redirect could leave the host allowlist: plugin requests never follow redirects. Keep `host_allowed` on `url::Url` (the same parser the send uses), or `user@host` tricks pass.
- `DynamicVar` and `ImportFormat` are `Copy`: no variant may carry data (hence `ImportSource.plugin`).
- Adding a field to `TemplateValues`, `ImportSource` or `UserSettings` breaks every struct literal.
- wasmtime ships a major release about monthly; `cargo deny advisories` may go red on an old one. Its default `memory_reservation` reserves a lot of virtual memory per instance.
- Reinstalling the same id compares `sha256`; editing files in the store by hand fails the next call with `plugin.disabled` (`wasm` re-hashes every time) and makes the plugin `new` with no grants (saved at the next scan).
- Cut plugin logs (`cap_logs`) only after every value the call generated is masked: cutting first can split a secret across the 4 KiB limit so the mask no longer finds it. Hence `call` returns uncut logs.
- Every path out of a call must `HostCtx::close`, or the plugin's console entries stay running; close only once the output's generated values are known, or they show unmasked.
- Any new code that changes `UserSettings.plugins` or the registry must hold `PluginRegistry.ops`; `settings_set` cannot change plugin rows.
- Don't Enable on a `new` plugin leaves it `disabled` with **no grants**, not `new`: enabling it later never asks again.
- A wildcard glob never matches an IP host; only an exact address glob does.
- Postman export cannot carry a plugin auth: it writes `{"type": "noauth"}` + `export.auth_unsupported`, never omits `auth` (that would inherit the parent's credentials).
- A plugin auth whose plugin is missing or disabled fails the send with a code; never fall back to sending without auth.

## Verify
`cargo test -p sendrook-plugin` (manifest, module, globs, runtime limits; `--lib examples_tests::` for the sample); engine `cargo test -p sendrook-engine --test runner plugins_` (store, lifecycle, call, host, functions, import, export, missing) and acceptance `cargo test -p sendrook-engine --features acceptance --test acceptance m11b::`; CLI `cargo test -p sendrook-cli --features acceptance --test acceptance m11b::`; app `cargo test -p sendrook-app --test run_ipc plugins_ipc::`, acceptance `--features acceptance --test acceptance m11b::`; UI `pnpm -C app/ui test src/lib/components/extensions src/lib/stores/plugins.test.ts src/lib/components/auth/auth-plugin.test.ts`, `pnpm -C app/ui test:acceptance tests/acceptance/m11b`.
