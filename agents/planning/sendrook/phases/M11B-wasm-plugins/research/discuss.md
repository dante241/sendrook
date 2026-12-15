# M11B-wasm-plugins: discuss decisions (auto, 2026-12-16)

These decisions were made with `--all --auto`.
- **Inputs:** `../../M11-extensibility/research/{scout-wasm,scout-integration,scout-ui,discuss}.md`, M11A-CONTEXT (D1–D37 and "Xuất cho M11B"), and the code at HEAD.
- **Symbols checked:** `Auth` (`crates/model/src/auth.rs:17`); `apply_auth` (`crates/engine/src/auth.rs:206`); `register_external_theme`/`unregister_external_theme` (`crates/engine/src/themes.rs:471/499`); `SharedOptions::settings_dir` (`crates/engine/src/lib.rs:157`); `CURRENT_FORMAT_VERSION = 10` (`crates/model/src/lib.rs:162`); `TemplateValues`/`References`/`DynamicVar` (Copy) (`crates/template/src/lib.rs:24-80`); `ImportFormat` (Copy) and `ImportSource` (`crates/model/src/interop.rs:11/54`); `Engine::script_send` (`crates/engine/src/send.rs:1125`); the CLI `settings_path()` (`crates/cli/src/main.rs:539`); `AUTH_TYPES` (`auth-fields.ts:9`); `installFromFile` (`stores/extensions.ts:216`).

**D-a · No split. M11B stays one phase of about 37 AC (range 34–40).**
- **AC breakdown:** model, codes, i18n 2 · layering, deny, no-WASI 1 · manifest and module checks 2 · install from file 1, from folder 1 · update 1 · approve/decline/enable/grants 1 · remove 1 · no store 1 · ABI 1 · timeout 1 · memory 1 · cancel 1 · network 2 · variables 1 · secrets 1 · log 1 · `Auth::Plugin` + format 11 1 · `apply_auth` + masking 1 · missing plugin 1 · CLI 1 · export and template strip 1 · template function 2 · importer 1 · theme 1 · IPC 1 · UI 3 · auth editor 1 · fidelity 1 · demo 1 · gate 1.
- **Why:** under the ~40 cap (R13). M11A shipped 31 AC; the scouts estimated 31 and 34.
- **Fallback if the contract goes over 41 AC:** **M11B1-plugin-host** (crate, packages, permissions, auth, UI, fidelity; demo: install the auth plugin from a file) → **M11B2-plugin-kinds** (template function, importer, theme; needs M11B1; demo: `{{$faker.name}}` resolves on send).
- **Rejected:** splitting now. Every kind needs the same host and UI, and the integration contract only lists M11A → M11B.

**D-b · Package format, store and lifecycle.**
- **Forms:** a single `.wasm` whose custom section `sendrook-plugin` holds the manifest JSON; or a folder with exactly `plugin.json` and `plugin.wasm` (other files ignored; `plugin.json` wins over an embedded section).
- **Manifest:** `schema: "sendrook.plugin/1"`, `abi: 1`, `id` matching `^[a-z0-9][a-z0-9-]{0,63}$`, `name`, `version` (display only), `description`, `author?`; unknown keys kept in `extra` (AR-12); manifest ≤ 256 KiB, module ≤ 16 MiB (`plugin.too_large`).
  - `provides`: `auth[] {type, label, fields[] {key, label, secret?, placeholder?}}`, `functions[]` named `<ns>.<fn>`, `importers[] {label, extensions[]}`, `themes[]` (inline `sendrook.theme/1` objects, ≤ 64 KiB each).
  - `permissions`: `network {hosts[], reason?}`, `variables {prefix, reason?}`, `secrets {reason?}`.
- **Store:** per machine at `<settings_dir>/plugins/<id>/{plugin.json, plugin.wasm}`, like M11A `themes/`. The CLI shares it, because `settings_path()` honours `SENDROOK_DATA_DIR`; it is not under `data_dir`, whose move copies only the DB and cookies. Writes are atomic (`.<id>.tmp`, then rename); no `settings_dir` → `plugin.no_store`.
- **State:** `UserSettings.plugins: Vec<InstalledPlugin {id, version, sha256, status: New|Enabled|Disabled, grants: PluginGrants {network, variables, secrets}, source, installed_unix_ms}>`, saved with the revision check like `trusted_workspaces`.
- **Install:** `plugin_preview(path)` returns the manifest view and `replaces {id, version, widens}`; `plugin_install(path, replace)` copies the files, sets status `New` and runs no guest code; an existing `id` without `replace` → `plugin.exists`, and the UI asks "Replace…?".
- **Update:** permissions equal or narrower → keep the status and keep `grants` ∩ new requests. Any widening (new glob, new prefix, newly asked secrets) → `New`, all grants false.
- **Files changed outside the app:** a sha256 that differs at load → `New`, grants cleared, warning `plugin.changed`.
- **Remove:** the folder goes to the `TrashBin`, the row and the plugin's themes are dropped. If one of those themes is in use, `color_theme` resets to `None` and the snapshot is returned (M11A `theme_remove`).
- **Disable:** keeps `color_theme`, which falls back with `color_theme.missing`.
- **Why:** the mockup shows a single `cognito-auth.wasm`; UC56 says "file or folder"; fixed file names leave no path traversal.
- **Rejected:** zip (new crate); manifest-named paths; re-approval on every byte change (the brief ties re-approval to permission changes, and the sha check still catches tampering).

**D-c · Runtime: crate `sendrook-plugin` on `wasmtime = "51.0.1"`.**
- **Dependencies:** `default-features = false, features = ["runtime", "cranelift", "std"]`; `wasmparser = "0.263"` (the version wasmtime uses); dev-dependency `wat = "1.263"`.
- **Licence and MSRV:** `Apache-2.0 WITH LLVM-exception`; MSRV 1.97, under the workspace's 1.98. A probe `cargo metadata` resolved 105 packages, every licence already in the `deny.toml` allow list. 52.0.0-rc.1 is not taken; majors are taken only for advisories.
- **Crate shape:** sync, no tokio, no disk IO; depends on model, wasmtime, wasmparser, serde_json, thiserror. Only the engine depends on it, and only this crate depends on `wasmtime` (`layering.rs`). The engine runs it on the blocking pool and bridges host calls like M5A `ChannelHost`/`run_job`.
- **Registry:** a `PluginRegistry` on `EngineShared` (like `ThemeRegistry`) holds one `wasmtime::Engine`, a `Module` cache keyed by sha256, and a lazy 10 ms epoch ticker. Each call gets a fresh `Store` and `Instance`.
- **ABI v1:**
  - The module exports `memory`, `sr_alloc(len: i32) -> i32` (the host writes input there), and per kind `sr_auth`, `sr_function`, `sr_import_detect`, `sr_import_parse`. Each kind export is `(ptr: i32, len: i32) -> i64` and returns `(ptr << 32) | len` of the output JSON.
  - Imports come only from module `sendrook`: `log(ptr, len)`; `var_get`, `var_set`, `http`, each `(ptr, len) -> i64`, JSON in and JSON out written through a re-entrant `sr_alloc`. A host answer is `{"ok": …}` or `{"error": {"code", "message"}}`.
  - A guest `{"error": {"message"}}` → `plugin.failed {plugin, message}`. An out-of-bounds pointer or bad JSON → `plugin.abi {plugin, reason}`.
- **Limits:** `SharedOptions.plugin_limits = PluginLimits {timeout_ms: 5000, memory_bytes: 64 MiB}`; tests set 200 ms.
  - Time is wall clock minus host-wait time (epoch callback, like the script `Clock`) → `plugin.timeout {plugin, ms}`. `StoreLimits` (1 memory, 1 table, 10 000 elements, `trap_on_grow_failure`) → `plugin.memory {plugin, max}`. Cancel → `plugin.cancelled`; any other trap → `plugin.trap {plugin, reason}`.
  - `Config`: `max_wasm_stack` 512 KiB, a small `memory_reservation`, no threads, GC or disk cache.
- **Codes** (`plugin.*` in `ERROR_CODES` and `errors.ftl` en/vi):
  - Install: `manifest_missing {file}`, `manifest_invalid {file, reason}`, `abi_unsupported {abi}`, `export_missing {export}`, `import_unknown {import}`, `invalid_module {reason}`, `path_unsafe {path}`, `prefix_taken {prefix, plugin}`, `function_taken {name, plugin}`.
  - Calls: `not_installed {plugin}`, `disabled {plugin}`, `auth_type_missing {plugin, auth_type}`, `network_limit {plugin, max}`.
  - Warnings: `permission_denied {plugin, permission, target}`, `function_unknown {name}`, `changed {plugin}`.
- **Rejected:** wasmi (UC56 names wasmtime); extism (`ureq` + WASI, against AR-81); component model / WIT (fixtures would need a wasm toolchain); fuel (not "5 s").

**D-d · Permissions are declared in the manifest, approved one by one, and enforced by the host.**
- **Network:** `http` goes through `plugin_send`, built like `script_send` (Sendrook proxy and TLS, its own console entry).
  - Before sending, the pure `grants::host_allowed` checks the URL: `http`/`https` only; host case-insensitive, port ignored; `*` matches one or more whole labels; `*.x.com` does not match `x.com`; an IP matches only itself.
  - Install refuses a glob that is `*` or wildcards one of the last two labels. No redirects are followed (the guest gets the 3xx); no cookie jar, auth, scripts or history; at most 20 requests per call; response body ≤ 8 MiB, with a `truncated` flag.
  - Plugin strings are never template-resolved, or `{{secret}}` in a URL would bypass the secrets grant.
- **Variables:** the prefix matches `^[a-z][a-z0-9_]{0,31}$`; a prefix another plugin already uses → `plugin.prefix_taken`.
  - `<prefix>.*` reads and writes touch only the plugin's in-memory overlay (session globals via `apply_writes`; no file, no keychain), so `{{cognito.token}}` works in later sends. Every value is masked.
  - Keys without the prefix: `var_set` is always denied; `var_get` needs `secrets`.
- **Secrets:** `var_get` of any key returns the resolved value, secret rows included (filled like `script_send`); the value is added to `AuthApplied.secrets`.
- **Denied call:** the guest gets `{"error": {"code": "plugin.permission_denied"}}` and can fall back. The warning goes to the send diagnostics and the console; there is no trap.
- **Approval UX:** a `New` plugin shows the attention card with one checkbox per request, all ticked except secrets (as in the mockup). "Approve and Enable" → `plugin_approve(id, ticked ∩ requested)`; "Don't Enable" → `Disabled`. Afterwards the card is plain, and a checkbox change → `plugin_set_grants`. Turning the Switch on for a `New` plugin moves focus to Approve; it never enables silently (AR-130).
- **Trust:** independent of workspace trust (M5A). Plugins are code the user installed; a workspace can only reference one by id.
- **Rejected:** a single grant (the artboard has three boxes); trapping on denial (no fallback); reading user variables under the variables grant (the mockup says "only variables it creates").

**D-e · Kinds: all four are in scope, none deferred, because UC56 and the ROADMAP name them.**
- **auth:**
  - Model: `Auth::Plugin(PluginAuth {plugin, auth_type, fields: BTreeMap<String, String>, extra})`, YAML `type: plugin`.
  - Format: `PLUGIN_FORMAT_VERSION = 11` and `CURRENT_FORMAT_VERSION` 10 → 11, plus `uses_plugin_auth`. A version-10 build opens such a workspace read-only.
  - `apply_auth` gets a new arm: interpolate the fields, call `sr_auth {auth_type, fields, method, url, headers}`, get `{headers, query}`. Headers have origin `Auth`, and a header the user typed wins.
  - Every produced value and every `secret` field goes to `out.secrets`. `WireAuth` is untouched.
  - Export: Postman, HAR, OpenAPI and snippets → `export.auth_unsupported`. Save as Template blanks the `secret` fields (AR-83).
  - UI: `AuthEditor` shows a separator, then "<label> (Plugin)", with fields from the catalog.
- **template function:** `{{$<ns>.<fn>}}`, no arguments in v1. It is already a `Dynamic` token, so the TS tokenizer does not change.
  - Add `References.functions` (one entry per occurrence) and `TemplateValues.functions: Option<&mut dyn FnMut(&str) -> Option<String>>`; every struct literal must be updated.
  - Values are computed before `resolve`, on the blocking pool, outside the session guard.
  - Unknown name → `plugin.function_unknown`; preview leaves the token as typed. Host access is `log` only; suggestions come from `VariableContext`.
- **importer:** used only when `sendrook_import::detect` fails.
  - Enabled importers with a matching extension get `sr_import_detect {file_name, text}` → `{score}`. The best score above 0 gets `sr_import_parse` → `{collections, environments, warnings}`, parsed strictly into model types.
  - Model: unit `ImportFormat::Plugin` plus `ImportSource.plugin: Option<PluginRef {id, label}>`.
  - Text input only, ≤ 8 MiB; host access `log` only.
- **theme:** data, no wasm. On load or enable, `register_external_theme("plugin:<id>:<slug>", ThemeSource::Plugin {plugin_id}, bytes)`; disable or remove unregisters. These themes show in Settings and in the gallery.
- **Load:** `EngineShared::new` reads the manifests and checks sha256 without compiling, so plugin themes are there at first paint. Modules compile on first call.
- **Rejected:** a data-carrying `ImportFormat::Plugin(String)` or `DynamicVar` (both break `Copy`); running wasm inside `resolve` (it holds the session guard, so it blocks and can deadlock); themes as package files (path handling).

**D-f · A workspace that uses `Auth::Plugin`, opened on a machine without the plugin, still opens and keeps its data; sends fail closed.**
- **Open and save:** work as usual; `plugin`, `auth_type`, `fields` and `extra` round-trip byte-stable.
- **Send:** stops before the wire with `plugin.not_installed {plugin}`, `plugin.disabled {plugin}` (status `New` or `Disabled`), or `plugin.auth_type_missing` (an update dropped the type). Nothing goes out unauthenticated.
- **UI:** the Auth editor shows "<plugin> · <auth_type> (not installed)", the raw fields stay editable as key/value, and a banner links to Extensions.
- **CLI:** `sendrook send` exits 2 with the `sendrook.send/1` error JSON. `sendrook run` marks the item errored and goes on. With the plugin approved under `SENDROOK_DATA_DIR`, the CLI sends the same wire as the app (AR-04).
- **Rejected:** sending without auth plus a warning (leaks unauthenticated requests); dropping the fields (data loss).

**D-g · UI: a Plugins section in the M11A Extensions window, matching the mockup's Cognito state.**
- **Sidebar:** Plugins comes above Themes. Rows are `IconTile` (puzzle) + name + badge: `new` for New, `off` for Disabled, none when enabled.
- **Detail:**
  - Toolbar: the name, subtitle "Plugin · WASM · <version> · <file>", Remove (with an `Alert`), a Switch.
  - Body: the manifest description (untranslated); the permission card, using a new kit prop `Card attention`, whose Don't Enable / Approve buttons show only while `New`; an info card with Provides (one line per kind), Limits "5 s per call · 64 MB memory" and Source (`~`-shortened); then the Themes gallery.
- **Install from File…:** a native menu with Files… (`*.wasm`, `*.sendrook-theme.json`) and Folder…. Replacing asks first, and the new item is selected.
- **IPC:** `plugin_list`, `plugin_preview`, `plugin_install`, `plugin_approve`, `plugin_set_enabled`, `plugin_set_grants`, `plugin_remove`, plus the event `plugins://changed` (`PluginCatalog`) to every window, so the auth menus refresh.
  - Capabilities: `extensions.json`, and `plugin_list` in `default.json`. Strings: `extensions.ftl` and `auth.ftl`, en and vi.
- **Fidelity:**
  - Fixture: Cognito Auth `new` and selected, Faker Functions enabled, Thunder Importer `off`.
  - Delete every `"phase": "M11B"` exempt in `extensions-light/-dark`, including the app-side "theme toolbar".
  - Re-measure the regions on the mockup DOM: sidebar (Plugins, Themes, Templates), plugin detail, Themes gallery (near y 494), foot bar. Masks: traffic lights, and D65 on the Cognito row.
  - `auth-types-light`: add a plugin type to the fixture and drop the M11B mask; the item stays inside the native-menu mask.
  - Gates: `no-m11b-phase-masks` and `responsive.js --check`. Capture last, because a later UI or ftl edit makes the captures stale.
- **Rejected:** a separate Plugins window; a `kbd` caption in a native `<select>` (it cannot be drawn).

**D-h · Security and tests.**
- **Security:**
  - wasm is untrusted and is validated with `wasmparser` at install. An import outside `sendrook` → `plugin.import_unknown`; there is no WASI linker at all, which is stricter than AR-130's "minimal WASI".
  - The source is canonicalised and read with `O_NOFOLLOW` as a regular file (M4C); a symlink → `plugin.path_unsafe`. The store folder is named by the validated `id`.
  - Logs reach the console only (4 KiB per line, 500 lines); `tracing` never carries values (AR-72).
- **Tests:**
  - Fixtures are committed `.wat` files under `crates/plugin/tests/fixtures/`, turned into bytes at test time with `wat::parse_str`.
    - The manifest goes in via `(@custom "sendrook-plugin" …)`, and the local server port is substituted into the text first, so CI needs no wasm target.
    - Set: `auth_const`, `auth_http`, `fn_const`, `import_const`, `theme_only` (empty module), `loop`, `grow`, `wasi`, `bad_ptr`.
  - The demo `examples/plugins/token-auth.wasm` (glob `localhost`, against an M9B mock) is committed, and a test checks it equals `wat::parse_file` of its `.wat`.
  - Pure unit tests cover globs and the manifest. Engine runner tests and the `m11b::` acceptance tests run on localhost (AR-101).
- **Rejected:** a `wasm32` build step (CI cost); untested committed blobs (they drift).

**NEEDS-CONFIRM** (each has a default, so planning continues):
1. **Cranelift JIT:** release builds grow by about 8–12 MB and clean builds take about 60–120 s longer `[INFERENCE]`. M13 signing then needs `com.apple.security.cs.allow-jit` or a switch to Pulley. Default: Cranelift now; M13 decides, and `Config` sets the target in one place.
2. **Tighten AR-130:** change "WASI tối thiểu" to "no WASI; network only through the engine to approved hosts; no redirects". An AR edit needs the user. Default: the code follows the stricter rule; the AR text waits for confirmation.
3. **Updates:** an update that does not widen permissions keeps its approval (Chrome model). Default as stated; the alternative is approving again after every byte change.
4. **Untrusted workspaces:** plugin auth runs there, like the built-in auth types. Default: yes.
