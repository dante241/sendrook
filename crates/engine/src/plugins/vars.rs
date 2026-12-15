//! `var_get` / `var_set` host requests of a plugin: its own `<prefix>.*` variables
//! in memory, other keys only with the secrets grant.

use sendrook_model::Diagnostic;
use serde_json::Value;

use super::call::HostCtx;
use super::net::{error, key_of, ok};
use crate::Engine;
use crate::vars::script_vars;

/// Whether `key` is under the variable prefix the plugin declares (`<prefix>.*`).
fn own(ctx: &HostCtx, key: &str) -> bool {
    (ctx.manifest.permissions.variables.as_ref())
        .and_then(|v| key.strip_prefix(v.prefix.as_str())?.strip_prefix('.'))
        .is_some_and(|rest| !rest.is_empty())
}

/// Answers `var_get {"key"}` with `{"ok": value | null}` or an error.
pub(crate) async fn get(engine: &Engine, ctx: &mut HostCtx, req: &[u8]) -> Vec<u8> {
    let Some(key) = key_of(req) else {
        return error("plugin.abi", "expected {\"key\"}");
    };
    let value = if own(ctx, &key) {
        if !ctx.grants.variables {
            return denied(ctx, "variables", &key);
        }
        match engine.session().await {
            Ok(s) => s.script_vars.globals.get(&key).cloned().flatten(),
            Err(e) => return error(e.code(), &e.to_string()),
        }
    } else {
        if !ctx.grants.secrets {
            return denied(ctx, "secrets", &key);
        }
        match resolved(engine, ctx, &key).await {
            Ok(v) => v,
            Err(e) => return error(e.code(), &e.to_string()),
        }
    };
    ctx.secrets.extend(value.clone());
    ok(value.map_or(Value::Null, Value::String))
}

/// The resolved value of `key` for the request being sent, secret rows included;
/// `None` without a request.
async fn resolved(
    engine: &Engine,
    ctx: &HostCtx,
    key: &str,
) -> Result<Option<String>, crate::EngineError> {
    let Some((id, send)) = &ctx.request else {
        return Ok(None);
    };
    let files = engine.send_files().await?;
    let fills = engine.secret_fills(*id, send, &files, true).await?;
    let s = engine.session().await?;
    Ok(script_vars(&s, *id, send, &files, &fills)?
        .resolved
        .remove(key))
}

/// Answers `var_set {"key", "value"}` with `{"ok": null}` or an error.
pub(crate) async fn set(engine: &Engine, ctx: &mut HostCtx, req: &[u8]) -> Vec<u8> {
    let input = serde_json::from_slice::<Value>(req).unwrap_or_default();
    let (key, value) = match (input.get("key"), input.get("value")) {
        (Some(Value::String(k)), Some(Value::String(v))) => (k.clone(), Some(v.clone())),
        (Some(Value::String(k)), Some(Value::Null) | None) => (k.clone(), None),
        _ => return error("plugin.abi", "expected {\"key\", \"value\"}"),
    };
    if !ctx.grants.variables || !own(ctx, &key) {
        return denied(ctx, "variables", &key);
    }
    let mut s = match engine.session().await {
        Ok(s) => s,
        Err(e) => return error(e.code(), &e.to_string()),
    };
    ctx.secrets.extend(value.clone());
    s.script_vars.plugin_keys.insert(key.clone());
    s.script_vars.globals.insert(key, value);
    ok(Value::Null)
}

/// The answer to a refused host request; warns
/// `plugin.permission_denied {plugin, permission, target}`.
pub(crate) fn denied(ctx: &mut HostCtx, permission: &str, target: &str) -> Vec<u8> {
    let message = format!(
        "Plugin {} was not allowed to use {permission} ({target}).",
        ctx.plugin
    );
    let warning = Diagnostic::new("plugin.permission_denied", message.clone())
        .arg("plugin", &ctx.plugin)
        .arg("permission", permission)
        .arg("target", target);
    ctx.warnings.push(warning);
    error("plugin.permission_denied", &message)
}
