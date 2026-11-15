//! The one send pipeline: resolve a request against the session, then transport it.

use std::path::Path;

use sendrook_http::{Outcome, SendOptions};
use sendrook_model::{
    AutoHeader, Body, Diagnostic, Id, Item, KeyValue, PartValue, Request, RequestDraft,
    RequestSettings, ResolvedBody, ResolvedPart, ResolvedPartValue, ResolvedRequest, Response,
    ResponseView, SentRequest, Workspace,
};
use tokio::runtime::Handle;

use crate::{CancellationToken, Engine, EngineError, Session, path_str};

// One value per execution; boxing would only complicate pattern matching.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum ExecutionResult {
    Completed {
        response: Response,
        sent: SentRequest,
        warnings: Vec<Diagnostic>,
    },
    Cancelled,
}

impl Engine {
    pub async fn execute(
        &self,
        id: Id,
        cancel: CancellationToken,
    ) -> Result<ExecutionResult, EngineError> {
        let resolved = resolve(&*self.session().await?, id)?;
        let task = self.handle.spawn(async move {
            sendrook_http::send(&resolved, &SendOptions::default(), cancel).await
        });
        let outcome = task
            .await
            .map_err(|e| EngineError::Internal(e.to_string()))??;
        Ok(match outcome {
            Outcome::Completed { response, sent } => ExecutionResult::Completed {
                response,
                sent,
                warnings: vec![],
            },
            Outcome::Cancelled => ExecutionResult::Cancelled,
        })
    }

    /// Sync wrapper over [`Engine::execute`]; refuses to run inside an async runtime.
    pub fn execute_blocking(
        &self,
        id: Id,
        cancel: CancellationToken,
    ) -> Result<ExecutionResult, EngineError> {
        if Handle::try_current().is_ok() {
            return Err(EngineError::BlockingInAsync);
        }
        self.handle.block_on(self.execute(id, cancel))
    }

    /// Sends `id` and keeps the response for `tab`; `None` = cancelled.
    pub async fn send_for_tab(
        &self,
        _tab: &str,
        _id: Id,
        _cancel: CancellationToken,
    ) -> Result<Option<ResponseView>, EngineError> {
        Err(EngineError::Unimplemented)
    }

    pub async fn auto_headers(&self, _id: Id) -> Result<Vec<AutoHeader>, EngineError> {
        Err(EngineError::Unimplemented)
    }

    /// Replaces the draft of `id` with the parsed command, keeping its id and name.
    pub async fn import_curl(
        &self,
        _id: Id,
        _text: &str,
    ) -> Result<(RequestDraft, Vec<Diagnostic>), EngineError> {
        Err(EngineError::Unimplemented)
    }

    pub async fn export_curl(&self, _id: Id) -> Result<String, EngineError> {
        Err(EngineError::Unimplemented)
    }

    /// `abs` relative to the workspace root (`/`-separated); outside the root only
    /// when the user allows it (then `abs` itself).
    pub async fn workspace_relative_path(&self, _abs: &Path) -> Result<String, EngineError> {
        Err(EngineError::Unimplemented)
    }
}

/// Request `id` with settings merged workspace → collection → folders → request →
/// defaults and relative paths resolved against the root.
pub(crate) fn resolve(session: &Session, id: Id) -> Result<ResolvedRequest, EngineError> {
    let (request, settings) = find(&session.workspace, id).ok_or(EngineError::NotFound(id))?;
    let root = &session.root;
    let mut settings = settings.effective();
    if let Some(cert) = settings.client_cert.as_mut() {
        cert.cert_path = path_str(&root.join(&cert.cert_path));
        cert.key_path = path_str(&root.join(&cert.key_path));
    }
    let body = match &request.body {
        Body::None => ResolvedBody::None,
        Body::Raw { lang, text, .. } => ResolvedBody::Raw {
            lang: *lang,
            text: text.clone(),
        },
        Body::FormUrlencoded { fields, .. } => ResolvedBody::FormUrlencoded(
            fields
                .iter()
                .filter(|f| f.enabled)
                .map(|f| (f.key.clone(), f.value.clone()))
                .collect(),
        ),
        Body::Multipart { parts, .. } => ResolvedBody::Multipart(
            parts
                .iter()
                .filter(|p| p.enabled)
                .map(|p| ResolvedPart {
                    name: p.name.clone(),
                    value: match &p.value {
                        PartValue::Text { value, .. } => ResolvedPartValue::Text(value.clone()),
                        PartValue::File {
                            path, content_type, ..
                        } => ResolvedPartValue::File {
                            path: root.join(path),
                            content_type: content_type.clone(),
                        },
                    },
                })
                .collect(),
        ),
        Body::Binary { path, .. } => ResolvedBody::Binary(root.join(path)),
    };
    let enabled = |rows: &[KeyValue]| {
        rows.iter()
            .filter(|r| r.enabled)
            .map(|r| (r.key.clone(), r.value.clone()))
            .collect()
    };
    Ok(ResolvedRequest {
        method: request.method.clone(),
        url: request.url.clone(),
        params: enabled(&request.params),
        headers: enabled(&request.headers),
        disabled_auto_headers: request.disabled_auto_headers.clone(),
        body,
        settings,
    })
}

/// Request `id` and its merged (not yet defaulted) settings.
pub(crate) fn find(ws: &Workspace, id: Id) -> Option<(&Request, RequestSettings)> {
    ws.collections
        .iter()
        .find_map(|c| find_in(&c.items, id, ws.settings.overlay(&c.settings)))
}

fn find_in(
    items: &[Item],
    id: Id,
    inherited: RequestSettings,
) -> Option<(&Request, RequestSettings)> {
    items.iter().find_map(|item| match item {
        Item::Request(r) if r.id == id => Some((r, inherited.overlay(&r.settings))),
        Item::Request(_) => None,
        Item::Folder(f) => find_in(&f.items, id, inherited.overlay(&f.settings)),
    })
}
