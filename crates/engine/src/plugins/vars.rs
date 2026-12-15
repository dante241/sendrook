//! `var_get` / `var_set` host requests of a plugin: its own `<prefix>.*` variables
//! in memory, other keys only with the secrets grant.
#![expect(dead_code, reason = "plugin variables (M11B T10)")]

use super::call::HostCtx;
use crate::Engine;

/// Answers `var_get {"key"}` with `{"ok": value | null}` or an error.
pub(crate) async fn get(engine: &Engine, ctx: &mut HostCtx, req: &[u8]) -> Vec<u8> {
    let _ = (engine, req);
    denied(ctx, "variables")
}

/// Answers `var_set {"key", "value"}` with `{"ok": null}` or an error.
pub(crate) async fn set(engine: &Engine, ctx: &mut HostCtx, req: &[u8]) -> Vec<u8> {
    let _ = (engine, req);
    denied(ctx, "variables")
}

/// The answer to a refused host request.
pub(crate) fn denied(ctx: &HostCtx, permission: &str) -> Vec<u8> {
    serde_json::to_vec(&serde_json::json!({
        "error": {
            "code": "plugin.permission_denied",
            "message": format!("plugin {} may not use {permission}", ctx.plugin),
        }
    }))
    .unwrap_or_default()
}
