//! Workspace structure operations: tree, create/rename/delete/move items.

use std::path::{Path, PathBuf};

use sendrook_model::{
    Auth, CURRENT_FORMAT_VERSION, Collection, DeleteReceipt, Extra, Id, Item, KeyValue, NewItem,
    ParentRef, RawLang, RequestSettings, UndoId, Workspace, WorkspaceTemplate, WorkspaceTree,
};
use sendrook_workspace::{FileIndex, MANIFEST, Opened};

use crate::send::find;
use crate::{Engine, EngineError, Session, tree_of};

/// Fills a just-created workspace at `dir` with the content of `template`.
pub(crate) fn apply_template(
    _dir: &Path,
    _opened: &mut Opened,
    template: WorkspaceTemplate,
) -> Result<(), EngineError> {
    match template {
        WorkspaceTemplate::Empty => Ok(()),
        WorkspaceTemplate::Demo => Err(EngineError::Unimplemented),
    }
}

impl Engine {
    /// Opens the workspace containing `path` (nearest `sendrook.yaml` upwards) when
    /// that workspace loads this very file; otherwise the file alone, with its
    /// directory as root. Returns the request id.
    pub fn open_request_file(&self, path: &Path) -> Result<Id, EngineError> {
        let request = sendrook_workspace::read_request_file(path)?;
        let id = request.id;
        // Just read, so it exists; canonical form makes the workspace lookup exact.
        let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        let dir = path.parent().unwrap_or(Path::new("/")).to_path_buf();
        if let Some(root) = dir.ancestors().find(|d| d.join(MANIFEST).is_file()) {
            let opened = sendrook_workspace::open(root)?;
            let loads_this_file = opened
                .file_index
                .path(id)
                .is_some_and(|rel| root.join(rel).canonicalize().is_ok_and(|p| p == path));
            if loads_this_file && find(&opened.workspace, id).is_some() {
                *self.session_slot_sync()? = Some(Session::new(root.to_path_buf(), opened, None));
                return Ok(id);
            }
        }
        let workspace = Workspace {
            id: Id::new(),
            name: request.name.clone(),
            format_version: CURRENT_FORMAT_VERSION,
            settings: RequestSettings::default(),
            collections: vec![Collection {
                id: Id::new(),
                name: request.name.clone(),
                auth: Auth::Inherit,
                settings: RequestSettings::default(),
                items: vec![Item::Request(request)],
                extra: Extra::new(),
            }],
            extra: Extra::new(),
        };
        let opened = Opened {
            workspace,
            file_index: FileIndex::default(),
            read_only: false,
            warnings: vec![],
        };
        *self.session_slot_sync()? = Some(Session::new(dir, opened, None));
        Ok(id)
    }

    pub async fn tree(&self) -> Result<WorkspaceTree, EngineError> {
        let s = self.session().await?;
        Ok(tree_of(&s.root, &s.workspace, s.read_only))
    }

    pub async fn create_item(
        &self,
        _parent: ParentRef,
        _kind: NewItem,
        _name: &str,
        _index: Option<usize>,
    ) -> Result<(Id, WorkspaceTree), EngineError> {
        Err(EngineError::Unimplemented)
    }

    pub async fn rename_item(&self, _id: Id, _name: &str) -> Result<WorkspaceTree, EngineError> {
        Err(EngineError::Unimplemented)
    }

    pub async fn delete_items(&self, _ids: &[Id]) -> Result<DeleteReceipt, EngineError> {
        Err(EngineError::Unimplemented)
    }

    pub async fn restore_deleted(&self, _undo: UndoId) -> Result<WorkspaceTree, EngineError> {
        Err(EngineError::Unimplemented)
    }

    pub async fn duplicate_item(
        &self,
        _id: Id,
        _name: &str,
    ) -> Result<(Id, WorkspaceTree), EngineError> {
        Err(EngineError::Unimplemented)
    }

    /// Moves `ids` (in that order) under `parent`, starting at `index`.
    pub async fn move_items(
        &self,
        _ids: &[Id],
        _parent: ParentRef,
        _index: usize,
    ) -> Result<WorkspaceTree, EngineError> {
        Err(EngineError::Unimplemented)
    }

    /// Absolute path of the file holding `id`.
    pub fn item_file(&self, _id: Id) -> Result<PathBuf, EngineError> {
        Err(EngineError::Unimplemented)
    }

    pub fn bulk_to_text(rows: &[KeyValue]) -> String {
        sendrook_model::bulk::to_text(rows)
    }

    pub fn bulk_from_text(t: &str) -> Vec<KeyValue> {
        sendrook_model::bulk::from_text(t)
    }

    pub async fn format_body(&self, _lang: RawLang, _text: String) -> Result<String, EngineError> {
        Err(EngineError::Unimplemented)
    }
}
