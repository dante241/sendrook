//! Errors of `sendrook-mcp` and their codes.

use std::collections::BTreeMap;

use sendrook_http::HttpError;

/// Failure of an MCP operation; `code()` is the stable identifier and `args()` the
/// values its localized message interpolates.
#[derive(Debug, thiserror::Error)]
pub enum McpError {
    #[error(transparent)]
    Http(#[from] HttpError),
    #[error("cannot start {program}: {reason}")]
    SpawnFailed { program: String, reason: String },
    #[error("the server exited ({code:?})")]
    ServerExited { code: Option<i32>, stderr: String },
    #[error("the server answered HTTP {status}")]
    HttpStatus { status: u16 },
    #[error("JSON-RPC error {code}: {message}")]
    RpcError { code: i64, message: String },
    #[error("arguments are not valid JSON at {line}:{column}")]
    ArgumentsInvalid { line: u32, column: u32 },
    #[error("no answer to {method} in time")]
    Timeout { method: String },
    #[error("unsupported protocol version {version}")]
    VersionUnsupported { version: String },
    #[error("no tool, resource or prompt is selected")]
    CallMissing,
    #[error("message of {bytes} bytes is above the limit of {max}")]
    MessageTooLarge { bytes: u64, max: u64 },
}

impl McpError {
    /// The stable identifier of the error.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Http(e) => e.code(),
            Self::SpawnFailed { .. } => "mcp.spawn_failed",
            Self::ServerExited { .. } => "mcp.server_exited",
            Self::HttpStatus { .. } => "mcp.http_status",
            Self::RpcError { .. } => "mcp.rpc_error",
            Self::ArgumentsInvalid { .. } => "mcp.arguments_invalid",
            Self::Timeout { .. } => "mcp.timeout",
            Self::VersionUnsupported { .. } => "mcp.version_unsupported",
            Self::CallMissing => "mcp.call_missing",
            Self::MessageTooLarge { .. } => "mcp.message_too_large",
        }
    }

    /// Values the localized message interpolates; an unknown exit code is empty.
    pub fn args(&self) -> BTreeMap<String, String> {
        let pairs: Vec<(&str, String)> = match self {
            Self::Http(e) => return e.args(),
            Self::SpawnFailed { program, reason } => {
                vec![("program", program.clone()), ("reason", reason.clone())]
            }
            Self::ServerExited { code, stderr } => vec![
                ("code", code.map(|c| c.to_string()).unwrap_or_default()),
                ("stderr", stderr.clone()),
            ],
            Self::HttpStatus { status } => vec![("status", status.to_string())],
            Self::RpcError { code, message } => {
                vec![("code", code.to_string()), ("message", message.clone())]
            }
            Self::ArgumentsInvalid { line, column } => {
                vec![("line", line.to_string()), ("column", column.to_string())]
            }
            Self::Timeout { method } => vec![("method", method.clone())],
            Self::VersionUnsupported { version } => vec![("version", version.clone())],
            Self::CallMissing => vec![],
            Self::MessageTooLarge { bytes, max } => {
                vec![("bytes", bytes.to_string()), ("max", max.to_string())]
            }
        };
        pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
    }
}
