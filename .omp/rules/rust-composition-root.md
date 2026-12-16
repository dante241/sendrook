---
description: "L6 composition roots (app/src-tauri, cli, platform): the only place that builds adapters and wires modules; Tauri commands stay thin; auto-loads when editing them"
scope: "tool:edit(app/src-tauri/src/**), tool:write(app/src-tauri/src/**), tool:edit(crates/cli/src/**), tool:write(crates/cli/src/**), tool:edit(crates/platform/**), tool:write(crates/platform/**)"
condition: ".*"
---
# L6 composition roots — wire, don't compute

Auto-loads when editing `app/src-tauri/src/**`, `crates/cli/src/**`, `crates/platform/**`; also the review checklist for them. Layer map: rule `architecture-index`; contract: `ARCHITECTURE.md` AR-03, AR-04, AR-60..62, AR-84.

## Rules
- This is the ONLY place that constructs adapters: OS keychain store (from `platform`), SQLite stores, data dirs, the tokio runtime options, the `ProtocolRegistry` entries, optional feature services. Pass them into `SharedOptions` / constructors. GUI and CLI wire the same pieces so the same collection produces the same wire request (AR-04).
- `platform` holds OS-specific implementations (keychain per OS, app-data paths, login-shell PATH) behind ports declared in `storage`/`process`. `#[cfg(target_os)]` code lives here, not in the engine.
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
- A library crate calling `KeyringStore::new()` itself → construct it here and inject.

## Self-check
- `rg -n 'KeyringStore|Connection::open|Runtime::new|Builder::new_multi_thread' crates --glob '!crates/{cli,platform}/**'` — adapters built outside a root
- `pnpm -C app/ui check` after changing a command signature (bindings regenerate)
