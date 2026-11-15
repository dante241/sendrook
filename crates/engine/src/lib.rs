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
use sendrook_workspace::{MANIFEST, WorkspaceError};
use tokio::runtime::{Handle, Runtime};

pub use sendrook_workspace::Opened;
pub use tokio_util::sync::CancellationToken;

/// Failure of an engine call; `code()` is the stable identifier (D7). Transport and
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
    /// Base for relative paths in requests (AR-26).
    root: PathBuf,
    workspace: Workspace,
}

/// Owns its tokio runtime so sync callers (CLI) and async callers (GUI) share one
/// pipeline (D5). Safe to drop inside an async context.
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

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine {
    // Failing to start a runtime (no threads/fds left) leaves nothing to recover.
    #[allow(clippy::expect_used)]
    pub fn new() -> Engine {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("cannot start the tokio runtime");
        Engine {
            handle: rt.handle().clone(),
            state: RwLock::new(None),
            _rt: OwnedRuntime(Some(rt)),
        }
    }

    pub fn create_workspace(&self, dir: &Path, name: &str) -> Result<Opened, EngineError> {
        let opened = sendrook_workspace::create(dir, name)?;
        self.set_state(dir, &opened);
        Ok(opened)
    }

    pub fn open_workspace(&self, dir: &Path) -> Result<Opened, EngineError> {
        let opened = sendrook_workspace::open(dir)?;
        self.set_state(dir, &opened);
        Ok(opened)
    }

    /// Opens the workspace containing `path` (nearest `sendrook.yaml` upwards), or the
    /// file alone with its directory as root. Returns the request id.
    pub fn open_request_file(&self, path: &Path) -> Result<Id, EngineError> {
        let path = path.canonicalize().map_err(|e| io_error(path, e))?;
        let request = sendrook_workspace::read_request_file(&path)?;
        let id = request.id;
        let dir = path.parent().unwrap_or(Path::new("/")).to_path_buf();
        if let Some(root) = dir.ancestors().find(|d| d.join(MANIFEST).is_file()) {
            let opened = self.open_workspace(root)?;
            return match find(&opened.workspace, id) {
                Some(_) => Ok(id),
                None => Err(EngineError::NotFound(id)),
            };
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

    fn set_state(&self, dir: &Path, opened: &Opened) {
        let root = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
        *self.state.write().unwrap_or_else(PoisonError::into_inner) = Some(State {
            root,
            workspace: opened.workspace.clone(),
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

fn io_error(path: &Path, source: io::Error) -> EngineError {
    let path = path.to_path_buf();
    EngineError::Workspace(if source.kind() == io::ErrorKind::NotFound {
        WorkspaceError::NotFound { path }
    } else {
        WorkspaceError::Io { path, source }
    })
}
