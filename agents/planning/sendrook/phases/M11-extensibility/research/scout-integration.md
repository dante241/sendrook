# M11-extensibility — scout: integration (themes, templates, contracts, harness, sizing)

## Summary
- **Split M11.** Make **M11A** = UC60 themes + UC64 templates/snippets + the Extensions window shell (about 30 AC, `format_version` stays 10). Make **M11B** = UC56 WASM plugins, including "theme via plugin" (about 34 AC, `format_version` 11, new crate `sendrook-plugin` on `wasmtime`). Together they come to about 64 AC; recent phases had 30–34 (M10 = 30, M9B = 34). The roadmap demo, "cài plugin auth tuỳ biến từ file" (install a custom auth plugin from a file), belongs to M11B.
- **Themes:** a JSON file `*.sendrook-theme.json` with the schema id `sendrook.theme/1`. Its colour keys are a fixed allowlist of `tokens.css` token names, and fonts are `ui` / `mono`. Validation runs in the engine and reports problems as `Diagnostic` codes `theme.*`.
  - Installed themes live in the **settings folder** (the parent of `settings_path`), not in the data dir and not in the workspace.
  - The two built-ins (Sendrook Default and Nord) are compiled into the binary.
  - The chosen theme is a new field, `UserSettings.theme_id`.
- **Templates:** they live in the **workspace** under a new top-level `templates/` dir, which is git-friendly. A request template is `templates/<slug>.req.yaml`, which is exactly the request format. A snippet is `templates/<slug>.snippet.yaml` holding `{name, description, headers, body}`.
  - Like `specs/` (M9A D2), this needs no format bump: `Loader` only walks `collections/` and `environments/`, and `save_with` only touches indexed files.
- **Templates reuse existing engine calls:** create-from-template goes through `Engine::insert_node`, the same path as `create_request`. Insert-snippet is an engine method that builds a `RequestEdit::Headers` / `RequestEdit::Body` and applies it through `edit_request`, so the draft, dirty flag and undo come for free.
- **M3B/M5A contracts are present:** `auth::effective_auth`, `auth::apply_auth`, `Engine::inherited_auth`, `Engine::{workspace_trust, set_workspace_trust}`, `SendContext`, `sendrook_script::{Limits, Host}` all exist.
  - **Drift:** the roadmap says `SendContext.scripts: ScriptMode (Ask|Skip|Allow)`, but the code has `SendContext.untrusted_scripts: UntrustedScripts ("ask"|"skip"|"run")`.
  - `Limits::default()` is 5000 ms / 64 MiB, the same as the artboard's "5 s per call · 64 MB memory".

## Files
- `crates/model/src/user.rs`: `UserSettings` (`theme: Theme`, `editor_font`, `editor_font_size`, `ui_zoom_pct`, `trusted_workspaces`, `mock_servers`, …) and `enum Theme {System, Light, Dark}`. It has no `theme_id` or accent field yet.
- `app/src-tauri/src/commands/settings.rs`: `settings_get`, and `settings_set(settings, expected_revision)` → `apply_shell` → `emit("settings://changed")`.
- `app/src-tauri/src/appearance.rs`: `native_theme(&Theme)` and `apply_native_theme`. `native_theme` is also called by 6 window builders in `windows.rs`.
- `app/ui/src/lib/styles/window-look.ts`: `windowLook().settings(s)` sets `--editor-font`, `--editor-font-size`, `--ui-zoom` and `data-theme`. `appearance.ts::applyAppearance` writes `--accent`, `--fg-on-accent`, `--accent-tint`, `--sel-fg`, `--focus` from the system accent.
- `app/ui/src/lib/styles/tokens.css`: `:root` (light) and `:root[data-theme='dark']`. Tokens include `--bg*`, `--fg*`, `--sep`, `--accent`, `--focus`, `--c-*` (syntax), `--font`, `--mono`, `--fs-chrome`, plus the `prefers-contrast` and `prefers-reduced-motion` blocks.
- `locales/en/settings.ftl`: `settings-theme`, `settings-theme-{system,light,dark}`.
- `docs/design/sendrook-ui/source/Settings.dc.html`, Appearance tab, has a second box with a "Theme · Installed from a theme file or plugin" pop-up (default "Sendrook Default"). `Extensions.dc.html` (`UI-HANDOFF.md`: `routes/Extensions.svelte`, UC56/60/64).
- `tools/fidelity/screens.json`: pair `auth-types-light` has one mask `"phase": "M11"` ("Amazon Cognito · Plugin" auth type), which M11B must draw and unmask. No Extensions pair exists yet.
- `crates/workspace/src/lib.rs`:
  - Layout constants `MANIFEST`, `COLLECTIONS`, `ENVIRONMENTS_DIR`, `REQ_EXT`; `*_FORMAT_VERSION` 2…10.
  - `save_with` computes `format_version` as the max of `uses_*` and `kinds_format_version`.
  - `open`: `format_version > CURRENT_FORMAT_VERSION` → read-only + `workspace.format_too_new`.
  - `read_request_file(path)`.
- `crates/workspace/src/specs.rs`: `SPECS_DIR`, `list_specs`, `read_spec`, `write_spec`, `spec_revision`, `is_spec_file`. This is the **precedent for `templates/`**: a separate per-file store, not in `Workspace`/`FileIndex`.
- `crates/workspace/src/watch.rs::ignored`: skips the root, `.sendrook` and `.tmp*`.
- `crates/engine/src/watch.rs::start`: partitions a batch into spec paths (→ `spec_events`, with own-write skip via `spec_seen`) and the rest (→ `reload` unless it is under `.git`), then calls `git.request_refresh()`.
- `crates/engine/src/ops.rs`: `create_item(parent, NewItem, name, index)`, `create_request(parent, name, index, kind)` → `insert_node` → `commit` + `tree`, `duplicate_item`.
- `crates/engine/src/drafts.rs`: `edit_request`, `save_request`. `crates/model/src/edit.rs`: `RequestEdit::{Headers, Body, Auth, …}`, `Request::apply`.
- `crates/engine/src/data_dir.rs`: a data-dir move copies only `history.sqlite*` and `cookies/` (`MoveStep::{CopyDb, CopyCookies, …}`).
- `crates/cli/src/main.rs::cli_engine`: `data_dir: None`, `settings_path()` = `$SENDROOK_DATA_DIR/settings.json` or `default_data_dir(APP_IDENTIFIER)`.
- Auth / trust / script seams for M11B:
  - `crates/engine/src/auth.rs`: `effective_auth(anc, req) -> (Auth, HeaderOrigin)`, `apply_auth(engine, req, auth, owner, jwt_key, ctx, keep, cancel) -> AuthApplied {secrets, warnings}`.
  - `crates/model/src/auth.rs`: `enum Auth` (tagged `type`, snake_case).
  - `crates/engine/src/trust.rs`: `gate`, `command_gate`, `census_of`, `origin`.
  - `crates/script/src/lib.rs`: `Limits {timeout_ms, memory_bytes}`, `trait Host { send_request }`.
  - `crates/template/src/lib.rs`: `TemplateValues {dynamic: Option<&mut dyn FnMut(DynamicVar) -> String>, …}`, `classify` (`$…` → `TokenKind::Dynamic`), `dynamic_var` (only `$uuid`, `$timestamp`, `$randomInt`).
- `deny.toml` already allows `Apache-2.0 WITH LLVM-exception` (wasmtime/cranelift). `wasmtime` is **not** in `Cargo.lock`.

## Architecture

### 1. Theme file (UC60), recommended
- **Format: JSON**, file name `<slug>.sendrook-theme.json`, max 64 KiB.
  - Why JSON: the UI reads it as is (no YAML parser in UI); it matches VS Code / iTerm sharing habits; and a plugin's theme kind (M11B) returns the same JSON.
- **Example (Nord):**
  ```json
  {
    "schema": "sendrook.theme/1",
    "name": "Nord",
    "author": "Arctic Ice Studio",
    "dark": {
      "colors": { "bg": "#2e3440", "bg-2": "#3b4252", "fg": "#eceff4", "accent": "#88c0d0", "c-str": "#a3be8c" },
      "fonts":  { "mono": "JetBrains Mono" }
    }
  }
  ```
- **Variants:** `light` and/or `dark`, at least one.
  - A theme with both follows the existing `UserSettings.theme` (System/Light/Dark).
  - A theme with one variant forces that base. The Light/Dark/Auto segment then shows it as fixed, and `native_theme` must use that base.
  - Missing keys fall back to `tokens.css` of the same base, so a partial theme is valid.
- **Keys (allowlist `THEME_COLOR_KEYS`):** the palette tokens of `tokens.css` (`bg`, `bg-2`, `bg-3`, `bg-sheet`, `bg-elev`, `bg-sidebar`, `bg-toolbar`, `bg-menu`, `fg`, `fg-2`, `fg-3`, `fg-ph`, `fg-on-accent`, `sep`, `accent`, `focus`, the status / method colours, and every `c-*`).
  - A UI test pins that each key is a declared custom property in `tokens.css :root` and in the dark block, so a token rename breaks the test rather than silently dropping keys.
  - Font keys are `ui` (→ `--font`) and `mono` (→ `--mono`). `editor_font` in settings still wins for the editor.
- **Validation:** a pure function `theme::parse(bytes, file_name) -> Result<(ThemeDef, Vec<Diagnostic>), ThemeError>` in the engine (module `themes.rs`), unit-tested like `sendrook_import` parsers.
  - Errors: `theme.syntax {line, column}`, `theme.schema_unsupported {schema}`, `theme.name_missing`, `theme.no_variant`, `theme.too_large`.
  - Warnings, where the entry is dropped and the default is used: `theme.unknown_key {key}`, `theme.invalid_color {key, value}`, `theme.invalid_font {key}`.
  - Warning only: `theme.low_contrast {pair, ratio}` when `fg`/`bg` or `fg-on-accent`/`accent` is below 4.5, computed in Rust as the same WCAG math as `color.ts`.
  - Valid colours: `#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`, `rgb()`/`rgba()` with numbers only. **Reject** `var(`, `url(`, `;`, `{`, `}`, `\`, `expression(`: these are CSS-injection or remote-fetch vectors.
  - Valid fonts: 1–4 family names, each `[\p{L}\p{N} _.-]{1,64}`. The UI appends `, var(--font)` / `, var(--mono)` fallbacks.
- **Storage:** `<settings dir>/themes/<slug>.sendrook-theme.json`, where `settings dir` = `settings_path.parent()`.
  - Not `data_dir`: `data_dir.rs` moves only history and cookies, and the CLI has `data_dir: None`.
  - Not the workspace: per-machine look, like AR-124 for language.
  - Built-ins are embedded with `include_str!` (`sendrook-default` has no colour overrides and both variants; `nord` is dark only). Ids are `builtin:sendrook-default` / `builtin:nord`. They can't be removed (`theme.builtin_readonly`).
- **Import, export and share:**
  - `theme_preview(path)` → `ThemePreview {theme, warnings, replaces: Option<id>}`.
  - `theme_install(path, replace)`: atomic write; a duplicate name gets `name (2)`, the same rule as environments.
  - `theme_remove(id)`: Trash, with undo, as in M4R.
  - `theme_export(id, path)` writes normalised JSON. Sharing is the file itself, and "Import Theme…" accepts it.
- **Engine / IPC (AR-03 thin shell):**
  - Engine on the idle / shared engine: `Engine::{themes() -> Vec<ThemeInfo{id, name, source: ThemeSource(Builtin|File|Plugin{plugin_id}), variants, swatch}>, theme(id) -> ThemeDef, theme_preview, theme_install, theme_remove, theme_export}`.
  - Tauri commands `theme_*` in a new `commands/themes.rs`, each body ≤ 20 lines, plus the `build.rs` list, `capabilities/{default,settings,extensions}.json` and regenerated `bindings.ts`.
  - Event `themes://changed` via `windows::emit`.
  - The selection is `UserSettings.theme_id: Option<String>` (`None` = Sendrook Default; a missing file falls back to default + `settings.theme_missing`), saved through the existing `settings_set`.
- **UI application:**
  - `windowLook.settings` resolves the variant, sets/removes `--<key>` on `<html>`, and must re-run `applyAppearance` afterwards.
  - Decision: a theme's `accent` wins over the system accent. With no `accent` the system one stays, matching Settings' "Accent and highlight · Follow System Settings".
  - `native_theme` must take the resolved base, not only `Theme`.

### 2. Templates and snippets (UC64), recommended
- **Storage: workspace `templates/`** (team-shared through git; values usually contain `{{var}}` of that workspace).
  - `templates/<slug>.req.yaml` is the same YAML as a collection request (read with `read_request_file`). The kind badge is "request".
  - `templates/<slug>.snippet.yaml` is `{name, description, headers: [KeyValue], body?: Body}`, with at least one of `headers` / `body`. The kind badge is "snippet".
  - New module `sendrook_workspace::templates`, modelled on `specs.rs`: `TEMPLATES_DIR`, `list_templates`, `read_template`, `write_template`, `remove_template` (Trash via `TrashBin`), plus a revision for the expected-revision save. Symlinks that leave the root are rejected, as in `specs::real_dir`.
- **Format version:** stays 10. Old builds never walk `templates/` and `save_with` never deletes unindexed files; this is the same reasoning as M9A D2 for `specs/`.
  - A template whose `kind` this build doesn't know → `template.parse {path}` warning, skipped.
  - A request created from a template raises the workspace format through the normal `uses_*` in `save_with`.
- **Watcher:**
  - Partition `templates/` paths out of `rest` in `engine::watch::start`, like specs, so they go to a `template_events` broadcast → `templates://changed` and not to a full `reload`.
  - Skip own writes as `spec_seen` does.
  - `git.request_refresh()` still fires (M10 sidebar Git bar counts these files as plain files).
- **Engine API:**
  - `Engine::templates() -> TemplateList {items: Vec<TemplateInfo{path, name, kind: TemplateKind(Request|Snippet), method, request_kind}>, warnings}`.
  - `template_save_from_request(id, name) -> TemplateInfo` takes the current draft or saved request. Its id is re-generated on use, examples are not copied, and scripts and auth are kept.
  - `template_save_snippet(name, SnippetDef)`, `template_rename`, `template_delete -> DeleteReceipt`.
  - `create_request_from_template(parent: ParentRef, path, name, index) -> (Id, WorkspaceTree)` clones with `Id::new()` and calls the existing `insert_node`.
  - `insert_snippet(request_id, path, mode: SnippetInsert(Append|ReplaceBody)) -> RequestDraft`:
    - Headers: a row whose key matches case-insensitively replaces that enabled row; others are appended.
    - Body: `ReplaceBody` only replaces a non-empty body; otherwise it fails `template.body_exists` so the UI can confirm.
    - It runs as `edit_request(id, RequestEdit::Headers/Body)`, so AR-04 holds: the UI only picks.
  - No CLI verb (none requested).
- **UI:**
  - Extensions window section "Templates".
  - "New Request ▸ From Template ▸ …": add a command `new-request-template` plus palette rows.
  - "Insert Snippet ▾" on the request editor's Headers and Body tabs.
  - "Save as Template…" in the request tab context menu.
  - There is no artboard for the template detail pane, so build it from the kit (`lib/ui/*`).
- **Naming trap:** don't name Rust types `Template*` alone. The crate `sendrook_template` and the types `TemplateField`, `TemplateIssue`, `TemplateValues` already exist. Use `RequestTemplate`, `SnippetDef`, `TemplateInfo`, `TemplateKind`, and the error domain `template_file.*` or `snippet.*`, so codes don't collide with existing `template.*` interpolation warnings. Grep `locales/*/errors.ftl` for `template-` first.

### 3. M3B / M5A contracts (verified in code)

| Contract | Symbol (exists) | M11B use |
|---|---|---|
| M3B auth resolve | `engine::auth::effective_auth`, `Engine::inherited_auth` | unchanged; inheritance is generic over `Auth` |
| M3B auth apply | `engine::auth::apply_auth` (`match auth {…}`) | add an arm `Auth::Plugin(p)` → plugin call → `rows.headers` / `rows.query`, with every returned secret in `out.secrets` (AR-83 masking) |
| M3B model | `sendrook_model::Auth` (`#[serde(tag="type")]`) | new variant `Plugin(PluginAuth {plugin, config: BTreeMap<String,String>, extra})` → `format_version` **11** (`PLUGIN_FORMAT_VERSION`): an old build fails to deserialize the unknown `type`, and an unparsable request fails the whole `open` (M10 scout). `uses_auth` / `is_basic_or_none` need review |
| M3B network | `SharedOptions.network`, `send_options` | a plugin's network calls go through `sendrook_http::send` (AR-130), host-glob checked |
| M5A trust | `Engine::{workspace_trust, set_workspace_trust}`, `gate`, `command_gate`, `census_of` | plugins are user-approved per machine and do not need workspace trust. Apply approvals the way `trusted_workspaces` is stored: `UserSettings.plugins: Vec<InstalledPlugin{id, version, sha256, enabled, granted: PluginGrants}>`. A changed `sha256` drops the approval |
| M5A limits | `sendrook_script::Limits::default()` = 5000 ms / 64 MiB | the same numbers for plugins (artboard "5 s per call · 64 MB memory"): wasmtime epoch interruption + `StoreLimits` |
| M5A host | `sendrook_script::Host::send_request` | a pattern for the plugin host `http` call |
| M3 template | `TemplateValues.dynamic`, `classify`, `dynamic_var` | template-function plugins: add a `functions: Option<&mut dyn FnMut(&str, &[String]) -> Option<String>>` callback (crate stays pure), syntax `{{$<ns>.<fn>(…)}}` |
| `SendContext` | `sendrook_model::SendContext` (`untrusted_scripts`, not `scripts`) | update the roadmap wording |

### 4. Acceptance harness (precedent: M10)
- **Rust:** no new test binaries. Add `mod m11a;` / `mod m11b;` to `crates/engine/tests/acceptance_m5a/main.rs` and `app/src-tauri/tests/acceptance_m5a/main.rs`, and to `crates/cli` only if a CLI clause exists (M11B plugin auth in `sendrook send`). Run with filter `m11a::`, `--features acceptance`.
  - App tests: use `on_window` (probe + re-register) and `eventually` from `m9b/support.rs` / `acceptance_m2/main.rs`; never raw `listen` (KNOWLEDGE 2026-12-15, Tauri `listen_with_id` pending queue).
- **UI:** `pnpm -C app/ui test:acceptance tests/acceptance/m11a` (folders `m10/`, `m9b/`, … exist).
- **M10-GATE.steps step list:**
  - Acceptance: `accept-engine` / `accept-app` (`acceptance_m5a m10::`), `accept-git-lib`, `accept-model-git`, `accept-workspace-lib conflict::`, `accept-engine-runner-git`, `accept-layering`, `accept-ui`.
  - Quality: `fmt`, `clippy -D warnings`, `test-workspace` (after `rm -rf target/*/build/sendrook-*`), `test-i18n` (`unset CARGO_BUILD_BUILD_DIR`, touch `build.rs`), `ftl-no-em-dash`, `deny`, `ui-check`, `ui-test`, `ui-acceptance`.
  - Visual: `fidelity --screens …`, `responsive --check`, `responsive-git-screens` (9 rows, 0 findings), `no-m10-phase-masks`, `no-m10-fixture-pin`, `git-pairs-no-exempt`.
  - Crate boundaries: `gix-only-in-sendrook-git`, `git-crate-users`, `git-crate-deps`, `git-no-tokio`, `git-crate-no-fs-writes`.
  - Frozen surfaces: `format-version-10`, `npm-unchanged`, `no-new-test-binaries`, `no-test-targets`.
- **M11A gate:** the same list.
  - Replace the git steps with `themes-builtin-contrast` (Nord pinned in `contrast.test.ts`), `theme-keys-in-tokens`, `no-m11a-phase-masks`, `format-version-10`, and `lock-no-new-names` (no new crates).
- **M11B gate:**
  - `wasmtime-only-in-sendrook-plugin`, `plugin-crate-users` = `sendrook-engine`, `plugin-no-tokio` (sync on the blocking pool), `plugin-no-wasi-fs` (no `wasmtime-wasi` filesystem / preopen API used), `format-version-11`, `deny`, `no-m11-phase-masks` (incl. `auth-types-light`).
- **Fixture plugin:** commit `crates/plugin/fixtures/*.wasm` plus their source and a sha256 test, or write them as WAT and load with wasmtime's `wat` feature. CI must not need a `wasm32` target.
- **Flaky / gate traps (KNOWLEDGE):**
  - Stale `target/*/build/sendrook-*` from deleted worktrees → `rm -rf` before the final gate.
  - `CARGO_BUILD_BUILD_DIR` breaks the i18n parity probe.
  - Subscribe-before-start for event forwarders (`wait_reporting`).
  - Watcher burst tests: stage files outside, then `fs::rename` in a tight loop (`ac15_g`).
  - Any `app/ui/src` / `locales` change after a fidelity capture → "stale capture"; recapture.
  - Removing a fidelity mask breaks earlier-phase pin tests (`app/ui/src/dev/fixture*.test.ts`).
  - Red-first: keep test files small, rustfmt before `engine_red`, don't edit audited tests.
  - A new `UserSettings` field must be added to `fixture-data.ts` and `bindings.ts` regenerated (T45 failure).
  - perf tests flake only under full parallel load.

### 5. Phase sizing
- **M11A-themes-templates** (UC60 without the plugin source; UC64; the Extensions window with Themes + Templates working and the Plugins section as an empty state; `format_version` 10; no new crate).
  - AC estimate ≈ 30: model + codes 1; theme parse / validation 3; built-ins + install / remove / export 2; `theme_id` + UI apply + native base + accent precedence 3; Settings Appearance theme pop-up 1; templates store + watcher split 3; create-from-template 1; save-as-template 1; insert snippet 2; IPC / capabilities / events 2; Extensions window + sidebar + Themes grid 3; New Request ▸ From Template / Insert Snippet UI 2; i18n 1; fidelity + responsive 2; demo + gate 3.
  - Demo: "Import Theme… Nord → the whole app recolours and the setting survives a restart; Save as Template 'Paginated GET' → New Request ▸ From Template; Insert Snippet 'Tenant headers'".
- **M11B-wasm-plugins** (UC56 in full: auth, template-function, importer and theme kinds; manifest permissions; install from file or folder; CLI support; `format_version` 11; crate `sendrook-plugin` with `wasmtime` only).
  - AC estimate ≈ 34: crate layering / deny / deps 2; manifest + ABI 2; sandbox limits 2; install file/folder + validation 2; approval + store + sha pin 2; permission enforcement (net globs / own-prefix vars / secrets) 3; `Auth::Plugin` + format 11 + import/export drop warnings 3; template functions 2; importer 2; theme kind → M11A registry 1; CLI `send` 1; IPC 2; UI detail + permission card + toggle / remove / "new" badge 3; auth editor plugin type (unmask `auth-types`) 1; i18n 1; fidelity 2; demo + gate 3.
  - Demo: the roadmap's "cài plugin auth tuỳ biến từ file" (`cognito-auth.wasm` → Approve and Enable → a request with auth "Amazon Cognito · Plugin" sends a signed header).
- **Dependency:** M11B needs M11A, M3B and M5A. M11A needs only M4R (UI) and M9A (`specs/` precedent); it can start at once.
- **M11A must export for M11B:**
  - `ThemeSource::Plugin{plugin_id}` and a registry entry point `themes::register_external(id, ThemeDef)`, with `theme::parse` reused for plugin output.
  - The Extensions window (`window_open_extensions`, label `extensions-<ULID>` or a singleton, `?view=extensions`, `capabilities/extensions.json`) with a section seam for Plugins and "Install from File…" dispatching on extension (`.sendrook-theme.json` → theme now; `.wasm` / folder → `plugin.unsupported` until M11B).
  - Fidelity pairs `extensions-light/dark` with every plugin area masked `"phase": "M11B"`.
  - The `auth-types-light` mask re-tagged `"phase": "M11B"`.
  - Pins in `app/ui/src/dev/fixture*.test.ts` updated.
  - Settings-folder path helper `SharedOptions.extensions_dir()` (= `settings_path.parent()`), shared by `themes/` and the future `plugins/`.

## Bổ sung bản đồ
- **To add a theme colour key:** add the token to `tokens.css` (`:root` and the dark block) → `THEME_COLOR_KEYS` (engine `themes.rs`) → the pin test `theme-keys-in-tokens` → a contrast pair in `contrast.test.ts` if it is text-on-surface.
- **To apply the theme in every window:** `settings_set` (unchanged) → `settings://changed` → `windowLook().settings(s)` fetches `theme(id)` (cached; refetch on `themes://changed`) → `setProperty('--<key>')` → `applyAppearance(root, look)` with theme-accent precedence. Native: `appearance::native_theme` takes the resolved base; update all 6 window builders in `windows.rs` plus `apply_shell`.
- **To store per-user extension files:** `settings_path.parent()/themes|plugins`, not `data_dir`. `data_dir.rs` `MoveStep` copies only the DB and cookies, and the CLI has `data_dir: None`.
- **To add a workspace dir outside the model** (`templates/`, like `specs/`): `sendrook_workspace::<mod>` with `real_dir` symlink guard + revision → partition the paths in `engine::watch::start` before `rest` → broadcast + own-write skip map → `windows::forward_*_events` → UI store. No format bump.
- **To create a request from a template:** `read_request_file` → renew ids (`Id::new()`; look at `ops::renew` used by `duplicate_item`) → `Engine::insert_node(parent, index, Node::Item(Item::Request(r)))`.
- **To insert a snippet:** engine computes the merged `Vec<KeyValue>` / `Body` → `edit_request(id, RequestEdit::Headers|Body)`. Never merge in Svelte (AR-04).
- **To add a new auth type from a plugin (M11B):** `Auth::Plugin` → `kinds_format_version` / a `uses_plugins` check in `save_with` (11) → `apply_auth` arm → `export::*` drop warning (`export.auth_dropped`) → `auth-types` UI list → unmask the fidelity entry.

### Traps
- `applyAppearance` overwrites `--accent`, `--focus` and `--sel-fg` after any theme property; run order and precedence must be explicit.
- Theme values reach `style.setProperty`, so reject `url(` / `var(` / `;` server-side even though CSP limits fetches (AR-84).
- `Auth` is a tagged enum, so any new variant makes old builds fail `open` entirely. That needs `format_version` 11 and a pin update (`format-version-10` steps in earlier gates; store tests pin `CURRENT_FORMAT_VERSION + 1`).
- `UserSettings` has a `#[serde(flatten)]` unknown-key map (`& {[key]: Value}`), so new fields round-trip in old builds. Still, add `theme_id` / `plugins` to `fixture-data.ts` and regenerate `bindings.ts`.
- `templates/` changes currently trigger a full `reload` under the session lock until they are partitioned out.
- Roadmap wording `ScriptMode` ≠ code `UntrustedScripts`; plan text must use the code names.
- wasmtime adds a large compile and binary cost (cranelift). Keep it behind the `sendrook-plugin` crate only, check `deny`, and note it for M13 packaging size.

---

**Summary (≤ 30 lines)**
- The report file could not be created (read-only session, no write tool); the full report is above.
- Key findings:
  - `UserSettings.theme` is only `System|Light|Dark` today. The Settings artboard already shows a "Theme · Installed from a theme file or plugin" pop-up.
  - `Loader` walks only `collections/` and `environments/`, and `save_with` touches only indexed files. So a new `templates/` dir needs no format bump, the same as `specs/` (M9A D2).
  - `create_request` → `insert_node` and `edit_request(RequestEdit::Headers/Body)` are ready seams for create-from-template and insert-snippet.
  - The data-dir move copies only history and cookies, and the CLI runs with `data_dir: None`. So per-user themes and plugins belong in the settings folder.
  - M3B/M5A symbols exist (`effective_auth`, `apply_auth`, `inherited_auth`, `workspace_trust`, `SendContext`, `Limits` 5 s / 64 MB). Roadmap drift: `ScriptMode` is `UntrustedScripts` in the code.
  - One fidelity mask, `"phase":"M11"` on `auth-types-light`, is waiting for plugin auth.
- Recommended decisions:
  1. **Split** into M11A (themes + templates + Extensions shell, about 30 AC) and M11B (WASM plugins, about 34 AC). About 64 AC is too big for one phase, and M11B carries the risky new crate (wasmtime).
  2. **Theme file is JSON `sendrook.theme/1`** with light/dark variants and an allowlist of `tokens.css` keys. It's shareable, needs no YAML in the UI, and plugins emit the same thing.
  3. **The engine validates themes** and reports `theme.*` diagnostics, rejecting `url(` / `var(` / `;`. This follows AR-04/AR-120 and blocks CSS injection.
  4. **Themes are stored in `<settings dir>/themes`, with built-ins embedded.** The settings folder survives data-dir moves and the CLI can find it.
  5. **Templates go in workspace `templates/*.req.yaml|*.snippet.yaml`, `format_version` stays 10.** That's git sharing, and old builds ignore the dir.
  6. **Snippet insert runs through `edit_request`.** The draft, dirty flag and undo come for free, and the UI holds no business logic.
  7. **M11B adds `Auth::Plugin` with `format_version` 11.** Old builds fail `open` on an unknown tagged auth.
  8. **Plugin approvals live per machine in `UserSettings.plugins`, pinned by sha256, not tied to workspace trust.** Plugins are user-installed and sandboxed.
- Risks:
  - System accent overriding theme colours.
  - `native_theme` called in 6 window builders.
  - Stale fidelity captures and mask-pin breakage across phases.
  - wasmtime build size and time.
  - Fixture `.wasm` must not need a wasm32 toolchain in CI.
- AC estimate for this slice: M11A ≈ 30, M11B ≈ 34.