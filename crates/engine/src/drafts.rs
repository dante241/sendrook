//! Unsaved edits, kept outside the workspace model until saved.

use std::collections::BTreeMap;

use sendrook_model::{
    ConflictChoice, ConflictKind, Id, Request, RequestConflict, RequestDraft, RequestEdit,
    RequestKind, WorkspaceEvent,
};

use crate::ops::{remove, request_mut};
use crate::send::find;
use crate::{Engine, EngineError, Session, tree_of};

/// Unsaved request edits of the session, by request id; then the requests that exist
/// only in the session (opened from history, never saved), by id.
#[derive(Debug, Default)]
pub(crate) struct Drafts(
    pub(crate) BTreeMap<Id, RequestDraft>,
    pub(crate) BTreeMap<Id, Unsaved>,
);

/// A request not in the workspace yet: it resolves variables, headers and auth as if
/// it sat under `parent` (the workspace root when `None`).
#[derive(Debug, Clone)]
pub(crate) struct Unsaved {
    pub(crate) request: Request,
    pub(crate) parent: Option<Id>,
}

/// The saved request `id` (or the unsaved one), as a clean draft.
fn saved(s: &Session, id: Id) -> Result<RequestDraft, EngineError> {
    let request = match find(&s.workspace, id) {
        Some((request, _)) => request,
        None => {
            &s.drafts
                .1
                .get(&id)
                .ok_or(EngineError::NotFound(id))?
                .request
        }
    };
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

    /// Opens `request` under a new id as an unsaved draft resolving as if it sat under
    /// `parent`; it is never sent by itself and writes no file. Only HTTP requests:
    /// another kind is `ai.invalid_output {kind:"request", reason:"not_http"}`.
    pub async fn open_unsaved(
        &self,
        mut request: Request,
        parent: Option<Id>,
    ) -> Result<RequestDraft, EngineError> {
        if request.kind != RequestKind::Http {
            return Err(EngineError::AiInvalidOutput {
                kind: "request".into(),
                reason: "not_http".into(),
            });
        }
        request.id = Id::new();
        let mut s = self.session().await?;
        s.drafts.1.insert(
            request.id,
            Unsaved {
                request: request.clone(),
                parent,
            },
        );
        Ok(RequestDraft {
            request,
            dirty: false,
            conflict: None,
        })
    }

    pub async fn edit_request(
        &self,
        id: Id,
        edit: RequestEdit,
    ) -> Result<RequestDraft, EngineError> {
        let mut s = self.session().await?;
        let mut draft = current(&s, id)?;
        let before = draft.request.clone();
        draft.request.apply(edit);
        // An edit that changes nothing (e.g. the same request kind) leaves the draft as it was.
        if draft.request == before {
            return Ok(draft);
        }
        draft.dirty = true;
        s.drafts.0.insert(id, draft.clone());
        // A new kind changes how the request shows in every window's tree.
        if draft.request.kind != before.kind {
            let _ = self.events.send(WorkspaceEvent {
                tree: tree_of(&s.root, &s.workspace, s.read_only),
                changed: vec![id],
                removed: vec![],
                conflicts: vec![],
                active_env: crate::config::active_env(&s),
                vars_revision: s.vars_revision,
            });
        }
        Ok(draft)
    }

    /// Writes the draft of `id` (only that request) and drops it. When its file
    /// changed on disk since it was read, nothing is written: the draft comes
    /// back marked in conflict, as the watcher would have marked it (or is gone,
    /// reloaded from disk, when the file change policy dropped it).
    pub async fn save_request(&self, id: Id) -> Result<RequestDraft, EngineError> {
        let mut s = self.session().await?;
        let Some(draft) = s.drafts.0.get(&id).cloned() else {
            return saved(&s, id);
        };
        let conflicts = self.refresh(&mut s).await?;
        if conflicts.iter().any(|(c, _)| *c == id) || !s.drafts.0.contains_key(&id) {
            return current(&s, id);
        }
        self.write(&mut s, |ws| {
            *request_mut(ws, id).ok_or(EngineError::NotFound(id))? = draft.request;
            Ok(())
        })
        .await?;
        s.drafts.0.remove(&id);
        s.conflict_bases.remove(&id);
        saved(&s, id)
    }

    /// Drops the draft of `id`, and with it the request when only that draft
    /// kept it in the model after its file was deleted on disk (returning its
    /// last saved version).
    pub async fn discard_draft(&self, id: Id) -> Result<RequestDraft, EngineError> {
        let mut s = self.session().await?;
        if let Some(unsaved) = s.drafts.1.remove(&id) {
            s.drafts.0.remove(&id);
            return Ok(RequestDraft {
                request: unsaved.request,
                dirty: false,
                conflict: None,
            });
        }
        let draft = s.drafts.0.remove(&id);
        s.conflict_bases.remove(&id);
        let last = saved(&s, id)?;
        // A file restored since the deletion is in the index again: keep it.
        let gone = draft.is_some_and(|d| d.conflict == Some(ConflictKind::DeletedOnDisk))
            && s.index.path(id).is_none();
        if gone {
            remove(&mut s.workspace, id)?;
            // Nobody listening is fine: the model is updated either way.
            let _ = self.events.send(WorkspaceEvent {
                tree: tree_of(&s.root, &s.workspace, s.read_only),
                changed: vec![],
                removed: vec![id],
                conflicts: vec![],
                active_env: crate::config::active_env(&s),
                vars_revision: s.vars_revision,
            });
        }
        Ok(last)
    }

    /// `KeepMine` keeps the draft and clears its conflict; `TakeDisk` discards it.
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
                s.conflict_bases.remove(&id);
                current(&s, id)
            }
            ConflictChoice::TakeDisk => self.discard_draft(id).await,
        }
    }

    /// The versions of `id` to compare while its file is in conflict with its draft:
    /// what both started from, the disk's and the tab's.
    pub async fn request_conflict(&self, id: Id) -> Result<RequestConflict, EngineError> {
        let s = self.session().await?;
        let mine = current(&s, id)?.request;
        let path = s.index.path(id);
        let disk = path
            .and_then(|_| find(&s.workspace, id))
            .map(|(r, _)| r.clone());
        Ok(RequestConflict {
            file: path
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().into_owned()),
            base: s.conflict_bases.get(&id).cloned(),
            disk,
            mine,
        })
    }

    /// Ids of requests in the workspace (or unsaved, from history) with unsaved edits.
    pub async fn dirty_requests(&self) -> Vec<Id> {
        let Ok(s) = self.session().await else {
            return Vec::new();
        };
        s.drafts
            .0
            .iter()
            .filter(|(id, d)| {
                d.dirty && (find(&s.workspace, **id).is_some() || s.drafts.1.contains_key(id))
            })
            .map(|(id, _)| *id)
            .collect()
    }
}
