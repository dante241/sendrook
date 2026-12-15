//! `Auth::Plugin`: the auth type's `sr_auth` gives the headers and query of a send.

use sendrook_model::{PluginAuth, ResolvedRequest, SendContext};

use crate::{CancellationToken, Engine, EngineError};

/// What a plugin auth adds to a send.
#[derive(Debug, Default)]
pub(crate) struct Applied {
    pub(crate) headers: Vec<(String, String)>,
    pub(crate) query: Vec<(String, String)>,
    /// Generated values and `secret` fields, masked wherever the send is shown.
    pub(crate) secrets: Vec<String>,
}

/// Runs the auth type `auth.auth_type` of plugin `auth.plugin` for `req`.
pub(crate) async fn apply(
    engine: &Engine,
    req: &ResolvedRequest,
    auth: &PluginAuth,
    ctx: &SendContext,
    cancel: &CancellationToken,
) -> Result<Applied, EngineError> {
    let Some(entry) = engine.shared.plugins.installed(&auth.plugin) else {
        return Err(EngineError::PluginNotInstalled {
            plugin: auth.plugin.clone(),
        });
    };
    let _ = (entry, req, ctx, cancel);
    todo!("plugin auth (M11B T11)")
}
