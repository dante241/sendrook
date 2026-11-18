//! OAuth 2.0: access tokens of auth owners (cache + secret store) and the
//! interactive sign-in flows.

use sendrook_model::{EffectiveSettings, Id, OAuth2Auth, OAuth2Flow, SendContext, TokenInfo};

use crate::{CancellationToken, Engine, EngineError, not_implemented};

/// `(token_type prefix, token)` for the OAuth2 auth `cfg` of `owner_id`.
#[allow(dead_code, reason = "hook frozen for the auth pipeline (D21)")]
pub(crate) async fn access_token(
    _engine: &Engine,
    _owner_id: Id,
    _cfg: &OAuth2Auth,
    _settings: &EffectiveSettings,
    _ctx: &SendContext,
    _cancel: &CancellationToken,
) -> Result<(String, String), EngineError> {
    Err(not_implemented())
}

/// Whether a token of `owner_id` is cached (memory or secret store); no network.
#[allow(dead_code, reason = "hook frozen for the auth preview (D29)")]
pub(crate) fn has_cached_token(_engine: &Engine, _owner_id: Id, _ctx: &SendContext) -> bool {
    false
}

impl Engine {
    /// Starts the interactive sign-in of the OAuth2 auth of `owner_id`.
    pub async fn oauth2_authorize(
        &self,
        _owner_id: Id,
        _ctx: SendContext,
    ) -> Result<OAuth2Flow, EngineError> {
        Err(not_implemented())
    }

    /// Waits for sign-in flow `flow_id` to give a token.
    pub async fn oauth2_wait(
        &self,
        _flow_id: String,
        _cancel: CancellationToken,
    ) -> Result<TokenInfo, EngineError> {
        Err(not_implemented())
    }

    /// Stops sign-in flow `flow_id`.
    pub async fn oauth2_cancel(&self, _flow_id: String) -> Result<(), EngineError> {
        Err(not_implemented())
    }

    /// The token state of the OAuth2 auth of `owner_id`, if a token is held.
    pub async fn oauth2_token_info(&self, _owner_id: Id) -> Result<Option<TokenInfo>, EngineError> {
        Err(not_implemented())
    }

    /// Forgets the token of the OAuth2 auth of `owner_id`.
    pub async fn oauth2_token_clear(&self, _owner_id: Id) -> Result<(), EngineError> {
        Err(not_implemented())
    }
}
