//! Request auth: the auth a request sends with (inheritance), applying it to the
//! wire request, and the preview of what it adds (D21 hooks).

use sendrook_model::{
    Auth, Diagnostic, HeaderOrigin, HeaderOriginKind, Id, InheritedAuth, Request, ResolvedRequest,
    SendContext,
};

use crate::vars::Ancestry;
use crate::{CancellationToken, Engine, EngineError, not_implemented};

/// What applying auth to a send produced.
#[derive(Debug, Default)]
pub(crate) struct AuthApplied {
    /// Generated values the console must mask.
    pub secrets: Vec<String>,
    pub warnings: Vec<Diagnostic>,
}

/// The auth request `req` under `anc` sends with, and the item it comes from.
pub(crate) fn effective_auth(_anc: &Ancestry, req: &Request) -> (Auth, HeaderOrigin) {
    let owner = HeaderOrigin {
        kind: HeaderOriginKind::Request,
        id: Some(req.id),
        name: Some(req.name.clone()),
    };
    (Auth::None, owner)
}

/// Adds the headers/query/signature of `auth` (owned by `owner`) to `req`.
pub(crate) async fn apply_auth(
    _engine: &Engine,
    _req: &mut ResolvedRequest,
    _auth: Auth,
    _owner: HeaderOrigin,
    _ctx: &SendContext,
    _cancel: &CancellationToken,
) -> Result<AuthApplied, EngineError> {
    Ok(AuthApplied::default())
}

/// The `(header, value)` rows `auth` adds to a preview (cURL export, auto headers);
/// generated values show as `***`. Never calls a token provider or the secret store.
pub(crate) fn preview_auth(
    _engine: &Engine,
    _req: &mut Request,
    _auth: &Auth,
    _owner: &HeaderOrigin,
    _ctx: &SendContext,
) -> Vec<(String, String)> {
    Vec::new()
}

impl Engine {
    /// The auth request `id` inherits from its folders and collection.
    pub async fn inherited_auth(&self, _id: Id) -> Result<InheritedAuth, EngineError> {
        Err(not_implemented())
    }
}
