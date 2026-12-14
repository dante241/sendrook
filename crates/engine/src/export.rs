//! Requests exported as code snippets.

use sendrook_import::export::snippet;
use sendrook_model::{
    Diagnostic, EnvironmentSelection, HeaderOrigin, HeaderOriginKind, Id, RequestKind,
    ResolvedHeader, ResolvedRequest, SendContext, Snippet, SnippetLang,
};

use crate::config::container_vars;
use crate::drafts::current;
use crate::{Engine, EngineError, sensitive};

const MASK: &str = "***";

impl Engine {
    /// Request `id` resolved with `env` (dynamic and unanswered prompt tokens stay
    /// literal), the automatic Content-Type added, credentials masked, rendered as code
    /// in `lang`.
    pub async fn export_snippet(
        &self,
        id: Id,
        lang: SnippetLang,
        env: EnvironmentSelection,
    ) -> Result<Snippet, EngineError> {
        self.check_exportable(id).await?;
        let ctx = SendContext {
            environment: env,
            ..Default::default()
        };
        let request = self.preview(id, &ctx).await?.request;
        Ok(render(lang, request))
    }

    /// Request `id` as [`Engine::export_snippet`] renders it, but with every `{{…}}`
    /// token kept as written instead of resolved.
    pub async fn export_snippet_unresolved(
        &self,
        id: Id,
        lang: SnippetLang,
    ) -> Result<Snippet, EngineError> {
        self.check_exportable(id).await?;
        let request = self.preview_unresolved(id).await?.request;
        Ok(render(lang, request))
    }

    /// Containers are not requests; a WebSocket or Socket.IO session, a gRPC call and an
    /// MCP call have no one-shot snippet (SSE is exported as its plain `GET`).
    async fn check_exportable(&self, id: Id) -> Result<(), EngineError> {
        let s = self.session().await?;
        if container_vars(&s.workspace, id).is_some() {
            return Err(EngineError::ExportNotARequest);
        }
        let kind = current(&s, id)?.request.kind;
        if matches!(
            kind,
            RequestKind::Websocket
                | RequestKind::Grpc
                | RequestKind::Mcp
                | RequestKind::Socketio
                | RequestKind::Mqtt
        ) {
            return Err(EngineError::ExportKindUnsupported { kind });
        }
        Ok(())
    }
}

/// `request` with the automatic Content-Type added and credentials masked, as code in `lang`.
fn render(lang: SnippetLang, mut request: ResolvedRequest) -> Snippet {
    add_content_type(&mut request);
    let mut warnings = export_mask(&mut request);
    let mut snippet = snippet::render(lang, &request);
    warnings.append(&mut snippet.warnings);
    snippet.warnings = warnings;
    snippet
}

/// Adds the Content-Type the transport would send on its own (known up front, not
/// disabled, not set by the user).
fn add_content_type(req: &mut ResolvedRequest) {
    let auto = sendrook_http::auto_headers(req)
        .into_iter()
        .find(|h| h.name == "Content-Type" && !h.disabled && !h.overridden);
    if let Some(value) = auto.and_then(|h| h.value) {
        req.headers.push(ResolvedHeader {
            name: "Content-Type".to_owned(),
            value,
            origin: HeaderOrigin::auto(),
        });
    }
}

/// Replaces the credentials of `req` an export must not show; one
/// `export.credential_masked` warning per replaced value. Auth tab rows, `{{…}}`
/// references and values already holding `***` are kept.
pub(crate) fn export_mask(req: &mut ResolvedRequest) -> Vec<Diagnostic> {
    let mut warnings = Vec::new();
    for h in req
        .headers
        .iter_mut()
        .filter(|h| h.origin.kind != HeaderOriginKind::Auth)
    {
        if is_listed(&sensitive::HEADERS, &h.name) && mask(&mut h.value) {
            warnings.push(masked(format!("header {}", h.name)));
        }
    }
    for (key, value) in &mut req.params {
        if is_listed(&sensitive::QUERY, key) && mask(value) {
            warnings.push(masked(format!("query {key}")));
        }
    }
    warnings
}

fn is_listed(list: &[&str], name: &str) -> bool {
    list.iter().any(|n| n.eq_ignore_ascii_case(name))
}

/// Masks a literal `value`; true when it was replaced.
fn mask(value: &mut String) -> bool {
    if value.contains(MASK) || value.contains("{{") {
        return false;
    }
    *value = MASK.to_owned();
    true
}

fn masked(location: String) -> Diagnostic {
    Diagnostic::new(
        "export.credential_masked",
        format!("{location}: value replaced by ***"),
    )
    .arg("location", location)
}
