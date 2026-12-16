//! Calls into a plugin: the sandbox runs on the blocking pool, outside the session
//! lock, while the async side answers the plugin's host requests.

use std::sync::{Arc, mpsc};

use sendrook_model::{
    Diagnostic, Id, PluginGrants, PluginManifest, PluginStatus, Response, SendContext, SentRequest,
};
use sendrook_plugin::{Host, Runtime};
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

use super::{Export, InstalledEntry, LOG_LINES_MAX, PluginError, net, vars};
use crate::console::{Finish, Recording};
use crate::console_redact::Secrets;
use crate::{CancellationToken, Engine, EngineError};

/// How a request of the plugin ended; its console entry closes with the call.
pub(crate) enum Ended {
    /// The exchange (its body already discarded) and the first bytes of what the
    /// plugin received, enough for the preview.
    Completed(Box<(SentRequest, Response, Vec<u8>)>),
    Cancelled,
    Failed(EngineError),
}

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
    /// Values to mask in the logs, errors and console entries of the call: the send's
    /// secrets, then those the call learns.
    pub(crate) secrets: Vec<String>,
    /// The plugin's own requests, their entries running until [`HostCtx::close`].
    pub(crate) running: Vec<(Recording, Ended)>,
}

impl HostCtx {
    /// Ends the console entries of the plugin's own requests, masked with the call's
    /// secrets, the `values` its output generated and the credentials of its output
    /// `headers`.
    pub(crate) fn close(
        &mut self,
        engine: &Engine,
        values: &[String],
        headers: &[(String, String)],
    ) {
        let console = &engine.shared.console;
        for (mut rec, ended) in self.running.drain(..) {
            rec.learn(&self.secrets, headers);
            rec.learn(values, &[]);
            match ended {
                Ended::Completed(exchange) => {
                    let (sent, response, body) = *exchange;
                    let want = (rec.prefix_len() as usize).min(body.len());
                    let prefix = &body[..want];
                    let how = Finish::Completed {
                        sent: &sent,
                        response: &response,
                        prefix,
                    };
                    console.finish(rec, how);
                }
                Ended::Cancelled => console.finish(rec, Finish::Cancelled),
                Ended::Failed(e) => console.finish(rec, Finish::Failed(&e)),
            }
        }
    }
}

/// The host of one plugin call: its state and the lines it logged (masked with the
/// host's secrets, not cut yet: the caller masks what it generated, then
/// [`super::cap_logs`]).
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
                running: vec![],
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

/// Runs `export` of plugin `id` with `input`; gives the output and the host back,
/// whose caller ends its running entries ([`HostCtx::close`]) and cuts its logs.
/// Logs and errors are masked with the host's secrets; on an error the entries are
/// ended here.
pub(crate) async fn call(
    engine: &Engine,
    id: &str,
    export: Export,
    input: Vec<u8>,
    mut host: EngineHost,
    cancel: &CancellationToken,
) -> Result<(Vec<u8>, EngineHost), EngineError> {
    check(engine, id)?;
    let shared = Arc::clone(&engine.shared);
    let plugin = id.to_owned();
    let stop = cancel.clone();
    let (asks, mut requests) = unbounded_channel::<Ask>();
    // The module read (and hash check) runs off the async threads too.
    let job = engine.blocking(move || {
        let (sha, wasm) = shared.plugins.wasm(&plugin)?;
        let mut sandbox = ChannelHost { asks, logs: vec![] };
        let runtime = &shared.plugins.runtime;
        let runtime = match runtime.get() {
            Some(r) => r,
            None => {
                let new = Runtime::new();
                match new {
                    Ok(new) => runtime.get_or_init(|| new),
                    Err(e) => return Ok((Err(e), sandbox.logs)),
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
        Ok((out, sandbox.logs))
    });
    tokio::pin!(job);
    let done = loop {
        tokio::select! {
            done = &mut job => break done.and_then(|done| done),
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
    let (out, logs) = match done {
        Ok(done) => done,
        Err(e) => {
            host.ctx.close(engine, &[], &[]);
            return Err(e);
        }
    };
    let secrets = Secrets::of(&host.ctx.secrets);
    host.logs = logs;
    for line in &mut host.logs {
        secrets.scrub_in_place(line);
    }
    match out {
        Ok(output) => Ok((output, host)),
        Err(e) => {
            host.ctx.close(engine, &[], &[]);
            Err(engine_error(id, e, &secrets))
        }
    }
}

/// A call error of the plugin crate as the engine reports it, naming plugin `id`;
/// the text the plugin chose is masked with `secrets`.
fn engine_error(id: &str, e: PluginError, secrets: &Secrets) -> EngineError {
    let plugin = id.to_owned();
    let masked = |mut text: String| {
        secrets.scrub_in_place(&mut text);
        text
    };
    match e {
        PluginError::Failed { message } => EngineError::PluginFailed {
            plugin,
            message: masked(message),
        },
        PluginError::Abi { reason } => EngineError::PluginAbi {
            plugin,
            reason: masked(reason),
        },
        PluginError::Timeout { ms } => EngineError::PluginTimeout { plugin, ms },
        PluginError::Memory { max } => EngineError::PluginMemory { plugin, max },
        PluginError::Cancelled => EngineError::PluginCancelled { plugin },
        PluginError::Trap { reason } => EngineError::PluginTrap {
            plugin,
            reason: masked(reason),
        },
        PluginError::InvalidModule { reason } => EngineError::PluginInvalidModule { reason },
        other => EngineError::Internal(other.to_string()),
    }
}
