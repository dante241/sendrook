# Flow: app update

The desktop app checks GitHub Releases for a newer version once a day when it opens (switch on by default) and on demand with **Check for Updates…**; it installs an update only when the user asks, after checking the update's signature. Built on `tauri-plugin-updater`, driven only through the app's own commands. Rust side: `app/src-tauri/src/update.rs`, `commands/update.rs`; pure rule: `crates/model/src/update.rs`. How releases and `latest.json` are produced: [release.md](release.md).

```mermaid
sequenceDiagram
  participant S as run() (after build)
  participant U as update.rs
  participant GH as github.com …/releases/latest/download/latest.json
  participant M as main window UI
  S->>U: check_on_launch(app) (spawned)
  U->>U: configured? → UserSettings.updates.check_due(read_mark(update-check.json), now)
  U->>U: write_mark(now) before asking
  U->>GH: fetch → updater.check()
  GH-->>U: newer version? → offers(version) (not the skipped one)
  U->>U: Pending.set(update)
  U-->>M: emit_to main update://available (UpdateInfo)
  M->>U: update_pending() on mount (the event may come before the listener)
  M->>U: update_check() (menu/palette "update-check")
  M->>U: update_install(Channel<UpdateProgress>)
  U->>GH: download payload (progress on the channel) + verify .sig with plugins.updater.pubkey
  U->>U: update.install(bytes) → app.restart()
```

## Steps
1. **Plugin wiring**: `build_app_with` always adds `update::OptionalUpdater`, a wrapper whose `initialize` does nothing when the config has no `plugins.updater` (test contexts) and whose `extend_api` returns `false`, so the plugin's own JS commands are unreachable. `configured(app)` (= `plugins.updater` present) guards every entry point: without it `check` / `install` return `update.check_failed` and nothing is ever pending.
2. **Config** (`tauri.conf.json` `plugins.updater`): `pubkey` (minisign public key of the release key) and one endpoint, `https://github.com/dante241/sendrook/releases/latest/download/latest.json`. The request carries nothing but what the plugin sends to fetch that file.
3. **Launch check** (`check_on_launch`, called by `run()` once the app is built, before the event loop; `build_app_with` does not call it, tests call it directly): reads `UserSettings.updates` (`UpdateSettings { check, skipped_version }`) from `AppState.idle`. `check_due(last_check_ms, now_ms)`: switch on and the mark missing, at least `UPDATE_CHECK_INTERVAL_MS` (24 h) old, or in the future (clock moved back). The mark `update-check.json` (`{last_check_ms}`, `MARK_FILE`) in the data folder is written **before** the request, so a failing network does not retry on every start. Failures are silent. A found version that `offers` (≠ `skipped_version`) becomes `Pending` and is sent to `main` as `UPDATE_AVAILABLE` = `update://available`.
4. **Manual check** (`update_check` → `check`): ignores the switch, the mark and the skipped version; `null` when the running app is the newest; the result (or nothing) replaces `Pending`. The app menu item **Check for Updates…** (`menu::UPDATE_CHECK` = `update-check`, also a palette command) is always routed to the `main` window, which is focused first (`on_menu_event`), because only `main` hosts the update sheet.
5. **Pending** (`update_pending` → `pending`): the update kept by the last check, never asks the server. The `main` window calls it on mount so a launch event sent before its listener existed is not lost.
6. **Install** (`update_install(on_progress)` → `install`, public so tests can pass a channel): takes `Pending` (none → `update.not_pending`), `Update::download` reporting `UpdateProgress { downloaded, total }` on the channel and verifying the signature, then `Update::install` and `app.restart()`. A managed `InstallOverride` (tests only) receives the verified bytes instead.
7. **UI** (`main` window only): `app/ui/src/lib/stores/update.ts` (listener, check now, install with progress, skip version → `updates.skipped_version`, remind later) and `components/update/UpdateSheet.svelte`; the switch `settings-update-check` in Settings › Privacy writes `updates.check`.

## Errors
| Code | When |
|---|---|
| `update.check_failed {reason}` | no `plugins.updater`, plugin unavailable, network / HTTP / bad `latest.json` |
| `update.not_pending` | install with nothing found by a check |
| `update.signature_invalid` | `install_error` on `Minisign`, `Base64`, `SignatureUtf8`, `SignedVersionMismatch`, `MissingSignedVersion` |
| `update.install_failed {reason}` | any other download / install error |

## Want to change X → touch
| Want | Change |
|---|---|
| Check interval | `UPDATE_CHECK_INTERVAL_MS` in `sendrook-model` → `crates/model/tests/update_settings.rs` |
| New update setting | `UpdateSettings` (keep `#[serde(default)]`, `is_default`) → bindings → Settings UI |
| New updater command | `commands/update.rs` → `specta_builder` → `build.rs` `COMMANDS` → `capabilities/default.json` → `tests/contract.rs` → regenerate bindings ([../modules/app.md](../modules/app.md#want-to-change-x--touch)) |
| Another endpoint / key | `plugins.updater` in `tauri.conf.json`; a new key strands every installed app (`RELEASING.md`) |

## Traps
- Never expose the plugin's JS API (`extend_api` stays `false`, no `updater:*` permission): every check and install goes through `update_*` so `configured` and the error codes apply.
- The draft release is invisible to the endpoint; a released version shows up only after publishing.
- `update://available` is a live push to `main` only; any other window learns about updates through `main`.
- Tests configure the plugin through the context (`dangerousInsecureTransportProtocol: true`, a local `UpdateServer` from `sendrook_test_support::update` signed with a throwaway `UpdateKey`); never point a test at github.com.

## Verify
`cargo test -p sendrook-model --test it update_settings::` (due rule), `cargo test -p sendrook-app --test run_ipc update_ipc::` and `cargo test -p sendrook-app --features acceptance --test acceptance m13::` (launch, manual check, install, signature, privacy, packaging config).
