//! Calls into a plugin: the sandbox runs on the blocking pool, outside the session
//! lock, while the async side answers the plugin's host requests.
#![expect(dead_code, reason = "plugin calls (M11B T9)")]

use sendrook_model::{Diagnostic, Id, PluginGrants, PluginManifest, SendContext};

use super::{Export, InstalledEntry};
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

/// The host of one plugin call: its state and the lines it logged.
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

/// Runs `export` of plugin `id` with `input`; gives the output and the host back.
pub(crate) async fn call(
    engine: &Engine,
    id: &str,
    export: Export,
    input: Vec<u8>,
    host: EngineHost,
    cancel: &CancellationToken,
) -> Result<(Vec<u8>, EngineHost), EngineError> {
    let _ = (engine, id, export, input, host, cancel);
    todo!("plugin call (M11B T9)")
}
