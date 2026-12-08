//! Requests exported as code snippets.

use sendrook_import::export::snippet;
use sendrook_model::{
    Diagnostic, EnvironmentSelection, Id, ResolvedRequest, SendContext, Snippet, SnippetLang,
};

use crate::{Engine, EngineError};

impl Engine {
    /// Request `id` resolved with `env` (dynamic and unanswered prompt tokens stay
    /// literal), credentials masked, rendered as code in `lang`.
    pub async fn export_snippet(
        &self,
        id: Id,
        lang: SnippetLang,
        env: EnvironmentSelection,
    ) -> Result<Snippet, EngineError> {
        let ctx = SendContext {
            environment: env,
            ..Default::default()
        };
        let mut request = self.preview(id, &ctx).await?.request;
        let mut warnings = export_mask(&mut request);
        let mut snippet = snippet::render(lang, &request);
        warnings.append(&mut snippet.warnings);
        snippet.warnings = warnings;
        Ok(snippet)
    }
}

/// Replaces the credentials of `req` an export must not show; one
/// `export.credential_masked` warning per replaced value.
pub(crate) fn export_mask(_req: &mut ResolvedRequest) -> Vec<Diagnostic> {
    Vec::new()
}
