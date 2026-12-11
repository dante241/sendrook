//! Import/export DTOs crossing the IPC boundary (formats, previews, snippets).

use serde::{Deserialize, Serialize};

use crate::{Diagnostic, ErrorInfo, Id, WorkspaceTree};

/// A foreign file format `sendrook-import` reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum ImportFormat {
    PostmanCollection,
    PostmanEnvironment,
    PostmanGlobals,
    Insomnia4,
    Insomnia5,
    OpenApi3,
    Curl,
    Bruno,
    Har,
    Swagger2,
}

/// What one importable item of a source becomes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum ImportItemKind {
    Collection,
    Environment,
    Globals,
}

/// One collection, environment or globals set a source would create; `key` is
/// opaque, unique in its batch, and only sent back to pick the item.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ImportItem {
    pub key: String,
    pub kind: ImportItemKind,
    pub name: String,
    pub rename: Option<String>,
    pub folders: u32,
    pub requests: u32,
    pub variables: u32,
    pub included_default: bool,
}

/// One input of an import batch: exactly one of `format` and `error` is set.
/// `files` counts `.bru` files for a Bruno folder, 1 for a file, 0 for pasted text;
/// `scripts` counts the script and test blocks kept.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ImportSource {
    pub path: String,
    pub name: String,
    pub files: u32,
    pub format: Option<ImportFormat>,
    pub error: Option<ErrorInfo>,
    pub items: Vec<ImportItem>,
    pub examples: u32,
    pub scripts: u32,
    pub secrets: u32,
    pub warnings: Vec<Diagnostic>,
}

/// What committing a parsed batch would create; `id` names the pending batch,
/// `inputs` counts the paths given (1 for text), `warnings` are batch-level and
/// carry a `file` argument.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ImportBatch {
    pub id: Id,
    pub inputs: u32,
    pub sources: Vec<ImportSource>,
    pub secret_names: Vec<String>,
    pub warnings: Vec<Diagnostic>,
}

/// What committing a parsed import would create; `id` names the pending preview.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ImportPreview {
    pub id: Id,
    pub format: ImportFormat,
    pub collections: u32,
    pub folders: u32,
    pub requests: u32,
    pub environments: u32,
    pub globals: u32,
    pub examples: u32,
    pub secrets: u32,
    pub warnings: Vec<Diagnostic>,
}

/// The outcome of committing an import.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ImportReport {
    pub created: Vec<Id>,
    pub environments: Vec<Id>,
    pub tree: WorkspaceTree,
    pub warnings: Vec<Diagnostic>,
}

/// A language a request can be exported to as a code snippet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "kebab-case")]
pub enum SnippetLang {
    Curl,
    Httpie,
    Wget,
    RustReqwest,
    JsFetch,
    PythonRequests,
    GoNethttp,
    Php,
    Java,
    Csharp,
    Swift,
    Kotlin,
}

impl SnippetLang {
    pub const ALL: [SnippetLang; 12] = [
        Self::Curl,
        Self::Httpie,
        Self::Wget,
        Self::RustReqwest,
        Self::JsFetch,
        Self::PythonRequests,
        Self::GoNethttp,
        Self::Php,
        Self::Java,
        Self::Csharp,
        Self::Swift,
        Self::Kotlin,
    ];

    /// The stable id, same as the serde name.
    pub fn id(self) -> &'static str {
        match self {
            Self::Curl => "curl",
            Self::Httpie => "httpie",
            Self::Wget => "wget",
            Self::RustReqwest => "rust-reqwest",
            Self::JsFetch => "js-fetch",
            Self::PythonRequests => "python-requests",
            Self::GoNethttp => "go-nethttp",
            Self::Php => "php",
            Self::Java => "java",
            Self::Csharp => "csharp",
            Self::Swift => "swift",
            Self::Kotlin => "kotlin",
        }
    }
}

/// A request rendered as code in one language.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Snippet {
    pub text: String,
    pub warnings: Vec<Diagnostic>,
}

/// A foreign file format a collection can be exported to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum ExportFormat {
    Postman,
    Har,
    Openapi3,
}

/// A collection rendered in a foreign format.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Exported {
    pub text: String,
    pub warnings: Vec<Diagnostic>,
}

/// An export written to disk.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ExportSaved {
    pub path: String,
    pub bytes: u64,
    pub warnings: Vec<Diagnostic>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snippet_lang_id_matches_serde_name() {
        for lang in SnippetLang::ALL {
            let json = serde_json::to_string(&lang).unwrap_or_default();
            assert_eq!(json, format!("\"{}\"", lang.id()));
        }
    }
}
