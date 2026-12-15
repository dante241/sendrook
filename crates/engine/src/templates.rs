//! Request templates and snippets of the open workspace (`templates/`).

use sendrook_model::{
    Id, ParentRef, RequestDraft, SnippetDef, TemplateContent, TemplateInfo, TemplateList,
    TemplateSaved, TemplatesChanged, WorkspaceTree,
};
use tokio::sync::broadcast;

use crate::{Engine, EngineError};

impl Engine {
    /// Every template of the open workspace.
    pub async fn templates(&self) -> Result<TemplateList, EngineError> {
        todo!()
    }

    /// The template at `path`.
    pub async fn template_read(&self, path: &str) -> Result<TemplateContent, EngineError> {
        let _ = path;
        todo!()
    }

    /// Saves the current draft of `request_id` as request template `name`, without
    /// its credentials.
    pub async fn template_save_from_request(
        &self,
        request_id: Id,
        name: &str,
        replace: bool,
    ) -> Result<TemplateSaved, EngineError> {
        let _ = (request_id, name, replace);
        todo!()
    }

    /// Saves `snippet` as snippet `name`.
    pub async fn snippet_save(
        &self,
        name: &str,
        snippet: SnippetDef,
        replace: bool,
    ) -> Result<TemplateSaved, EngineError> {
        let _ = (name, snippet, replace);
        todo!()
    }

    /// Renames the template at `path` to `name`.
    pub async fn template_rename(
        &self,
        path: &str,
        name: &str,
    ) -> Result<TemplateInfo, EngineError> {
        let _ = (path, name);
        todo!()
    }

    /// Moves the template at `path` to the trash.
    pub async fn template_delete(&self, path: &str) -> Result<(), EngineError> {
        let _ = path;
        todo!()
    }

    /// A new request under `parent` from the request template at `path`, named
    /// `name` (the template's name when `None`).
    pub async fn create_request_from_template(
        &self,
        parent: ParentRef,
        path: &str,
        name: Option<&str>,
        index: Option<usize>,
    ) -> Result<(Id, WorkspaceTree), EngineError> {
        let _ = (parent, path, name, index);
        todo!()
    }

    /// Merges the headers of the snippet at `path` into the draft of `request_id`.
    pub async fn insert_snippet(
        &self,
        request_id: Id,
        path: &str,
    ) -> Result<RequestDraft, EngineError> {
        let _ = (request_id, path);
        todo!()
    }

    /// Every later change of the template files.
    pub fn subscribe_templates(&self) -> broadcast::Receiver<TemplatesChanged> {
        self.template_events.subscribe()
    }
}
