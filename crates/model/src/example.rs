//! Saved response examples (`*.example.yaml` next to their request).

use serde::{Deserialize, Serialize};

use crate::{BodyInfo, Extra, HttpVersion, Id};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Example {
    pub id: Id,
    pub request_id: Id,
    pub name: String,
    pub response: ExampleResponse,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ExampleResponse {
    pub status: u16,
    pub reason: String,
    pub version: HttpVersion,
    pub headers: Vec<(String, String)>,
    pub body: ExampleBody,
    #[serde(flatten)]
    pub extra: Extra,
}

/// `path` is relative to the workspace root.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ExampleBody {
    File { path: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ExampleSummary {
    pub id: Id,
    pub request_id: Id,
    pub name: String,
    pub status: u16,
    pub body: BodyInfo,
}

/// `stripped_headers`: sensitive response headers left out of the saved example.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ExampleSaved {
    pub summary: ExampleSummary,
    pub stripped_headers: Vec<String>,
}
