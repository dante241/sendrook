//! Errors of `sendrook-grpc` and their codes.

use std::collections::BTreeMap;

use sendrook_http::HttpError;

/// Failure of a gRPC operation; `code()` is the stable identifier and `args()` the
/// values its localized message interpolates.
#[derive(Debug, thiserror::Error)]
pub enum GrpcError {
    /// Connection failures, including `grpc.h2_required`.
    #[error(transparent)]
    Http(#[from] HttpError),
    #[error("server reflection is unavailable ({status})")]
    ReflectionUnavailable { status: String },
    #[error("{file}: .proto file not found")]
    ProtoNotFound { file: String },
    #[error("{file}:{line}:{column}: {message}")]
    ProtoInvalid {
        file: String,
        line: u32,
        column: u32,
        message: String,
    },
    #[error("method {method} not found")]
    MethodNotFound { method: String },
    #[error("invalid message at {line}:{column}: {message}")]
    MessageInvalid {
        line: u32,
        column: u32,
        message: String,
    },
    #[error("invalid metadata {name}")]
    MetadataInvalid { name: String },
    #[error("message of {bytes} bytes is above the limit of {max}")]
    MessageTooLarge { bytes: u64, max: u64 },
    #[error("unsupported compression {encoding}")]
    CompressionUnsupported { encoding: String },
    /// A `.proto` file outside the workspace, reached through an import.
    #[error("{} is outside the workspace", path.display())]
    PathOutside { path: std::path::PathBuf },
}

impl GrpcError {
    /// The stable identifier of the error.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Http(e) => e.code(),
            Self::ReflectionUnavailable { .. } => "grpc.reflection_unavailable",
            Self::ProtoNotFound { .. } => "grpc.proto_not_found",
            Self::ProtoInvalid { .. } => "grpc.proto_invalid",
            Self::MethodNotFound { .. } => "grpc.method_not_found",
            Self::MessageInvalid { .. } => "grpc.message_invalid",
            Self::MetadataInvalid { .. } => "grpc.metadata_invalid",
            Self::MessageTooLarge { .. } => "grpc.message_too_large",
            Self::CompressionUnsupported { .. } => "grpc.compression_unsupported",
            Self::PathOutside { .. } => "workspace.path_outside",
        }
    }

    /// Values the localized message interpolates.
    pub fn args(&self) -> BTreeMap<String, String> {
        let pairs: Vec<(&str, String)> = match self {
            Self::Http(e) => return e.args(),
            Self::ReflectionUnavailable { status } => vec![("status", status.clone())],
            Self::ProtoNotFound { file } => vec![("file", file.clone())],
            Self::ProtoInvalid {
                file,
                line,
                column,
                message,
            } => vec![
                ("file", file.clone()),
                ("line", line.to_string()),
                ("column", column.to_string()),
                ("message", message.clone()),
            ],
            Self::MethodNotFound { method } => vec![("method", method.clone())],
            Self::MessageInvalid {
                line,
                column,
                message,
            } => vec![
                ("line", line.to_string()),
                ("column", column.to_string()),
                ("message", message.clone()),
            ],
            Self::MetadataInvalid { name } => vec![("name", name.clone())],
            Self::MessageTooLarge { bytes, max } => {
                vec![("bytes", bytes.to_string()), ("max", max.to_string())]
            }
            Self::CompressionUnsupported { encoding } => vec![("encoding", encoding.clone())],
            Self::PathOutside { path } => vec![("path", path.display().to_string())],
        };
        pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
    }
}
