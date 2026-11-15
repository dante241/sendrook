//! Sendrook engine: the single request pipeline used by GUI and CLI.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{PoisonError, RwLock};

use sendrook_http::{HttpError, Outcome, SendOptions};
use sendrook_model::{
    Auth, Body, CURRENT_FORMAT_VERSION, Collection, Diagnostic, Extra, Id, Item, PartValue,
    Request, RequestSettings, ResolvedBody, ResolvedPart, ResolvedPartValue, ResolvedRequest,
    Response, SentRequest, Workspace,
};
use sendrook_workspace::{FileIndex, MANIFEST, WorkspaceError};
use tokio::runtime::{Handle, Runtime};

pub use sendrook_workspace::Opened;
pub use tokio_util::sync::CancellationToken;

/// Failure of an engine call; `code()` is the stable identifier. Transport and
/// workspace errors keep their own codes.
#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error(transparent)]
    Http(#[from] HttpError),
    #[error(transparent)]
    Workspace(#[from] WorkspaceError),
    #[error("request {0} not found")]
    NotFound(Id),
    #[error("no workspace or request file is open")]
    NoWorkspace,
    #[error("execute_blocking called inside an async runtime; await execute instead")]
    BlockingInAsync,
    #[error("cannot start the async runtime: {0}")]
    Runtime(io::Error),
    #[error("internal error: {0}")]
    Internal(String),
}

impl EngineError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Http(e) => e.code(),
            Self::Workspace(e) => e.code(),
            Self::NotFound(_) => "engine.not_found",
            Self::NoWorkspace => "engine.no_workspace",
            Self::BlockingInAsync => "engine.blocking_in_async",
            Self::Runtime(_) => "engine.runtime",
            Self::Internal(_) => "engine.internal",
        }
    }
}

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

/// The open workspace (or a synthetic one wrapping a standalone request file).
struct State {
    /// Base for relative paths in requests: the workspace root or the file's directory.
    root: PathBuf,
    workspace: Workspace,
    #[expect(dead_code, reason = "used once the engine saves edits")]
    file_index: FileIndex,
    #[expect(dead_code, reason = "used once the engine saves edits")]
    read_only: bool,
}

/// Owns its tokio runtime so sync callers (CLI) and async callers (GUI) share one
/// pipeline. Safe to drop inside an async context.
pub struct Engine {
    handle: Handle,
    state: RwLock<Option<State>>,
    _rt: OwnedRuntime,
}

/// Shuts the runtime down without blocking, so dropping inside async never panics.
struct OwnedRuntime(Option<Runtime>);

impl Drop for OwnedRuntime {
    fn drop(&mut self) {
        if let Some(rt) = self.0.take() {
            rt.shutdown_background();
        }
    }
}

impl Engine {
    pub fn new() -> Result<Engine, EngineError> {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .map_err(EngineError::Runtime)?;
        Ok(Engine {
            handle: rt.handle().clone(),
            state: RwLock::new(None),
            _rt: OwnedRuntime(Some(rt)),
        })
    }

    pub fn create_workspace(&self, dir: &Path, name: &str) -> Result<Opened, EngineError> {
        let opened = sendrook_workspace::create(dir, name)?;
        self.set_state(root_of(dir), opened.clone());
        Ok(opened)
    }

    pub fn open_workspace(&self, dir: &Path) -> Result<Opened, EngineError> {
        let opened = sendrook_workspace::open(dir)?;
        self.set_state(root_of(dir), opened.clone());
        Ok(opened)
    }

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
                self.set_state(root.to_path_buf(), opened);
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
        *self.state.write().unwrap_or_else(PoisonError::into_inner) = Some(State {
            root: dir,
            workspace,
            file_index: FileIndex::default(),
            read_only: false,
        });
        Ok(id)
    }

    pub async fn execute(
        &self,
        id: Id,
        cancel: CancellationToken,
    ) -> Result<ExecutionResult, EngineError> {
        let resolved = self.resolve(id)?;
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

    fn set_state(&self, root: PathBuf, opened: Opened) {
        *self.state.write().unwrap_or_else(PoisonError::into_inner) = Some(State {
            root,
            workspace: opened.workspace,
            file_index: opened.file_index,
            read_only: opened.read_only,
        });
    }

    /// Request `id` with settings merged workspace → collection → folders → request →
    /// defaults and relative paths resolved against the root.
    fn resolve(&self, id: Id) -> Result<ResolvedRequest, EngineError> {
        let guard = self.state.read().unwrap_or_else(PoisonError::into_inner);
        let state = guard.as_ref().ok_or(EngineError::NoWorkspace)?;
        let (request, settings) = find(&state.workspace, id).ok_or(EngineError::NotFound(id))?;
        let root = &state.root;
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
        let enabled = |rows: &[sendrook_model::KeyValue]| {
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
}

/// Absolute root for resolving relative request paths.
fn root_of(dir: &Path) -> PathBuf {
    dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf())
}

/// Request `id` and its merged (not yet defaulted) settings.
fn find(ws: &Workspace, id: Id) -> Option<(&Request, RequestSettings)> {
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

fn path_str(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}
