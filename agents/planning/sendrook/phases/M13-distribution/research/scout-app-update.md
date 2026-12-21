# Scout: app update check, About, settings, tests (M13 · UC25/UC63)

## 1. Mockup `UpdateAbout`
- **Source:** row in `docs/design/sendrook-ui/UI-HANDOFF.md` §7: "Workspace & ứng dụng | `UpdateAbout` | Update & notification — UC25, UC63 | dialogs/Update.svelte + notification hệ thống". §9 says `[VERSION]` and `[NEW VERSION]` are placeholders that haven't been filled.
- **Files:** `docs/design/sendrook-ui/screens/UpdateAbout.png` and `source/UpdateAbout.dc.html`. The `canvas.json` board is **1440×900** (page `app`). The only prop is `dark` (default false), so there is no dark export; dark comes from `.mac.dark`.
- **Elements, top to bottom:**
  - **Native menu bar** (`nav.mbar`): **Sendrook** File Edit View Request Window Help. It is not HTML in the app (UC68, `menu.rs`).
  - **OS notification**, top right (360 px wide, `role=alert`, 16 px radius, `--side` background with blur):
    - 38 px brand icon.
    - Bold title "Monitor failed: Health check", with caption "now".
    - Body "Auth › Me on Production returned 500 three times in a row."
    - Buttons **Show Run** (link to LoadTest) and **Mute 1 Hour**.
    - This is the **UC63 monitor alert**, which already exists through `monitors::OsNotifier`. It is not an update notification.
  - **Floating window** `.win.float`, max-width 600, margin-top 110, about 600×357 at (420,144):
    - Traffic lights.
    - **64×64 app icon** (radius 15, `--brand-ink` background, `--brand` paper plane).
    - **Title** "A new version of Sendrook is available" (bold, 14 px).
    - **Body** (12 px): "Sendrook [NEW VERSION] is available. You have [VERSION]. The command-line tool updates too."
    - Bold label "Release notes".
    - Selectable `.box` (background `--win`): "**Import and export**", 3 bullets, "**Fixes**", 1 bullet. This is the shape of the notes from `latest.json`.
    - Row indented 106 px: `label.check` with checkbox **checked**, "Install updates automatically".
    - Right-aligned buttons: **Skip This Version**, **Remind Me Later**, **Install and Relaunch** (`.btn.def`, the default/blue one).
- **Not drawn:** checking or downloading progress, "up to date", errors, the About panel, and the Settings toggle. These need decisions, or reuse of kit pieces (`lib/ui/Alert.svelte`, `Sheet.svelte`, `AppIcon.svelte`, `Check.svelte`, `Button.svelte`).
- **Conflicts with user decisions (NEEDS-CONFIRM / D-xx):**
  - (a) The checkbox says "Install … automatically", but the decision is to download only on click. It should become something like "Check for updates automatically", bound to the new setting, with a fidelity mask carrying a `D…` phase.
  - (b) "The command-line tool updates too" is false: the CLI ships via Releases, Homebrew or `cargo install`. Change the copy and mask it.
  - (c) Mockup = a separate window; the handoff = "dialogs/Update.svelte". A new window kind means a new capability file. `ac07_d_capability_files_are_every_window_kind` in `tests/contract.rs` pins the exact set of 8 files. A sheet or modal in `main` avoids that.

### Fidelity convention ("matches the mockup")
- **Fixture mode:** `app/ui/src/dev/fixture.ts` (`/?fixture=<screen>&theme=&lang=`).
  - The screen ids are `FIXTURE_SCREENS`, and each has a module `src/dev/screens/<screen>.ts` exporting `{ root: '<testid>', setup(ctx) }`.
  - `ctx.mockIpc(handlers)` sits on top of `fixtureIpc(data)` from `fixture-data.ts`, then `ctx.mount(Component, props)`.
  - When the screen is ready the page gets `html[data-fixture-ready]`.
- **There is no `screens.ts`. Pairs live in `tools/fidelity/screens.json`:** `{id, screen, theme, lang, artboard: "tools/fidelity/refs/<Artboard>.png", note, masks[{x,y,w,h,reason,phase}], crop?|regions?/exempt?}`.
- **References:** re-rendered by `tools/fidelity/render-refs.sh <Artboard>` from `source/<Artboard>.dc.html` at the canvas size (headless Chrome, DSF 1). Add `UpdateAbout` and append its sanity row to `README.md`.
- **Window frame:** for a floating window on the desk, `compare.py` `find_frame` finds the window box itself. The Welcome pair (`welcome-light`) has no crop or frame, only native masks: traffic lights, 4 rounded corners, and the 1 px borders in window coordinates. The menu bar and desk are outside the frame, and so is the notification, which sits outside the window box.
- **Gates:**
  - `capture.js` captures in headless Chrome, with the dev server on port 5191.
  - `python3 tools/fidelity/compare.py --screens <id>` needs ≥ 98 % of pixels within 16/255 and block SSIM ≥ 0.95. It also fails on a stale `src_hash` (`app/ui/src` + `locales`).
  - `responsive.js` runs sizes 1024×700, 1285×810 and 1600×1000, and has a `--check` mode for verify.
- **Pins that move when a screen is added:**
  - `app/ui/src/dev/fixture.test.ts`: the `TABLE` of `[screen, root]`; `NEW_PAIRS` per phase ("screens.json pairs … 1440×900 reference").
  - `app/ui/tests/acceptance/m4r/fixture.test.ts`: the `SCREENS` list (`ac28_a_screen_table`, module exists, ready in light and dark).

## 2. Settings
- **Struct:** `UserSettings` in `crates/model/src/user.rs`. It has `#[serde(default)]` on the whole struct, a hand-written `Default`, and `#[serde(flatten)] extra: Extra`, which keeps unknown keys.
  - It is stored at `<data_dir>/settings.json` (`AppState.settings_path`).
  - Loading: `Engine::load_user_settings`, where a missing file gives the defaults.
  - Writing: `set_user_settings_checked(settings, expected_revision)` writes atomically and bumps the revision; `edit_settings(closure)` retries on a stale revision. Both are in `crates/engine/src/settings.rs`.
- **App side:** `commands/settings.rs`.
  - `settings_get` returns a `SettingsSnapshot`.
  - `settings_set(settings, expected_revision)` saves, then calls `follow_settings` (monitors and MCP server), `apply_shell` (theme and menu), emits `settings://changed`, and sends a themes event if needed.
  - Hook for a new setting: compare `before` with `saved` here, the same way `color_theme` is handled.
- **UI side:** `app/ui/src/lib/stores/settings.ts`. `settings.load()` subscribes to `settings://changed`; `settings.update(s => ({...s, field}))` updates the view optimistically and does compare-and-set with 3 rebases.
- **Settings window:** `app/ui/src/lib/components/settings/SettingsScreen.svelte`.
  - `SECTION_IDS` = general, appearance, language, network, privacy, shortcuts, data, assistant.
  - `SECTIONS[].rows` lists the Fluent keys that settings search looks through.
  - Markup is `{#if id === '…'}` with `<Card><FormRow label hint><Switch testid checked onchange>`.
  - Example: `settings-decompress` → `change({ http: {...} })`.
- **Recipe** (docs/knowledge/modules/app.md, "New user setting"): add a field on `UserSettings` (keep `extra`) → regenerate bindings → edit `SettingsScreen.svelte` and `settings.ftl`.
- **Where `check_updates` should go:**
  - **Field:** `UserSettings.updates: UpdateSettings { check: bool /*default true*/, skipped_version: Option<String> }`, with `skip_serializing_if = is_default`, like `ai` and `mcp_server`. A flat `check_updates: bool` with `true` in `Default` also works, because old files fall back to the struct default.
  - **Last-check time:** better in a separate data-dir file than in settings. Every settings write bumps the revision and broadcasts `settings://changed` to all windows.
  - **UI:** a Switch in **Privacy** (`settings-allow-outside` is already there). Use the hint to say only the release URL is contacted. Alternatively put it in General. Add the key to that section's `rows`.
  - **Keys:** `settings-updates-check` and `-hint` in `locales/{en,vi}/settings.ftl`. AR-123 says CI checks that en and vi have the same keys.
- **Trap:** the generated TS type `UserSettings_Serialize` makes the new field required. Full settings literals must gain it:
  - `src/dev/fixture-data.ts`
  - `components/settings/{data,languages,network,settings-window}.test.ts`
  - onboarding and `window-look` tests

  Otherwise `pnpm -C app/ui check` fails.

## 3. Menu, About, commands, notifications
- **Native menu:** `app/src-tauri/src/menu.rs`, with the static `BAR`. The app submenu is `Native(About,"menu-app-about")`, Separator, `Command("open-settings",…)`, Separator, `Native(Quit)`.
  - About → `PredefinedMenuItem::about(app, text, None)`, so there is no `AboutMetadata`. On macOS this is the standard panel using the bundle's version. On Windows and Linux, what muda shows with `None` is unverified.
  - Click flow: `on_menu_event` → `menu://command {command}` to the focused window → `executeCommand(id)`.
  - Labels come from `locales/<lang>/menu.ftl` (`menu-app-about` = "About Sendrook" / "Giới thiệu Sendrook").
- **Adding a "Check for Updates…" item** means updating:
  - a `Command("update-check","menu-app-check-updates")` entry in `BAR`
  - `menu.ftl` in en and vi
  - `tests/menu.rs` `ac12_a_each_menu_has_its_items_in_order`: the first menu is pinned to `["native","open-settings","native"]`
  - `ac12_a_custom_item_ids_are_command_ids`
  - `ac12_d_every_menu_key_has_en_and_vi`
- **Command catalog:** `app/ui/src/lib/commands.ts`, which has the `CommandId` union plus `COMMAND_IDS`. It is used by the palette, shortcuts, menus and buttons through `executeCommand`. A new id moves the catalog pins (`commands.test.ts`, and the palette catalogue in `tests/acceptance/m2/palette.test.ts`).
- **Notifications:**
  - `tauri-plugin-notification` is initialised in `build_app_with` (`.plugin(tauri_plugin_notification::init())`) and used **only from Rust**: `monitors::Notifier` trait plus `OsNotifier<R>` (`notification().builder().title().body().show()`). The same goes for MCP asks (`mcp_asks.rs`).
  - No capability grants `notification:`. Contract tests check that loadtest and apidesign have none.
  - An "update available" OS notification can reuse `Notifier`.
  - In-app messages go through `stores/notify.ts` (status message or error card).

## 4. Network at startup and AR rules
- **Startup today:** `run()` → `build_app_with` `.setup` runs `apply_shell`, `appearance::watch` and `monitors::start`. The `workspace-events` plugin starts the MCP server, which listens on 127.0.0.1 only. `ShellPath::prefetch` runs a local process.
  - **No outbound app-level HTTP.** `grep sendrook_http|https://` in `app/src-tauri/src` finds only test URLs.
  - Monitors send the user's own saved requests on schedule.
- **AR-72:** "Không telemetry" (no telemetry). The update check must send nothing beyond a plain GET of the release URL: no IDs or analytics.
- **AR-101:** tests use a local server only, never the internet; TLS tests use certificates from `rcgen`.
- **AR-40:** `sendrook-http` is hyper + rustls, not reqwest.
  - `crates/engine/tests/layering.rs` `ac22b_banned_crates_absent_from_workspace` bans `aws-lc-rs`, `openssl-sys` and `rsa` from the whole resolved graph.
  - It also bans `reqwest` from the closures of `sendrook-auth`, `-http`, `-engine` and `-cli`. `sendrook-app` is allowed it, and reqwest 0.13.5 already comes in through `tauri`.
  - `deny.toml` `[bans]`: aws-lc-rs ("single rustls crypto provider: ring").
- **`tauri-plugin-updater` 2.14.1** (from its upstream `Cargo.toml`):
  - Uses reqwest 0.13 with `default-features=false`.
  - Its `default = ["rustls-tls","system-proxy","zip"]`, with `rustls-tls = reqwest/rustls-no-provider + rustls{ring}`, so it is **OK with the ring-only ban**.
  - `native-tls` would bring `openssl-sys` on Linux, which is banned.
  - Not verified here: run `cargo tree -p sendrook-app -i aws-lc-rs` after adding it. Also check that 2.14's `tauri` requirement fits the workspace's `tauri = "2.12"`.
- **AR-110:** the app and the CLI share one SemVer number.
- **CSP** (`tauri.conf.json`, pinned by `csp_is_the_contract_string`): `connect-src ipc: http://ipc.localhost`. A webview `fetch` to GitHub is blocked, so the check runs in Rust.

## 5. Version
- `tauri.conf.json` has no `version`, so Tauri falls back to the Cargo package version: `sendrook-app` uses `version.workspace = true`, and the root `[workspace.package] version = "0.1.0"`.
- `commands/app.rs` `app_info` → `AppInfo.version = app.package_info().version`.
- **UI:** only `components/workspace/Welcome.svelte` shows it (`data-testid="welcome-version"`, `workspace-welcome-version = Version { $version }`). The Settings window calls `app_info` but doesn't show the version.
- **CLI:** `crates/cli/src/main.rs` uses `#[command(name="sendrook", version)]`, i.e. `CARGO_PKG_VERSION`, with a custom `--version` arg (`cli-version`).
- **Bundle and updater versions:** they use the same package version. For the updater, `latest.json.version` is compared with `package_info().version` using semver.

## 6. Tests
- **Rust app tests (`app/src-tauri`, `autotests=false`):**
  - `it` (`tests/it/main.rs` pulls in top-level files: `contract`, `bindings`, `ipc`, `menu`, `windows`, …)
  - `run_ipc` (`tests/run_ipc/main.rs`: `pub fn context()` with `generate_context!` once per binary; modules such as `monitors`, `mcp_server_ipc`, `ai_ipc`)
  - `acceptance` (`tests/acceptance_m5a/main.rs`, `required-features=["acceptance"]`, phase modules `m6b`, `m9a`, …, `m12c`)

  A guard in `crates/engine/tests/layering/test_binaries.rs` allows at most 30 test binaries in the workspace, and every test file must be reachable from a `[[test]]` root.
- **Harness pattern:**
  - `sendrook_app::build_app(tauri::test::mock_builder(), AppOptions{data_dir: tempdir, transform_worker: None, secret_stores: sendrook_test_support::memory_stores(), mcp: McpAppOptions::new(Arc::new(MemoryStore::default()))}).build(mock_context(noop_assets()) or crate::context()).map(ReleaseOnDrop)`
  - Calls go through `get_ipc_response(&webview, InvokeRequest{…})` (see `contract.rs` `invoke_on`, `run_ipc/support.rs` `ok()`).
  - Events: `support::record(w, event)` / `on_window(w, event).wait(..)`, `eventually`.
  - Local servers: hyper with the `server` feature (a dev-dependency), or fixtures in `sendrook-test-support`.
- **Trap:** `AppOptions` is built as a full struct literal in about 26 test files: contract, cookies_ipc, detach_draft, history_ipc, ipc, menu, every acceptance_m*, m6b, m12b, m12c, loadtest_window, and more. A new field breaks all of them. Better to inject the endpoint, the clock and the notifier as managed state read with `app.try_state::<UpdateOverride>()`, the same way as `menu::MenuOverride` (`mock_builder().manage(MenuOverride(..))`).
- **ACs against a local `latest.json`:**
  - The test serves `{version, notes, pub_date, platforms{<target>:{signature,url}}}` from a hyper server on 127.0.0.1, and points the updater at it with `app.updater_builder().endpoints(vec![url])`.
  - **Signature:** the updater checks minisign (`minisign-verify`) against `plugins.updater.pubkey`. The test needs a committed test key pair and a pre-signed fixture artifact, or a dev-dependency that signs. A check-only AC (`update_check` → available, version, notes; or up to date; or error code) doesn't need to download anything.
  - **Plain http:** the plugin probably refuses plain `http` endpoints in release builds without `dangerous_insecure_transport_protocol` (unverified). Use an `rcgen` TLS server with a custom root, or a test-only flag.
  - **No real install:** test install up to the download and signature check, or a refused signature, never a relaunch.
- **UI tests (Vitest + jsdom):** `src/test/ipc-mock.ts`.
  - `mockCommands({cmd: (args)=>…})`: an unmocked command throws `engine.internal`.
  - `calls(cmd)` returns the argument log.
  - `emitEvent(name, payload, target?)` delivers backend events such as `update://available`.
  - `setWindowLabel`.
  - Full-window acceptance lives in `app/ui/tests/acceptance/<phase>/` on top of `tests/acceptance/harness.ts`.
- **Once a day:** inject a clock (the `historyNow` / m4b `helpers.ts` pattern) and assert that a second boot within 24 h makes no call, and that the switch being off means no call.

## 7. Capabilities, permissions, pins
- **`app/src-tauri/build.rs` `COMMANDS`** feeds `tauri_build::AppManifest::commands`, which generates `permissions/autogenerated/<cmd>.toml` (`allow-<cmd>` with `_`→`-`).
- **Capabilities** (`app/src-tauri/capabilities/`):
  - `default.json` (`main`, `workspace-*`): core permissions, `dialog:allow-open/save`, `allow-*`.
  - `settings.json` (`settings`).
  - Plus `workspaces`, `runner`, `loadtest`, `apidesign`, `git`, `extensions`.
- **Pins in `tests/contract.rs`:**
  - `M*_COMMANDS` lists → `all_commands()`; `main_window_commands()`.
  - `commands_are_exactly_the_contract_list` and `ac26_e_build_rs_commands_are_exactly_the_contract_list`.
  - `ac26_e_specta_builder_registers_every_command`; `assert_ts_signatures(M*_SIGNATURES)` with `(cmd, ret, "{ argsCamel }")`.
  - `ac26_e_committed_bindings_equal_the_generated_bindings`.
  - `ac26_d_capability_allows_exactly_the_commands_core_dialog_and_window_permissions`: default = exactly main-window commands + `CORE_PERMISSIONS` + the two dialog permissions. Any `updater:` or `notification:` permission breaks it.
  - `the_settings_and_workspaces_windows_have_only_the_commands_they_use`: the exact list for settings.
  - `ac07_d_capability_files_are_every_window_kind`: the 8 files.
  - `csp_is_the_contract_string`.
  - `base_config_…` and `macos_config_…` pin the window keys in `tauri.conf.json` and `tauri.macos.conf.json`. Adding `bundle.createUpdaterArtifacts`, `plugins.updater` or `bundle.macOS.entitlements` is allowed but must not touch the window entries.
  - `app_crate_enables_macos_private_api_on_its_own_tauri_dependency`.
  - `command_names_are_domain_verb_and_bodies_are_thin` and `ac29_d…` (command bodies ≤ 20 lines).
- **Registration:** `specta_builder` in `src/lib.rs` (`collect_commands![…]`, `.typ::<…>()` for event-only payload types), with `bindings.rs` regenerated via `UPDATE_BINDINGS=1 cargo test -p sendrook-app --test it bindings::`.

## Bổ sung bản đồ
- **Entry points:**
  - `sendrook_app::run` → `build_app_with` (plugins, `.setup`: `apply_shell`, `appearance::watch`, `monitors::start`).
  - `commands/app.rs::app_info`.
  - `menu.rs::BAR` / `on_menu_event`.
  - `monitors::{Notifier, OsNotifier}`.
  - `commands/settings.rs::{settings_set, follow_settings}`.
  - UI: `stores/settings.ts`, `components/settings/SettingsScreen.svelte` (`SECTIONS`), `components/workspace/Welcome.svelte` (version), `lib/commands.ts`, `lib/ui/{AppIcon,Alert,Sheet,Check,Button}.svelte`.
- **To add the update check:**
  1. Add the `tauri-plugin-updater` dependency, workspace-pinned with default `rustls-tls`.
  2. `.plugin(tauri_plugin_updater::Builder::new().build())` in `build_app_with`.
  3. Put `plugins.updater{pubkey, endpoints:[GitHub latest.json]}` and `bundle.createUpdaterArtifacts` in `tauri.conf.json`.
  4. New `commands/update.rs` with `update_check` and `update_install`, emitting `update://available` and `update://progress`.
  5. Add them to `build.rs` `COMMANDS`, `specta_builder`, `capabilities/default.json` (and `settings.json` if Settings gets "Check now"), `contract.rs` `M13_COMMANDS`/`SIGNATURES` and the `all_commands()` chain, then regenerate bindings.
  6. Startup timer in `.setup`: if the setting is on and the last check is more than 24 h old, check in the background and notify.
- **To add the setting:** `crates/model/src/user.rs` field + `Default` → regenerate bindings → `SettingsScreen.svelte` Privacy Switch + `rows` → `locales/{en,vi}/settings.ftl` → full-literal fixtures and tests (`fixture-data.ts`, `settings/*.test.ts`).
- **To add the Update screen to fidelity:**
  1. `render-refs.sh UpdateAbout` → `refs/UpdateAbout.png`.
  2. `src/dev/screens/update.ts` + an entry in `FIXTURE_SCREENS`.
  3. The `TABLE` in `src/dev/fixture.test.ts` and `SCREENS` in `tests/acceptance/m4r/fixture.test.ts`.
  4. `screens.json` pair `update-light` with Welcome-style native masks, plus `D…` masks for the checkbox label and the CLI sentence.
  5. Responsive screen `update` (+ `-vi`) and the sanity row in `README.md`.
- **Traps:**
  - **Updater permissions:** a JS-side updater permission (`updater:default`) breaks exact capability pins. Call the updater from Rust commands.
  - **Notifier, not plugin JS:** same for the `notification:` plugin permissions. Notify through the Rust `Notifier`.
  - **`AppOptions` literals:** see §6; use managed-state overrides.
  - **No `version` in `tauri.conf.json`:** don't add one. Cargo stays the single source (AR-110). Release tags must equal the workspace version.
  - **Last-check time:** storing it in `UserSettings` broadcasts `settings://changed` to every window. Keep it out of settings.
  - **Multi-window:** keep the check timer in Rust, never per UI window, or N windows would make N calls.
  - **Test binaries:** the layering guard caps them at 30 for the workspace. Put new tests in the existing `it`, `run_ipc` or `acceptance` (`m13` module).
  - **Minisign:** fixtures need a test key; never use the real private key (secret only in CI).
  - **About:** the native About has no metadata (`None`). On Windows and Linux it may lack the version; pass `AboutMetadata{version, …}` if UC25 wants it everywhere.
  - **macOS entitlements** (`allow-jit`, `allow-unsigned-executable-memory`) go in `bundle.macOS.entitlements`. Keep `tauri.macos.conf.json`'s window entry exactly as pinned.
