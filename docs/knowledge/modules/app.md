# sendrook-app (Tauri shell)

`app/src-tauri`: thin adapter over `sendrook-engine`. Every command is a ≤ 20-line wrapper; logic lives in the engine. Rules: `agents/planning/sendrook/ARCHITECTURE.md` (IPC contract, security, i18n).

## Startup
```mermaid
sequenceDiagram
  participant M as main → run()
  participant B as build_app
  participant S as startup.rs
  participant UI as App.svelte
  M->>M: main: sendrook_engine::transform::run_worker_if_requested() (argv[1] = --sendrook-transform-worker → serve one jq job, exit)
  M->>S: mark_started() (STARTED instant)
  M->>B: build_app(Builder, AppOptions { data_dir: app_data_dir(identifier), transform_worker: None })
  B->>B: app_state: create data dir, EngineShared::new(settings_path, transform_worker, data_dir) (loads settings.json; data_dir holds cookies/<workspace_id>.json), WorkspaceRegistry + idle Engine over it
  B->>B: manage AppState + SystemAppearance; plugin dialog; plugin "workspace-events" → forward(subscribe_console → console://changed); on_window_event
  B->>B: setup: apply_shell (native theme + menu::apply); appearance::watch
  UI->>B: window_bootstrap (label, window_key, workspace, tabs, SettingsSnapshot); app_info → startup_ms(), settings_error, platform, appearance
  UI->>UI: settings from the snapshot; theme + platform class + accent on the html element; one frame → window show(); open bootstrap.workspace (main: recent_workspaces[0])
```
- `app_data_dir` is computed by hand (platform data dir + bundle identifier) because `build_app` needs it before the app exists. Settings file: `<data_dir>/settings.json`.
- A `settings.json` that fails to load: defaults are used, `EngineShared::settings_error` reports it through `app_info`, and the file is **not** overwritten until a successful `settings_set` (`add_recent` skips saving while the file doesn't load).
- **Worker mode** is a process mode of the same executable, decided in `main` before Tauri starts: it is neither a Tauri command nor a shell permission, and the webview cannot start it. Tests pass `AppOptions.transform_worker` = `CARGO_BIN_EXE_sendrook-app`.
- Every window (`main` from `tauri.conf.json`, others from `windows::build_window`) is created hidden and shown by its UI once theme and accent are applied. Safety net in `build_app` (`on_page_load` Finished): still hidden 3 s later → Rust shows it. `startup_ms` is measured at the first `app_info` call.

## Window (macOS)
- `tauri.conf.json` (all platforms): window `main`, 1280×800, min 800×500, `visible: false`, no transparency; `app.macOSPrivateApi: true` sits here, not in the macOS file.
- `tauri.macos.conf.json`: its `app.windows` array **replaces** the base one, so it repeats label/title/size and adds `titleBarStyle: "Overlay"`, `hiddenTitle`, `trafficLightPosition`, `transparent` + `backgroundColor: "#00000000"`, `windowEffects` `sidebar` with `followsWindowActiveState` (native vibrancy behind the transparent webview; the UI keeps panes opaque and only the sidebar transparent).
- `app/src-tauri/Cargo.toml`: `tauri = { workspace = true, features = ["macos-private-api"] }` on the app crate's own entry; macOS-only target deps `objc2`, `objc2-app-kit`, `objc2-foundation`, `block2` (versions in `[workspace.dependencies]`).
- The UI draws its own drag region (`data-tauri-drag-region`) under the traffic lights; Windows/Linux keep the system title bar.

## System appearance
`appearance.rs`:
- `Rgba { r, g, b: u8, a: f32 }`, `Appearance { accent, focus_ring }` (registered via `.typ::<appearance::Appearance>()` in `specta_builder`), event `CHANGED_EVENT` = `appearance://changed` with an `Appearance` payload.
- `SystemAppearance` (managed state): last colours read plus, on macOS, the notification observer kept alive (dropping it unregisters).
- `watch(app)` (setup, main thread): reads `NSColor::controlAccentColor` / `keyboardFocusIndicatorColor` converted to sRGB, then observes `NSSystemColorsDidChangeNotification` on the main queue and emits `appearance://changed`. Off the main thread or outside macOS it does nothing and the appearance stays `None`.
- `to_rgba(Option<(f64, f64, f64, f64)>)`: clamps to [0,1], rounds channels to u8; `None` (no sRGB form) → `appearance: null`, no panic.
- `native_theme(&Theme)`: `System → None`, `Light/Dark → Some(...)`; `apply_native_theme` sets it on every webview window at setup and after each successful `settings_set`. Done in Rust so the UI needs no `allow-set-theme` permission.
- `AppInfo` (`commands/app.rs`) carries `platform: Platform` (`macos|windows|linux`, serde lowercase, `Platform::current()`) and `appearance: Option<Appearance>` (`SystemAppearance::current()`; `null` off macOS or when unreadable). No new command.

## Settings + recent workspaces
- Owned by the engine (`EngineShared` settings + `revision`), read through `AppState.idle`. `settings_get` → `SettingsSnapshot`; `settings_set(settings, expected_revision)` → `set_user_settings_checked` (`settings.stale_revision` when another window saved first), `apply_shell` (native theme; menu rebuilt only when `language` changed), then `settings://changed` with the snapshot to **every** window.
- `workspace_open` / `workspace_create` / `window_open` call `add_recent` after the engine succeeds.

## Menu
`menu.rs`: `labels(lang)` builds `MenuLabels` from `locales/<lang>/menu.ftl` via `Translator` (keys `menu-app-quit`, `menu-edit`, `menu-edit-undo` …). Submenus: app (`PRODUCT_NAME`, Quit) + Edit (predefined undo/redo/cut/copy/paste/select-all). No predefined Close Window, so Cmd/Ctrl+W reaches the webview. Language = settings `language` else `sys_locale::get_locale`. `MenuOverride` (managed state) receives the labels instead of installing a native menu — used by tests where menus can't be built off the main thread.

## Windows (`windows.rs`)
- `AppState { registry, idle, settings_path, windows }`; `windows: Windows { bound, tabs, transfers, forwarded, sends }`, `bound`: label → `Binding { engine, key, initial, booted }`. Labels: `main` (key `main`) and `workspace-<ULID>` (key `w-<ULID>` in `local.yaml`); `capabilities/default.json` covers `main` + `workspace-*`.
- **Caller is injected:** every command takes `WebviewWindow<R>` and resolves `engine(&window)` / `engine_and_key` / `tab_engine` from `AppState::binding(window.label())` — never from a label in the payload. `main` starts bound to the idle engine; an unknown non-main label is an error.
- `open_workspace` / `create_workspace` go through `WorkspaceRegistry` and rebind only the calling window. `open_workspace` on a root: the registry loaded it (`Some` snapshot) → that snapshot; still live (`None`) and another window is bound to that engine (`shown_elsewhere`) → join it as is (shared session: drafts, undo, watcher; snapshot of the live tree, no warnings); still live but no other window shows it — also the caller reopening its own workspace → `Engine::open_workspace` re-reads it from disk (new session). `forward_workspace_events` subscribes once per engine (`forwarded` weak list) and emits `workspace://changed` to `labels_of(engine)` only.
- **Tab ownership:** `Windows.tabs`: tab/view id → `Tab { owner, request, sending, view }`. `start_send` makes the caller owner (or `window.tab_not_owned`), cancels a running send in that tab; `end_send` keeps the last `ResponseView` and returns the current owner, so `finish_send` emits `response://<tab>` to whoever owns the tab **when the send ends** (`emit_to`, targeted). Per-tab response commands resolve through `tab_engine` (`check_owner`); `own_view` registers `example_open` views.
- `window_open(WindowTarget::Workspace|Request)` → `spawn_window` (hidden, theme set; `Binding.initial` = a fresh tab on the request for `Request`, none for `Workspace`, which binds to the live engine of that root as is; a detach transfer is registered before the window is built and removed if the build fails). `window_bootstrap` → `WindowBootstrap` (saved tabs via `window_local`; when the window saved none yet, `Binding.initial`; `transfer_id` for a detach target) and marks the binding `booted`. `workspace_local_set` → `windows::set_local` writes the window's entry, then clears `Binding.initial`, so a window that saved its tabs stops counting its opening tabs. UI: `bootstrapWindow` keeps those tabs, `takeBootTabs` gives them once to the first workspace `load`, which saves them at once only when the window was opened onto tabs (a plain workspace open writes no `local.yaml`); every in-flight tab-list save is registered with `holdEdits`, so detach waits for it (the pin travels). Detach: see [../flows/detach-tab.md](../flows/detach-tab.md).
- Detach target: a `window_ready` that fails (`window.transfer_expired` past the deadline, `window.transfer_failed` when the tab moved on or is sending) or a transfer that expires unanswered (`expire` after `TRANSFER_TIMEOUT`, 10 s) `discard`s the target: `release` + `destroy`.
- Close: `on_window_event` prevents `CloseRequested` and spawns `close_requested`: `unsaved_only_in(label)` = dirty requests (`dirty_requests`) this window shows (saved tabs, else `initial`) and no other window on the same engine shows. Non-empty → `window://close-requested` with those ids; the UI (`onCloseRequested`) asks per tab, then calls `window_close` → `release` (cancel owned sends, `close_response` of owned tabs, `remove_window_local` for non-main) → `destroy`. Empty → `discard` at once; drafts other windows show stay in the shared session. Only a `booted` window is asked: `on_page_load` `Started` calls `page_loading` (clears `booted`), so a window whose UI never loaded (or is reloading) closes at once. `Destroyed` also releases (idempotent).
- Navigation guard (`navigation-guard` plugin in `lib.rs`, predicate `windows::navigation_allowed`): every webview may only load the app's own origin (dev server in dev, `APP_ORIGIN` in release), `blob:` URLs of that origin (PDF preview) and exactly `about:srcdoc` / `about:blank` (HTML preview iframe); everything else is refused. External links go through `app_open_link` (http/https).

## Commands
- `commands/<domain>.rs` (`app`, `auth`, `collection`, `console`, `cookie`, `env`, `example`, `import`, `item`, `request`, `response`, `secret`, `settings`, `window`, `workspace`); names are `<domain>_<verb>`. Each calls one engine method, maps errors with `error_info` (→ `ErrorInfo { code, message, detail: e.args() }`); non-engine failures via `internal` (`engine.internal`).
- `request_send(tab_id, id, prompt_answers)`: `check_tab` (ASCII alnum, `_`, `-`; else `engine.invalid_tab`), `send_context` (`SendContext { prompt_answers, ..default }`; `Engine::missing_prompts` non-empty → returns `template.prompt_required` with detail `keys` (one per line) + `default:<key>` **before** `Started`, nothing sent), `start_send`, emits `ResponseEvent::Started` to the caller, spawns `finish_send` → `send_for_tab(tab, id, ctx, cancel)` → `Completed` / `Cancelled` / `Failed`. `request_cancel` → `cancel_send`.
- Variables (`commands/env.rs`, `item.rs`, `request.rs`): `env_list` → `environments`, `env_select(id?)` → `select_environment`, `env_create(name, expected_revision)`, `env_save(environment, expected_revision)`, `env_delete(id, expected_revision)`, `globals_set(variables, expected_revision)` → `EnvironmentSnapshot`; `item_config_get(id)` / `item_config_set(id, variables, headers, auth, expected_revision)` → `ItemConfig` (engine `set_item_config`); `vars_context(request_id)` → `VariableContext`; `request_inherited_headers(id)` → `Vec<InheritedHeader>`; `request_inherited_auth(id)` → `InheritedAuth`. Writes are CAS on the engine's `vars_revision` (`vars.stale_revision`); secret row values sent here are dropped (values only through `secret_*`). The selection (`active_env`) is owned by the workspace (shared by every window on that engine), not by a window. Every change reaches the windows bound to the engine as `workspace://changed` (`WorkspaceEvent.active_env` / `vars_revision`) through `forward_workspace_events` — UI side `listenWindow`.
- Secrets (`commands/secret.rs`): `secret_set(scope, key, value)`, `secret_reveal(scope, key) -> Option<String>`, `secret_unlock(passphrase)`, `secret_extract(request_id, field, start, end, name, scope, expected_revision) -> RequestDraft`.
- OAuth2 (`commands/auth.rs`): `auth_oauth2_authorize(owner_id)` (engine `oauth2_authorize` with `SendContext::default()`, then opens `authorize_url` / `verification_uri` through `commands::app::open_link`; a link that is not `http`/`https` → `app.invalid_link`, nothing opened, and the flow is cancelled with `oauth2_cancel` so its loopback listener does not linger), `auth_oauth2_wait(flow_id) -> TokenInfo` (while it waits, `forward_progress` emits `auth://<flow_id>` with `OAuth2Progress { flow_id, status }` to the calling window), `auth_oauth2_cancel`, `auth_oauth2_token_get`, `auth_oauth2_token_clear`.
- Cookies (`commands/cookie.rs`): `cookie_list`, `cookie_set`, `cookie_delete`, `cookie_clear` (CAS on the jar revision, return `CookieSnapshot`); `AppState::forward_cookie_events` (`windows.rs`) turns `EngineEvent::CookiesChanged` into `cookies://changed` (`CookiesChanged { revision }`) for every window bound to that engine. `CookiesChanged` / `OAuth2Progress` are event-only types registered with `.typ::<T>()`.
- Import / export: `import_preview_file(path)`, `import_preview_text(text)` → `ImportPreview` (nothing written), `import_commit(id, parent, expected_vars_revision)` → `ImportReport` (tree change reaches every window as `workspace://changed`); `request_export_snippet(id, lang)` → `Snippet` with `EnvironmentSelection::Active` (also Copy cURL); `collection_export(id, format, path)` → `ExportSaved`. `request_export_curl` is gone (contract test keeps it out).
- Console commands (`console_list/get/clear/copy`) take `State<AppState>` only and use `idle` — the console is process-wide, so every window sees the same entries; changes reach all windows as `console://changed { revision }` (the one untargeted engine event besides `settings://changed`). Copy over 1 MiB / 256 ids → `engine.console_limit`.
- `app_open_link(url)` → `open_link(url)`: `http_link` parses and allows `http`/`https` only (else `app.invalid_link`), then `tauri_plugin_opener::open_url` in Rust; the webview has no opener permission. Every URL the app opens in the browser (docs links, OAuth2 sign-in/device pages from a workspace's auth config) goes through `open_link` — never call `open_url` directly (a `file:`/custom-scheme authorize URL would launch a local handler).

## Want to change X → touch
| Want | Change |
|---|---|
| New IPC command | engine method ([engine.md](engine.md)) → wrapper `#[tauri::command] #[specta::specta]` taking `WebviewWindow<R>` (engine via `windows::engine`, tab commands via `tab_engine`) in `commands/<domain>.rs` → add to `collect_commands![…]` in `specta_builder` (`src/lib.rs`) → name in `COMMANDS` of `build.rs` (`AppManifest::commands`) → `allow-<cmd>` (`_`→`-`) in `capabilities/default.json` → `COMMANDS` in `tests/contract.rs` → `UPDATE_BINDINGS=1 cargo test -p sendrook-app --test bindings` → call via `ipc.call('<cmd>', { … })` (camelCase arg keys); check the capability also applies to `workspace-*` windows (`tests/windows.rs`) |
| New variables/environment command | engine method in `config.rs` / `vars.rs` (takes `expected_revision` when it writes, publishes `vars_event`) → wrapper in `commands/env.rs` (or `item.rs` for container config) → same registration steps as above; UI: `stores/env.ts` reloads `env_list` on `workspace://changed` when `vars_revision` grew (a selection-only event just updates `active`), `stores/vars.ts` re-reads `vars_context` on every `workspace://changed` |
| New IPC payload type | `#[cfg_attr(feature = "specta", derive(specta::Type))]` on the model type; event-only types need `.typ::<T>()` in `specta_builder` |
| New user setting | field on `UserSettings` (keep `extra`) → regen bindings → `SettingsScreen.svelte` + `settings.ftl` |
| New menu item | `MenuLabels` + `labels` + `build` → key in `locales/{en,vi}/menu.ftl` |
| New backend event | per-window: `windows::emit_to(app, label, …)` + UI `listenWindow`; app-wide: `app.emit` + `ipc.listen`; names only `[A-Za-z0-9-/:_]` |
| New per-window state | field on `WindowLocalState` (model) → `window_bootstrap` / `localOf` in `stores/workspace.ts` |
| What a closing window asks about | `unsaved_only_in` (which windows' tabs count) → `close_requested` → UI `onCloseRequested` in `lib/windows.ts` |
| Tabs a new window opens with | `Binding.initial` set in `windows::open` → `window_bootstrap` → `takeBootTabs` / `load` in `stores/workspace.ts` |
| Native window look (macOS) | `tauri.macos.conf.json` (repeat every base window field, the array replaces) + matching UI geometry tokens `--titlebar-height`, `--traffic-light-inset` |
| New system colour for the UI | read it in `appearance.rs` `macos::read` → field on `Appearance` → regen bindings → apply in the UI's appearance adapter |
| New window permission | add to `capabilities/default.json` and the exact set in `tests/contract.rs`; current window extras are `core:window:allow-start-dragging` (drag region) and `core:window:allow-show` (reveal after first paint) |

## Traps
- Without `AppManifest::commands`, Tauri allows every custom command by default — the allowlist only means something because `build.rs` sets it.
- JS args are camelCase (`tabId`) for snake_case Rust params.
- Generic commands are registered with a concrete runtime (`request_send::<tauri::Wry>`) in `specta_builder`.
- u64/i64 export as `number` (`dangerously_cast_bigints_to_number`); `bindings.ts` must be regenerated, never hand-edited (drift test fails).
- Clipboard is `navigator.clipboard` (the clipboard plugin's licence fails `cargo deny`); reveal goes through Rust `tauri_plugin_opener::reveal_item_in_dir` (`item_reveal`, `app_reveal_data_dir`), the frontend has no opener permission.
- `build.rs` creates `../ui/dist` because `generate_context!` needs `frontendDist` to exist.
- `cargo clippy/test --workspace` compiles Tauri: Linux needs webkit2gtk-4.1 dev packages.
- `macOSPrivateApi` / `macos-private-api` (needed for the transparent window) uses private AppKit API: fine for the signed + notarized dmg, **not** eligible for the Mac App Store. `cargo deny` passing says nothing about App Store eligibility.
- tauri-build compares the app crate's `[dependencies].tauri` features with the config merged for the target OS: keep `macOSPrivateApi` in the base `tauri.conf.json` and the feature on the app crate's `tauri` entry, or Linux/Windows builds report a feature mismatch.
- AppKit colours must be read on the main thread (`MainThreadMarker`): under libtest `watch` is a no-op, so real accent values and `appearance://changed` are checked by hand on a Mac.
- WebKit's CSS `AccentColor` is a fixed blue, which is why the accent travels through `AppInfo.appearance`.
- `core:default` already grants the menu permissions used by the UI's native context menus; no `core:menu:*` entry is needed.
- A held close only works while the window's UI answers: never emit `window://close-requested` to a window that is not `booted` (it would stay open forever); `page_loading` must keep clearing `booted` on every page load.
- `close_requested` must not ask about drafts another window on the same engine shows, and closing without asking must not discard them: the draft lives in the shared session.
- `window_open` on a workspace ignores the registry snapshot: if that root is live it joins the session as is, never re-reads it (that would drop other windows' drafts).
- `app_state` builds `SharedOptions` without `secret_store`, so the app uses the engine's default store (OS keychain, else `.sendrook/secrets.age`): app tests cannot inject `MemoryStore`; keep store-dependent success paths in engine tests.

## Verify
`cargo test -p sendrook-app` (`--lib`: `http_link` scheme check; `--test contract`: command list, `<domain>_<verb>`, body ≤ 20 lines, capabilities, CSP, error shape; `--test ipc`: settings round-trip, recent workspaces, menu labels/rebuild, `startup_ms`, send events, prompt-required before `Started`, `app_info`, theme after `settings_set`; `--test windows`: window creation, bootstrap, ownership, targeted events, detach, close, settings broadcast, link opener; `--test cookies_ipc`: cookie commands + `cookies://changed`; `--test bindings`: drift; `--features acceptance --test acceptance_m3b` / `acceptance_m3` / `acceptance_m2` / `acceptance_m1b`). Event-loop-only behaviour (closing `main` keeps the app running, quitting after the last window, minimum size) is not reachable on `MockRuntime`: check on the real app (`pnpm -C app/ui tauri dev`).
