//! Calls into a plugin: the sandbox runs on the blocking pool, outside the session
//! lock, while the async side answers the plugin's host requests.

use std::sync::{Arc, mpsc};

use sendrook_model::{Diagnostic, Id, PluginGrants, PluginManifest, PluginStatus, SendContext};
use sendrook_plugin::{Host, Runtime};
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

use super::{Export, InstalledEntry, LOG_LINES_MAX, PluginError, cap_logs, net, vars};
use crate::console_redact::Secrets;
use crate::{CancellationToken, Engine, EngineError};

/// The async side's state of one plugin call.
pub(crate) struct HostCtx {
    pub(crate) plugin: String,
    pub(crate) grants: PluginGrants,
    pub(crate) manifest: PluginManifest,
    /// The request being sent (auth, template functions); `None` for importers.
    pub(crate) request: Option<(Id, SendContext)>,
    /// Requests sent so far in this call.
    pub(crate) requests: usize,
    pub(crate) warnings: Vec<Diagnostic>,
    /// Values to mask in the logs and the console of the send.
    pub(crate) secrets: Vec<String>,
}

/// The host of one plugin call: its state and the lines it logged (masked, capped).
pub(crate) struct EngineHost {
    pub(crate) ctx: HostCtx,
    pub(crate) logs: Vec<String>,
}

impl EngineHost {
    pub(crate) fn new(entry: &InstalledEntry, request: Option<(Id, SendContext)>) -> EngineHost {
        EngineHost {
            ctx: HostCtx {
                plugin: entry.installed.id.clone(),
                grants: entry.installed.grants,
                manifest: entry.manifest.clone(),
                request,
                requests: 0,
                warnings: vec![],
                secrets: vec![],
            },
            logs: vec![],
        }
    }
}

/// A host request of a running plugin, sent to the async side with its JSON input.
pub(crate) enum HostCall {
    VarGet(Vec<u8>),
    VarSet(Vec<u8>),
    Http(Vec<u8>),
}

type Ask = (HostCall, mpsc::Sender<Vec<u8>>);

/// The sandbox side of the host: host requests go to the async side, log lines are
/// gathered (at most [`LOG_LINES_MAX`]; masked and cut once the call ends).
struct ChannelHost {
    asks: UnboundedSender<Ask>,
    logs: Vec<String>,
}

impl ChannelHost {
    fn ask(&self, call: HostCall) -> Vec<u8> {
        let gone = || {
            serde_json::to_vec(&serde_json::json!({
                "error": {"code": "plugin.cancelled", "message": "the plugin call has ended"}
            }))
            .unwrap_or_default()
        };
        let (reply, answer) = mpsc::channel();
        if self.asks.send((call, reply)).is_err() {
            return gone();
        }
        answer.recv().unwrap_or_else(|_| gone())
    }
}

impl Host for ChannelHost {
    fn log(&mut self, line: &str) {
        if self.logs.len() < LOG_LINES_MAX {
            self.logs.push(line.to_owned());
        }
    }

    fn var_get(&mut self, input: &[u8]) -> Vec<u8> {
        self.ask(HostCall::VarGet(input.to_vec()))
    }

    fn var_set(&mut self, input: &[u8]) -> Vec<u8> {
        self.ask(HostCall::VarSet(input.to_vec()))
    }

    fn http(&mut self, input: &[u8]) -> Vec<u8> {
        self.ask(HostCall::Http(input.to_vec()))
    }
}

/// The entry of plugin `id` if it may run: no settings row or no readable store
/// folder → `plugin.not_installed`; `new` or `disabled` → `plugin.disabled`.
pub(crate) fn check(engine: &Engine, id: &str) -> Result<InstalledEntry, EngineError> {
    let entry =
        (engine.shared.plugins.installed(id)).ok_or_else(|| EngineError::PluginNotInstalled {
            plugin: id.to_owned(),
        })?;
    if entry.installed.status != PluginStatus::Enabled {
        return Err(EngineError::PluginDisabled {
            plugin: id.to_owned(),
        });
    }
    Ok(entry)
}

/// Runs `export` of plugin `id` with `input`; gives the output and the host back.
pub(crate) async fn call(
    engine: &Engine,
    id: &str,
    export: Export,
    input: Vec<u8>,
    mut host: EngineHost,
    cancel: &CancellationToken,
) -> Result<(Vec<u8>, EngineHost), EngineError> {
    check(engine, id)?;
    let (sha, wasm) = engine.shared.plugins.wasm(id)?;
    let shared = Arc::clone(&engine.shared);
    let stop = cancel.clone();
    let (asks, mut requests) = unbounded_channel::<Ask>();
    let job = engine.blocking(move || {
        let mut sandbox = ChannelHost { asks, logs: vec![] };
        let runtime = &shared.plugins.runtime;
        let runtime = match runtime.get() {
            Some(r) => r,
            None => {
                let new = Runtime::new();
                match new {
                    Ok(new) => runtime.get_or_init(|| new),
                    Err(e) => return (Err(e), sandbox.logs),
                }
            }
        };
        let limits = shared.options.plugin_limits;
        let cancelled = move || stop.is_cancelled();
        let out = runtime.call(
            &sha,
            &wasm,
            export,
            &input,
            &mut sandbox,
            &limits,
            &cancelled,
        );
        (out, sandbox.logs)
    });
    tokio::pin!(job);
    let (out, logs) = loop {
        tokio::select! {
            done = &mut job => break done?,
            Some((ask, reply)) = requests.recv() => {
                let answer = match ask {
                    HostCall::VarGet(req) => vars::get(engine, &mut host.ctx, &req).await,
                    HostCall::VarSet(req) => vars::set(engine, &mut host.ctx, &req).await,
                    HostCall::Http(req) => net::http(engine, &mut host.ctx, &req, cancel).await,
                };
                let _ = reply.send(answer);
            }
        }
    };
    let secrets = Secrets::of(&host.ctx.secrets);
    let masked = logs.into_iter().map(|mut line| {
        secrets.scrub_in_place(&mut line);
        line
    });
    host.logs = cap_logs(masked.collect());
    match out {
        Ok(output) => Ok((output, host)),
        Err(e) => Err(engine_error(id, e)),
    }
}

/// A call error of the plugin crate as the engine reports it, naming plugin `id`.
fn engine_error(id: &str, e: PluginError) -> EngineError {
    let plugin = id.to_owned();
    match e {
        PluginError::Failed { message } => EngineError::PluginFailed { plugin, message },
        PluginError::Abi { reason } => EngineError::PluginAbi { plugin, reason },
        PluginError::Timeout { ms } => EngineError::PluginTimeout { plugin, ms },
        PluginError::Memory { max } => EngineError::PluginMemory { plugin, max },
        PluginError::Cancelled => EngineError::PluginCancelled { plugin },
        PluginError::Trap { reason } => EngineError::PluginTrap { plugin, reason },
        PluginError::InvalidModule { reason } => EngineError::PluginInvalidModule { reason },
        other => EngineError::Internal(other.to_string()),
    }
}
