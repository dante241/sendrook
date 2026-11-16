//! Markdown descriptions and collection docs pages.

use serde::{Deserialize, Serialize};

use crate::{ExampleSummary, Id, NodeKind};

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
    pub examples: Vec<ExampleSummary>,
}

/// `next`: offset of the following page, `None` on the last one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct DocsPage {
    pub collection_id: Id,
    pub entries: Vec<DocsEntry>,
    pub next: Option<u64>,
}
