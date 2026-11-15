use std::collections::BTreeMap;
use std::io;
use std::path::PathBuf;

use sendrook_http::HttpError;
use sendrook_import::{FormatError, ImportError};
use sendrook_model::Id;
use sendrook_workspace::WorkspaceError;

/// Failure of an engine call; `code()` is the stable identifier and `args()` the
/// values its localized message interpolates. Wrapped errors keep their own codes.
#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error(transparent)]
    Http(#[from] HttpError),
    #[error(transparent)]
    Workspace(#[from] WorkspaceError),
    #[error(transparent)]
    Import(#[from] ImportError),
    #[error(transparent)]
    Format(#[from] FormatError),
    #[error("item {0} not found")]
    NotFound(Id),
    #[error("no workspace or request file is open")]
    NoWorkspace,
    #[error("blocking call inside an async runtime; await the async variant instead")]
    BlockingInAsync,
    #[error("cannot start the async runtime: {0}")]
    Runtime(io::Error),
    #[error("internal error: {0}")]
    Internal(String),
    #[error("{} is outside the workspace", path.display())]
    PathOutside { path: PathBuf },
    #[error("the workspace is read-only")]
    ReadOnly,
    #[error("cannot move an item there")]
    InvalidMove,
    #[error("the deleted items can no longer be restored")]
    UndoExpired,
    #[error("no response for this tab")]
    NoResponse,
    #[error("invalid regular expression: {reason}")]
    BadRegex { reason: String },
    #[error("{}:{line}:{column}: invalid settings file", path.display())]
    SettingsParse {
        path: PathBuf,
        line: usize,
        column: usize,
    },
    #[error("invalid tab id {tab:?}")]
    InvalidTab { tab: String },
    /// Placeholder for operations whose body is not written yet; never in `ERROR_CODES`.
    #[error("not implemented")]
    Unimplemented,
}

/// Every code `EngineError::code` can return (excluding the placeholder).
pub const ERROR_CODES: &[&str] = &[
    "http.invalid_url",
    "http.invalid_request",
    "http.read_file",
    "http.dns",
    "http.connect",
    "http.tls",
    "http.timeout",
    "http.io",
    "http.protocol",
    "http.too_many_redirects",
    "http.proxy",
    "http.body",
    "workspace.parse",
    "workspace.io",
    "workspace.format_too_new",
    "workspace.not_found",
    "workspace.serialize",
    "workspace.path_outside",
    "workspace.read_only",
    "import.curl_not_curl",
    "import.curl_syntax",
    "import.curl_missing_url",
    "format.json_invalid",
    "format.xml_invalid",
    "engine.not_found",
    "engine.no_workspace",
    "engine.blocking_in_async",
    "engine.runtime",
    "engine.internal",
    "engine.invalid_move",
    "engine.undo_expired",
    "engine.no_response",
    "engine.bad_regex",
    "engine.settings_parse",
    "engine.invalid_tab",
];

/// Every `Diagnostic` code (warnings) produced by the model, workspace, import and engine.
pub const WARNING_CODES: &[&str] = &[
    "workspace.format_too_new",
    "workspace.order_missing_file",
    "workspace.duplicate_id",
    "import.curl_unsupported_option",
    "request.path_param_empty",
];

impl EngineError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Http(e) => e.code(),
            Self::Workspace(e) => e.code(),
            Self::Import(e) => e.code(),
            Self::Format(e) => e.code(),
            Self::NotFound(_) => "engine.not_found",
            Self::NoWorkspace => "engine.no_workspace",
            Self::BlockingInAsync => "engine.blocking_in_async",
            Self::Runtime(_) => "engine.runtime",
            Self::Internal(_) => "engine.internal",
            Self::PathOutside { .. } => "workspace.path_outside",
            Self::ReadOnly => "workspace.read_only",
            Self::InvalidMove => "engine.invalid_move",
            Self::UndoExpired => "engine.undo_expired",
            Self::NoResponse => "engine.no_response",
            Self::BadRegex { .. } => "engine.bad_regex",
            Self::SettingsParse { .. } => "engine.settings_parse",
            Self::InvalidTab { .. } => "engine.invalid_tab",
            Self::Unimplemented => "engine.unimplemented",
        }
    }

    /// Values the localized message interpolates.
    pub fn args(&self) -> BTreeMap<String, String> {
        let pairs: Vec<(&str, String)> = match self {
            Self::Http(e) => return e.args(),
            Self::Workspace(e) => return e.args(),
            Self::Import(e) => return e.args(),
            Self::Format(e) => return e.args(),
            Self::NotFound(id) => vec![("id", id.to_string())],
            Self::Runtime(e) => vec![("message", e.to_string())],
            Self::Internal(message) => vec![("message", message.clone())],
            Self::PathOutside { path } => vec![("path", path.display().to_string())],
            Self::BadRegex { reason } => vec![("reason", reason.clone())],
            Self::SettingsParse { path, line, column } => vec![
                ("path", path.display().to_string()),
                ("line", line.to_string()),
                ("column", column.to_string()),
            ],
            Self::InvalidTab { tab } => vec![("tab", tab.clone())],
            Self::NoWorkspace
            | Self::BlockingInAsync
            | Self::ReadOnly
            | Self::InvalidMove
            | Self::UndoExpired
            | Self::NoResponse
            | Self::Unimplemented => vec![],
        };
        pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
    }
}
