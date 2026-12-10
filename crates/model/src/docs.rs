//! Markdown descriptions and collection docs pages.

use serde::{Deserialize, Serialize};

use crate::{Id, NodeKind};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct DescriptionView {
    pub id: Id,
    pub description: String,
}

/// One node of a collection in tree order; `method`/`url` for requests only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct DocsEntry {
    pub id: Id,
    pub parent: Option<Id>,
    pub kind: NodeKind,
    pub name: String,
    pub description: String,
    pub method: Option<String>,
    pub url: Option<String>,
    pub examples: Vec<DocsExample>,
}

/// A saved example as the docs show it: `reason` of its status line, `preview` the start
/// of a text body (empty for another body), `file` its YAML file relative to the
/// workspace root, `saved_unix_ms` when its body file was last written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct DocsExample {
    pub id: Id,
    pub request_id: Id,
    pub name: String,
    pub status: u16,
    pub reason: String,
    pub preview: String,
    pub file: String,
    pub saved_unix_ms: Option<u64>,
}

/// `next`: offset of the following page, `None` on the last one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct DocsPage {
    pub collection_id: Id,
    pub entries: Vec<DocsEntry>,
    pub next: Option<u64>,
}
