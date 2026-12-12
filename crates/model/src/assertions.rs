//! No-code assertions: rows of a request checked against its response.

use serde::{Deserialize, Serialize};

use crate::{Extra, is_true, yes};

/// One row of a request's assertion table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Assertion {
    pub target: AssertTarget,
    pub op: AssertOp,
    pub expected: String,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub enabled: bool,
    #[serde(flatten)]
    pub extra: Extra,
}

/// What part of the response a row checks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AssertTarget {
    Status,
    Header {
        name: String,
    },
    ResponseTime,
    JsonPath {
        path: String,
    },
    /// JSON Schema file, relative to the workspace root.
    Schema {
        path: String,
    },
    /// OpenAPI document, relative to the workspace root.
    #[serde(rename = "openapi")]
    OpenApi {
        path: String,
    },
}

/// Comparison of a row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum AssertOp {
    Eq,
    Ne,
    Gt,
    Lt,
    Contains,
    Matches,
}

impl AssertOp {
    /// The operator as written in a test name: `==`, `!=`, `>`, `<`, `contains`, `matches`.
    pub fn symbol(&self) -> &'static str {
        match self {
            Self::Eq => "==",
            Self::Ne => "!=",
            Self::Gt => ">",
            Self::Lt => "<",
            Self::Contains => "contains",
            Self::Matches => "matches",
        }
    }
}
