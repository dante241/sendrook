//! OpenAPI spec design without IO: parse, lint against the official schemas and
//! Spectral-style rules, docs preview, and three-way sync with a collection.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

pub mod doc;
pub mod hash;
pub mod link;
pub mod lint;
pub mod map;
pub mod mock;
pub mod parse;
pub mod schema;
pub mod sync;

#[cfg(feature = "fixture")]
pub mod fixture;
#[cfg(test)]
mod perf;

pub use doc::doc;
pub use lint::lint;
pub use parse::parse;

use std::collections::BTreeMap;

/// Why a spec cannot be used; `code()` is the stable translation key, `args()` its values.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum SpecError {
    /// `line`/`column` are 1-based.
    #[error("syntax error at line {line}, column {column}")]
    Syntax { line: u32, column: u32 },
    #[error("not an OpenAPI document")]
    NotOpenapi,
    #[error("OpenAPI version {version} is not supported")]
    VersionUnsupported { version: String },
    #[error("unknown sync item {key}")]
    UnknownItem { key: String },
    #[error("nothing is selected to sync")]
    NothingSelected,
}

impl SpecError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Syntax { .. } => "spec.syntax",
            Self::NotOpenapi => "spec.not_openapi",
            Self::VersionUnsupported { .. } => "spec.version_unsupported",
            Self::UnknownItem { .. } => "spec.sync_unknown_item",
            Self::NothingSelected => "spec.nothing_selected",
        }
    }

    pub fn args(&self) -> BTreeMap<String, String> {
        let pairs: Vec<(&str, String)> = match self {
            Self::Syntax { line, column } => {
                vec![("line", line.to_string()), ("column", column.to_string())]
            }
            Self::VersionUnsupported { version } => vec![("version", version.clone())],
            Self::UnknownItem { key } => vec![("key", key.clone())],
            Self::NotOpenapi | Self::NothingSelected => vec![],
        };
        pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
    }
}
