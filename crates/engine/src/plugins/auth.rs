//! `Auth::Plugin`: the auth type's `sr_auth` gives the headers and query of a send.

use std::time::Instant;

use sendrook_model::{
    ConsoleLevel, ConsoleScriptLog, Diagnostic, Id, PluginAuth, ResolvedRequest, SendContext,
};
use serde_json::Value;

use super::call::{EngineHost, call, check};
use super::{Export, InstalledEntry, cap_logs};
use crate::console_redact::{Secrets, learn_headers};
use crate::send::full_url;
use crate::{CancellationToken, Engine, EngineError};

/// What a plugin auth adds to a send.
#[derive(Debug, Default)]
pub(crate) struct Applied {
    pub(crate) headers: Vec<(String, String)>,
    pub(crate) query: Vec<(String, String)>,
    /// Generated values and `secret` fields, masked wherever the send is shown.
    pub(crate) secrets: Vec<String>,
    pub(crate) warnings: Vec<Diagnostic>,
    /// What the plugin logged, as `"<plugin id>: <line>"`.
    pub(crate) logs: Vec<ConsoleScriptLog>,
}

/// The `[[name, value], …]` rows under `key` of an `sr_auth` output (already checked
/// by the sandbox); a missing key is empty, unknown keys are ignored.
fn pairs(output: &Value, key: &str) -> Vec<(String, String)> {
    let rows = output.get(key).and_then(Value::as_array);
    (rows.into_iter().flatten())
        .filter_map(|row| match row.as_array()?.as_slice() {
            [name, value] => Some((name.as_str()?.to_owned(), value.as_str()?.to_owned())),
            _ => None,
        })
        .collect()
}

/// The installed entry auth `auth` runs, checked before anything goes on the wire:
/// the plugin may run ([`check`]) and still provides `auth.auth_type`
/// (else `plugin.auth_type_missing`).
pub(crate) fn target(engine: &Engine, auth: &PluginAuth) -> Result<InstalledEntry, EngineError> {
    let entry = check(engine, &auth.plugin)?;
    let types = &entry.manifest.provides.auth;
    if !types.iter().any(|t| t.auth_type == auth.auth_type) {
        return Err(EngineError::PluginAuthTypeMissing {
            plugin: auth.plugin.clone(),
            auth_type: auth.auth_type.clone(),
        });
    }
    Ok(entry)
}

/// Runs the auth type `auth.auth_type` of plugin `auth.plugin` for `req`, a send of
/// request `id` whose `secrets` are masked in what the plugin logs, fails with and
/// sends.
pub(crate) async fn apply(
    engine: &Engine,
    id: Id,
    req: &ResolvedRequest,
    auth: &PluginAuth,
    ctx: &SendContext,
    secrets: &[String],
    cancel: &CancellationToken,
) -> Result<Applied, EngineError> {
    let entry = target(engine, auth)?;
    let secret_fields: Vec<String> = (entry.manifest.provides.auth.iter())
        .filter(|t| t.auth_type == auth.auth_type)
        .flat_map(|t| t.fields.iter().filter(|f| f.secret))
        .filter_map(|f| auth.fields.get(&f.key).cloned())
        .collect();
    let headers: Vec<[&str; 2]> = (req.headers.iter())
        .map(|h| [h.name.as_str(), h.value.as_str()])
        .collect();
    let input = serde_json::json!({
        "auth_type": auth.auth_type,
        "fields": auth.fields,
        "method": req.method,
        "url": full_url(req),
        "headers": headers,
    });
    let input = serde_json::to_vec(&input).map_err(|e| EngineError::Internal(e.to_string()))?;
    let mut host = EngineHost::new(&entry, Some((id, ctx.clone())));
    host.ctx.secrets.extend_from_slice(secrets);
    host.ctx.secrets.extend(secret_fields);
    let started = Instant::now();
    let (output, mut host) = call(engine, &auth.plugin, Export::Auth, input, host, cancel).await?;
    let elapsed_us = u64::try_from(started.elapsed().as_micros()).unwrap_or(u64::MAX);
    let output = serde_json::from_slice::<Value>(&output);
    let (headers, query) = match &output {
        Ok(output) => (pairs(output, "headers"), pairs(output, "query")),
        Err(_) => (vec![], vec![]),
    };
    // The plugin's own requests (e.g. a token fetch) hide what it made of them.
    let generated: Vec<String> = (headers.iter().chain(&query))
        .map(|(_, value)| value.clone())
        .collect();
    host.ctx.close(engine, &generated, &headers);
    output.map_err(|e| EngineError::PluginAbi {
        plugin: auth.plugin.clone(),
        reason: e.to_string(),
    })?;
    // What the plugin generated (credentials after an auth scheme too), masked in its
    // log lines before they are cut.
    let mut made = Secrets::of(&generated);
    learn_headers(&headers, &mut made);
    for line in &mut host.logs {
        made.scrub_in_place(line);
    }
    // The send knows its own secrets already.
    let mut secrets = host.ctx.secrets.split_off(secrets.len());
    secrets.extend(generated);
    let logs = (cap_logs(host.logs).into_iter())
        .map(|line| ConsoleScriptLog {
            level: ConsoleLevel::Log,
            text: format!("{}: {line}", auth.plugin),
            elapsed_us,
        })
        .collect();
    Ok(Applied {
        headers,
        query,
        secrets,
        warnings: host.ctx.warnings,
        logs,
    })
}
