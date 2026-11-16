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
  B->>B: engine.set_user_settings; manage AppState; plugin dialog; plugin "workspace-events" → forward_workspace_events
  B->>B: setup: menu::apply(settings)
  UI->>B: app_info → startup_ms() (first call logs `startup_ms=<n>` to stderr), settings_error
  UI->>UI: settings.load(system_locale); settings_error → toasts.error; open recent_workspaces[0]
```
- `app_data_dir` is computed by hand (platform data dir + bundle identifier) because `build_app` needs it before the app exists. Settings file: `<data_dir>/settings.json`.
- A `settings.json` that fails to load: defaults are used, the error is kept in `AppState.settings_error`, reported by `app_info`, and the file is **not** overwritten until a `settings_set` (`record_recent` skips saving while the file doesn't load).
- Engine events: `Engine::subscribe` → emitted as `workspace://changed` (lagged receivers skip, closed ends).

## Settings + recent workspaces
- Owned by Rust (`UserSettings` inside the engine). `AppState.settings_error` mutex doubles as the single write lock: `settings_write()` is held by `settings_set` and `startup::record_recent` across read → change → write.
- `settings_set` keeps the engine's own `recent_workspaces` (a stale UI copy never drops entries), saves atomically, clears `settings_error`, applies, and calls `menu::apply` when `language` changed.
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

## Traps
- Without `AppManifest::commands`, Tauri allows every custom command by default — the allowlist only means something because `build.rs` sets it.
- JS args are camelCase (`tabId`) for snake_case Rust params.
- Generic commands are registered with a concrete runtime (`request_send::<tauri::Wry>`) in `specta_builder`.
- u64/i64 export as `number` (`dangerously_cast_bigints_to_number`); `bindings.ts` must be regenerated, never hand-edited (drift test fails).
- Clipboard is `navigator.clipboard` (the clipboard plugin's licence fails `cargo deny`); reveal goes through Rust `tauri_plugin_opener::reveal_item_in_dir` (`item_reveal`, `app_reveal_data_dir`), the frontend has no opener permission.
- `build.rs` creates `../ui/dist` because `generate_context!` needs `frontendDist` to exist.
- `cargo clippy/test --workspace` compiles Tauri: Linux needs webkit2gtk-4.1 dev packages.

## Verify
`cargo test -p sendrook-app` (`--test contract`: command list, `<domain>_<verb>`, body ≤ 20 lines, capabilities, CSP, error shape; `--test ipc`: settings round-trip, recent workspaces, menu labels/rebuild, `startup_ms`, send events; `--test bindings`: drift). Run the app: `pnpm -C app/ui tauri dev`.
