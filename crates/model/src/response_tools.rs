//! Response filter (JSONPath / jq) and line diff views.

use serde::{Deserialize, Serialize};

use crate::Id;

/// Where a shown response came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ResponseSource {
    Live,
    Example {
        example_id: Id,
    },
    /// A stored history entry; `truncated` = its body was cut when recorded.
    History {
        history_id: Id,
        truncated: bool,
    },
}

/// A response body a filter or diff reads from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ResponseRef {
    Snapshot { id: Id },
    Example { id: Id },
    History { id: Id },
}

/// What a diff compares: the bodies, or the header lines (`name: value`, masked).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum DiffPart {
    #[default]
    Body,
    Headers,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum FilterLanguage {
    JsonPath,
    Jq,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct FilterSpec {
    pub language: FilterLanguage,
    pub expression: String,
}

/// A filter result document, read in pages by `id`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct TransformView {
    pub id: Id,
    pub total_lines: u64,
    pub bytes: u64,
    /// Response diffs (of either part): how many header names were added, removed or
    /// changed; `None` for a filter document.
    #[serde(default)]
    pub changed_headers: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum DiffKind {
    Equal,
    Insert,
    Delete,
}

/// One diff line; line numbers are 1-based, `newline` = the source line ended with one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct DiffRow {
    pub kind: DiffKind,
    pub old_line: Option<u64>,
    pub new_line: Option<u64>,
    pub text: String,
    pub newline: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct DiffPage {
    pub start: u64,
    pub rows: Vec<DiffRow>,
    pub total_rows: u64,
}
