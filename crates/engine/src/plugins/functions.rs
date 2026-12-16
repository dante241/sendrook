//! Template functions `{{$<ns>.<fn>}}` of enabled plugins, computed before a send.

use std::collections::{BTreeSet, VecDeque};
use std::time::Instant;

use sendrook_model::{ConsoleLevel, ConsoleScriptLog, Diagnostic, Id, SendContext};
use serde_json::Value;

use super::call::{EngineHost, call};
use super::{Export, cap_logs};
use crate::{CancellationToken, Engine, EngineError};

/// The template functions of the enabled plugins (no `$`), sorted.
pub(crate) fn names(engine: &Engine) -> Vec<String> {
    let enabled = engine.shared.plugins.enabled();
    let mut names: Vec<String> = (enabled.iter())
        .flat_map(|e| e.manifest.provides.functions.iter().cloned())
        .collect();
    names.sort();
    names
}

/// The values of the function calls of one send, computed before it resolves.
#[derive(Debug, Default)]
pub(crate) struct Computed {
    /// One `(name, value)` per call, in resolve order; `None` keeps the token.
    values: VecDeque<(String, Option<String>)>,
    pub(crate) warnings: Vec<Diagnostic>,
    /// What the plugins logged, as `"<plugin id>: <line>"`.
    pub(crate) logs: Vec<ConsoleScriptLog>,
    /// Values the plugins read through the host, masked wherever the send is shown.
    pub(crate) secrets: Vec<String>,
}

impl Computed {
    /// The value of the next call, `name`: the first computed one of that name, the
    /// calls before it dropped (the request changed while the plugins ran); `None`
    /// keeps the token literal.
    pub(crate) fn next(&mut self, name: &str) -> Option<String> {
        let at = self.values.iter().position(|(n, _)| n == name)?;
        self.values.drain(..at);
        self.values.pop_front().and_then(|(_, v)| v)
    }
}

/// Calls `sr_function` once per entry of `calls` (the function calls of a send of
/// request `id`, in resolve order; its `secrets` masked in what the plugins log, fail
/// with and send). A name no enabled plugin provides is not called: its tokens stay
/// literal with one `plugin.function_unknown {name}`.
pub(crate) async fn compute(
    engine: &Engine,
    id: Id,
    ctx: &SendContext,
    calls: Vec<String>,
    secrets: &[String],
    cancel: &CancellationToken,
) -> Result<Computed, EngineError> {
    let mut out = Computed::default();
    if calls.is_empty() {
        return Ok(out);
    }
    let enabled = engine.shared.plugins.enabled();
    let mut unknown = BTreeSet::new();
    for name in calls {
        let provider = (enabled.iter()).find(|e| e.manifest.provides.functions.contains(&name));
        let Some(entry) = provider else {
            if unknown.insert(name.clone()) {
                out.warnings.push(
                    Diagnostic::new(
                        "plugin.function_unknown",
                        format!("No enabled plugin provides the template function {name}."),
                    )
                    .arg("name", &name),
                );
            }
            out.values.push_back((name, None));
            continue;
        };
        let plugin = &entry.installed.id;
        let input = serde_json::to_vec(&serde_json::json!({ "name": name }))
            .map_err(|e| EngineError::Internal(e.to_string()))?;
        let mut host = EngineHost::new(entry, Some((id, ctx.clone())));
        host.ctx.secrets.extend_from_slice(secrets);
        let started = Instant::now();
        let (output, mut host) =
            call(engine, plugin, Export::Function, input, host, cancel).await?;
        host.ctx.close(engine, &[], &[]);
        let elapsed_us = u64::try_from(started.elapsed().as_micros()).unwrap_or(u64::MAX);
        let abi = |reason: String| EngineError::PluginAbi {
            plugin: plugin.clone(),
            reason,
        };
        let output: Value = serde_json::from_slice(&output).map_err(|e| abi(e.to_string()))?;
        let value = (output.get("value").and_then(Value::as_str))
            .ok_or_else(|| abi("missing string \"value\"".to_owned()))?;
        out.values.push_back((name, Some(value.to_owned())));
        out.warnings.extend(host.ctx.warnings);
        // The send knows its own secrets already.
        out.secrets
            .extend(host.ctx.secrets.split_off(secrets.len()));
        out.logs.extend(
            cap_logs(host.logs)
                .into_iter()
                .map(|line| ConsoleScriptLog {
                    level: ConsoleLevel::Log,
                    text: format!("{plugin}: {line}"),
                    elapsed_us,
                }),
        );
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::Computed;

    fn computed(calls: &[(&str, Option<&str>)]) -> Computed {
        Computed {
            values: (calls.iter())
                .map(|(n, v)| ((*n).to_owned(), v.map(str::to_owned)))
                .collect(),
            ..Computed::default()
        }
    }

    #[test]
    fn next_skips_calls_the_request_no_longer_makes() {
        // Computed for `a b`; the draft now resolves only `b`, then a new `c`.
        let mut c = computed(&[("a", Some("1")), ("b", Some("2"))]);
        assert_eq!(c.next("b").as_deref(), Some("2"));
        assert_eq!(c.next("c"), None);
    }

    #[test]
    fn next_keeps_the_queue_for_a_name_it_never_computed() {
        let mut c = computed(&[("a", Some("1")), ("a", Some("2"))]);
        assert_eq!(c.next("x"), None);
        assert_eq!(c.next("a").as_deref(), Some("1"));
        assert_eq!(c.next("a").as_deref(), Some("2"));
        assert_eq!(c.next("a"), None);
    }
}
