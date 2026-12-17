---
description: "L6 composition roots (app/src-tauri, cli, platform): the only place that builds adapters and wires modules; Tauri commands stay thin; auto-loads when editing them"
scope: "tool:edit(app/src-tauri/src/**), tool:write(app/src-tauri/src/**), tool:edit(crates/cli/src/**), tool:write(crates/cli/src/**), tool:edit(crates/platform/**), tool:write(crates/platform/**)"
condition: ".*"
---
# L6 composition roots — wire, don't compute

Auto-loads when editing `app/src-tauri/src/**`, `crates/cli/src/**`, `crates/platform/**`; also the review checklist for them. Layer map: rule `architecture-index`; contract: `ARCHITECTURE.md` AR-03, AR-04, AR-60..62, AR-84.

## Rules
- This is the ONLY place that constructs adapters: the secret stores (`sendrook_platform::secrets` — `PlatformSecretStores`, `keychain()`, `stores_for_mode`), the `ProtocolRegistry` (`sendrook_platform::protocols::registry()`), the login-shell PATH (`ShellPath`), the tokio runtime options, optional feature services (`AiService`). Pass them into `SharedOptions` (`secret_store`, `protocols`, …) / constructors. GUI and CLI wire the same pieces so the same collection produces the same wire request (AR-04).
- Exception: adapters tied to the data dir (SQLite `History`, `DirCookieFiles`) are still opened by the engine through `sendrook-storage` functions, because the data dir can move at runtime. Do not add new adapters of that kind without a port in `SharedOptions`.
- `platform` (L6a) holds the OS-specific implementations — OS keychain `KeyringStore`, age-file `AgeFileStore` and its `FallbackStore`, login-shell PATH, the protocol registry list — behind ports declared by their consumer (`SecretStore`/`SecretStores` in `storage`). `#[cfg(target_os)]` code lives here, not in the engine. Only `app/src-tauri` and `cli` (L6b) depend on `platform`.
- A Tauri command is a thin wrapper (≤ ~20 lines): map args → call engine/feature service → map error with `error_info`. No business logic, no request building, no variable resolution (AR-61).
- Commands are named `<domain>_<verb>` and carry `#[specta::specta]`; TS bindings are generated, never hand-written (AR-60).
- `anyhow` is allowed here and only here (AR-70).

## Example (app/src-tauri/src/commands/history.rs)
```rust
#[tauri::command]
#[specta::specta]
pub async fn history_get<R: Runtime>(window: WebviewWindow<R>, id: Id)
    -> Result<HistoryEntry, ErrorInfo> {
    engine(&window)?.history_get(id).await.map_err(error_info)
}
```

## Anti-pattern
- A command that loops over items, resolves `{{vars}}` or branches on `RequestKind` → move that into the engine and call it.
- A library crate calling `KeyringStore::new()` or `protocols::registry()` itself → construct it here and inject.

## Self-check
- `rg -n 'KeyringStore|Connection::open|Runtime::new|Builder::new_multi_thread' crates --glob '!crates/{cli,platform}/**'` — adapters built outside a root
- `pnpm -C app/ui check` after changing a command signature (bindings regenerate)
