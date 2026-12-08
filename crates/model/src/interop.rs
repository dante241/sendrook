//! Import/export DTOs crossing the IPC boundary (formats, previews, snippets).

use serde::{Deserialize, Serialize};

use crate::{Diagnostic, Id, WorkspaceTree};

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
