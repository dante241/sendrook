//! Request templates and snippets stored in a workspace's `templates/` folder.

use serde::{Deserialize, Serialize};

use crate::{Diagnostic, KeyValue, Request, RequestKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum TemplateKind {
    Request,
    Snippet,
}

/// A snippet file: headers and/or a body text inserted into a request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct SnippetDef {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub headers: Vec<KeyValue>,
    /// Text inserted at the body editor's cursor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
}

/// A template as listed; `path` is relative to the workspace root (`templates/…`).
/// `method`, `url` and `request_kind` are set for request templates only;
/// `headers` counts header rows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct TemplateInfo {
    pub path: String,
    pub name: String,
    pub kind: TemplateKind,
    pub method: Option<String>,
    pub url: Option<String>,
    pub request_kind: Option<RequestKind>,
    pub headers: u32,
    pub has_body: bool,
    pub description: Option<String>,
}

/// The templates of the workspace named `workspace`, sorted by name then path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct TemplateList {
    pub workspace: Option<String>,
    pub items: Vec<TemplateInfo>,
    pub warnings: Vec<Diagnostic>,
}

/// What a template file holds.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TemplateContent {
    Request { request: Request },
    Snippet { snippet: SnippetDef },
}

/// A template just written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct TemplateSaved {
    pub info: TemplateInfo,
    pub warnings: Vec<Diagnostic>,
}

/// Template files that changed (written, renamed or removed).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct TemplatesChanged {
    pub paths: Vec<String>,
}

#[cfg(test)]
mod tests;
