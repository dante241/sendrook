//! Unsaved edits, kept outside the workspace model until saved.

use std::collections::BTreeMap;

use sendrook_model::{ConflictChoice, Id, RequestDraft, RequestEdit};

use crate::ops::request_mut;
use crate::send::find;
use crate::{Engine, EngineError, Session};

/// Unsaved request edits of the session, by request id.
#[derive(Debug, Default)]
pub(crate) struct Drafts(pub(crate) BTreeMap<Id, RequestDraft>);

/// The saved request `id`, as a clean draft.
fn saved(s: &Session, id: Id) -> Result<RequestDraft, EngineError> {
    let (request, _) = find(&s.workspace, id).ok_or(EngineError::NotFound(id))?;
    Ok(RequestDraft {
        request: request.clone(),
        dirty: false,
        conflict: None,
    })
}

/// The draft of `id` if any, else the saved request.
pub(crate) fn current(s: &Session, id: Id) -> Result<RequestDraft, EngineError> {
    match s.drafts.0.get(&id) {
        Some(d) => Ok(d.clone()),
        None => saved(s, id),
    }
}

impl Engine {
    /// The draft of `id` if any, else the saved request.
    pub async fn request(&self, id: Id) -> Result<RequestDraft, EngineError> {
        current(&*self.session().await?, id)
    }

    pub async fn edit_request(
        &self,
        id: Id,
        edit: RequestEdit,
    ) -> Result<RequestDraft, EngineError> {
        let mut s = self.session().await?;
        let mut draft = current(&s, id)?;
        draft.request.apply(edit);
        draft.dirty = true;
        s.drafts.0.insert(id, draft.clone());
        Ok(draft)
    }

    /// Writes the draft of `id` (only that request) and drops it.
    pub async fn save_request(&self, id: Id) -> Result<RequestDraft, EngineError> {
        let mut s = self.session().await?;
        let Some(draft) = s.drafts.0.get(&id).cloned() else {
            return saved(&s, id);
        };
        self.commit(&mut s, |ws| {
            *request_mut(ws, id).ok_or(EngineError::NotFound(id))? = draft.request;
            Ok(())
        })
        .await?;
        s.drafts.0.remove(&id);
        saved(&s, id)
    }

    pub async fn discard_draft(&self, id: Id) -> Result<RequestDraft, EngineError> {
        let mut s = self.session().await?;
        s.drafts.0.remove(&id);
        saved(&s, id)
    }

    /// `KeepMine` keeps the draft and clears its conflict; `TakeDisk` drops it.
    pub async fn resolve_conflict(
        &self,
        id: Id,
        choice: ConflictChoice,
    ) -> Result<RequestDraft, EngineError> {
        match choice {
            ConflictChoice::KeepMine => {
                let mut s = self.session().await?;
                if let Some(d) = s.drafts.0.get_mut(&id) {
                    d.conflict = None;
                }
                current(&s, id)
            }
            ConflictChoice::TakeDisk => self.discard_draft(id).await,
        }
    }

    /// Ids of requests in the workspace with unsaved edits.
    pub async fn dirty_requests(&self) -> Vec<Id> {
        let Ok(s) = self.session().await else {
            return Vec::new();
        };
        s.drafts
            .0
            .iter()
            .filter(|(id, d)| d.dirty && find(&s.workspace, **id).is_some())
            .map(|(id, _)| *id)
            .collect()
    }
}
