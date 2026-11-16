# sendrook-app (Tauri shell)

`app/src-tauri`: thin adapter over `sendrook-engine`. Every command is a ≤ 20-line wrapper; logic lives in the engine. Rules: `agents/planning/sendrook/ARCHITECTURE.md` (IPC contract, security, i18n).

## Startup
```mermaid
sequenceDiagram
  participant M as main → run()
  participant B as build_app
  participant S as startup.rs
  participant UI as App.svelte
  M->>S: mark_started() (STARTED instant)
  M->>B: build_app(Builder, app_data_dir(identifier))
  B->>B: app_state: create data dir, Engine::new()
  B->>S: load_settings(settings.json) → (UserSettings, Option<ErrorInfo>)
  B->>B: engine.set_user_settings; manage AppState + SystemAppearance; plugin dialog; plugin "workspace-events" → forward_workspace_events
  B->>B: setup: menu::apply(settings); appearance::apply_native_theme(settings.theme); appearance::watch
  UI->>B: app_info → startup_ms() (first call logs `startup_ms=<n>` to stderr), settings_error, platform, appearance
  UI->>UI: settings.load(system_locale); theme + platform class + accent on the html element; one frame (one task while the document is hidden) → window show(); settings_error → toasts.error; open recent_workspaces[0]
```
- `app_data_dir` is computed by hand (platform data dir + bundle identifier) because `build_app` needs it before the app exists. Settings file: `<data_dir>/settings.json`.
- A `settings.json` that fails to load: defaults are used, the error is kept in `AppState.settings_error`, reported by `app_info`, and the file is **not** overwritten until a `settings_set` (`record_recent` skips saving while the file doesn't load).
- Engine events: `Engine::subscribe` → emitted as `workspace://changed` (lagged receivers skip, closed ends).
- The window `main` is created hidden (`visible: false` in both configs) and only shown by the UI once theme and accent are applied, so startup never paints the wrong theme. Safety net in `build_app` (`on_page_load` Finished): if the window is still hidden 3 s later, Rust shows it, so a broken UI never leaves the app invisible. `startup_ms` is measured at the first `app_info` call, before the window is shown.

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
- Owned by Rust (`UserSettings` inside the engine). `AppState.settings_error` mutex doubles as the single write lock: `settings_write()` is held by `settings_set` and `startup::record_recent` across read → change → write.
- `settings_set` keeps the engine's own `recent_workspaces` (a stale UI copy never drops entries), saves atomically, clears `settings_error`, applies, re-applies the native window theme (`appearance::apply_native_theme`), and calls `menu::apply` when `language` changed.
- `workspace_open` / `workspace_create` call `record_recent` (`UserSettings::push_recent`) after the engine succeeds.

## Menu
`menu.rs`: `labels(lang)` builds `MenuLabels` from `locales/<lang>/menu.ftl` via `Translator` (keys `menu-app-quit`, `menu-edit`, `menu-edit-undo` …). Submenus: app (`PRODUCT_NAME`, Quit) + Edit (predefined undo/redo/cut/copy/paste/select-all). No predefined Close Window, so Cmd/Ctrl+W reaches the webview. Language = settings `language` else `sys_locale::get_locale`. `MenuOverride` (managed state) receives the labels instead of installing a native menu — used by tests where menus can't be built off the main thread.

## Commands
- `commands/<domain>.rs` (`app`, `item`, `request`, `response`, `settings`, `workspace`); names are `<domain>_<verb>`. Each takes `State<'_, AppState>`, calls one engine method, maps errors with `error_info` (→ `ErrorInfo { code, message, detail: e.args() }`); non-engine failures via `internal` (`engine.internal`).
- `request_send(tab_id, id)`: `check_tab` (ASCII alnum, `_`, `-`; else `engine.invalid_tab`), stores a `CancellationToken` in `AppState.inflight` (cancels a previous send in that tab), emits `response://<tab_id>` `ResponseEvent::Started`, spawns `finish_send` → `send_for_tab` → `Completed` / `Cancelled` / `Failed`. `request_cancel` cancels and returns whether one was running.

## Want to change X → touch
| Want | Change |
|---|---|
| New IPC command | engine method ([engine.md](engine.md)) → wrapper `#[tauri::command] #[specta::specta]` in `commands/<domain>.rs` → add to `collect_commands![…]` in `specta_builder` (`src/lib.rs`) → name in `COMMANDS` of `build.rs` (`AppManifest::commands`) → `allow-<cmd>` (`_`→`-`) in `capabilities/default.json` → `COMMANDS` in `tests/contract.rs` → `UPDATE_BINDINGS=1 cargo test -p sendrook-app --test bindings` → call via `ipc.call('<cmd>', { … })` (camelCase arg keys) |
| New IPC payload type | `#[cfg_attr(feature = "specta", derive(specta::Type))]` on the model type; event-only types need `.typ::<T>()` in `specta_builder` |
| New user setting | field on `UserSettings` (keep `extra`) → regen bindings → `SettingsScreen.svelte` + `settings.ftl` |
| New menu item | `MenuLabels` + `labels` + `build` → key in `locales/{en,vi}/menu.ftl` |
| New backend event | emit from Rust; UI `ipc.listen`; names only `[A-Za-z0-9-/:_]` |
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

## Verify
`cargo test -p sendrook-app` (`--test contract`: command list, `<domain>_<verb>`, body ≤ 20 lines, capabilities, CSP, error shape; `--test ipc`: settings round-trip, recent workspaces, menu labels/rebuild, `startup_ms`, send events, `app_info` platform/appearance, `native_theme`, theme at startup and after `settings_set`; `--test bindings`: drift; `--features acceptance --test acceptance_m1b`: window config, capabilities, appearance). Run the app: `pnpm -C app/ui tauri dev`.
