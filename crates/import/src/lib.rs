//! Sendrook import/export of foreign request formats (pure, no IO).
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::fmt;

use sendrook_model::{Collection, Diagnostic, Environment, Example, SecretScope, Variable};
use serde::Serialize;

pub use sendrook_model::ImportFormat;

pub mod bruno;
pub mod curl;
mod detect;
pub mod export;
pub mod format;
pub mod har;
pub mod insomnia;
pub mod openapi;
pub mod postman;
pub mod swagger2;
mod value;

pub use detect::detect;

/// Everything one foreign file holds, ready to be written into a workspace.
#[derive(Debug, Default, Clone, PartialEq, Serialize)]
pub struct Imported {
    pub collections: Vec<Collection>,
    pub environments: Vec<Environment>,
    pub globals: Vec<Variable>,
    pub examples: Vec<ImportedExample>,
    pub secrets: Vec<ImportedSecret>,
    pub warnings: Vec<Diagnostic>,
}

/// A saved response example with its body bytes.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ImportedExample {
    pub example: Example,
    pub body: Vec<u8>,
}

/// A secret value bound for the secret store; `Debug` prints `***`.
#[derive(Clone, PartialEq, Serialize)]
pub struct ImportedSecret {
    pub scope: SecretScope,
    pub key: String,
    pub value: String,
}

impl fmt::Debug for ImportedSecret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ImportedSecret")
            .field("scope", &self.scope)
            .field("key", &self.key)
            .field("value", &"***")
            .finish()
    }
}

/// An `import.file_outside_workspace` warning when the referenced file `path` escapes
/// the workspace (absolute, drive-letter or `..` path); workspace-relative paths give none.
pub(crate) fn file_outside_workspace(path: &str, location: &str) -> Option<Diagnostic> {
    let bytes = path.as_bytes();
    let absolute = path.starts_with(['/', '\\'])
        || (bytes.len() > 1 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':');
    (absolute || path.split(['/', '\\']).any(|c| c == "..")).then(|| {
        Diagnostic::new(
            "import.file_outside_workspace",
            format!("{location}: file {path} is outside the workspace"),
        )
        .arg("location", location)
        .arg("path", path)
    })
}

/// `bytes` read as `format`.
pub fn parse(format: ImportFormat, bytes: &[u8]) -> Result<Imported, ImportError> {
    parse_file(format, bytes, "")
}

/// `bytes` of the file `file_name` read as `format`; only HAR uses the name (its
/// stem names the collection).
pub fn parse_file(
    format: ImportFormat,
    bytes: &[u8],
    file_name: &str,
) -> Result<Imported, ImportError> {
    match format {
        ImportFormat::PostmanCollection => postman::parse(bytes),
        ImportFormat::PostmanEnvironment | ImportFormat::PostmanGlobals => {
            postman::parse_environment(bytes)
        }
        ImportFormat::Insomnia4 | ImportFormat::Insomnia5 => insomnia::parse(bytes),
        ImportFormat::OpenApi3 => openapi::parse(bytes),
        ImportFormat::Curl => {
            let (collection, warnings) = curl::parse(&String::from_utf8_lossy(bytes))?;
            Ok(Imported {
                collections: vec![collection],
                warnings,
                ..Imported::default()
            })
        }
        ImportFormat::Bruno => bruno::parse(bytes),
        ImportFormat::Har => har::parse(bytes, har_name(file_name)),
        ImportFormat::Swagger2 => swagger2::parse(bytes),
        // Only an importer plugin reads it, through the engine.
        ImportFormat::Plugin => Err(ImportError::UnknownFormat),
    }
}

/// The stem of `file_name` (after the last `/` or `\`), or `HAR` when empty.
fn har_name(file_name: &str) -> &str {
    let base = file_name.rsplit(['/', '\\']).next().unwrap_or_default();
    let stem = base.rsplit_once('.').map_or(base, |(stem, _)| stem);
    if stem.is_empty() { "HAR" } else { stem }
}

/// Input that cannot be imported; `code()` is the stable `import.<kind>` identifier.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ImportError {
    #[error("not a curl command")]
    NotCurl,
    /// `position` is the byte offset of the problem in the input.
    #[error("curl syntax error at {position}")]
    Syntax { position: usize },
    #[error("curl command has no URL")]
    MissingUrl,
    #[error("unknown import format")]
    UnknownFormat,
    #[error("nothing to import")]
    Empty,
    /// `line`/`column` are 1-based.
    #[error("invalid JSON at {line}:{column}")]
    Json { line: usize, column: usize },
    /// `line`/`column` are 1-based; 0 when the parser reported no position.
    #[error("invalid YAML at {line}:{column}")]
    Yaml { line: usize, column: usize },
    #[error("unsupported {format} version {version}")]
    UnsupportedVersion { format: String, version: String },
    /// `location` is the path of the offending value, e.g. `item`.
    #[error("invalid import at {location}: {reason}")]
    Invalid { location: String, reason: String },
    /// `file` is the path inside a Bruno folder (empty for a single file); `line`
    /// is 1-based.
    #[error("invalid .bru syntax in {file} at line {line}")]
    Bru { file: String, line: u32 },
}

impl ImportError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::NotCurl => "import.curl_not_curl",
            Self::Syntax { .. } => "import.curl_syntax",
            Self::MissingUrl => "import.curl_missing_url",
            Self::UnknownFormat => "import.unknown_format",
            Self::Empty => "import.empty",
            Self::Json { .. } => "import.json",
            Self::Yaml { .. } => "import.yaml",
            Self::UnsupportedVersion { .. } => "import.unsupported_version",
            Self::Invalid { .. } => "import.invalid",
            Self::Bru { .. } => "import.bru_syntax",
        }
    }

    /// Values the localized message interpolates.
    pub fn args(&self) -> BTreeMap<String, String> {
        match self {
            Self::Syntax { position } => {
                BTreeMap::from([("position".into(), position.to_string())])
            }
            Self::Json { line, column } | Self::Yaml { line, column } => BTreeMap::from([
                ("line".into(), line.to_string()),
                ("column".into(), column.to_string()),
            ]),
            Self::UnsupportedVersion { format, version } => BTreeMap::from([
                ("format".into(), format.clone()),
                ("version".into(), version.clone()),
            ]),
            Self::Invalid { location, reason } => BTreeMap::from([
                ("location".into(), location.clone()),
                ("reason".into(), reason.clone()),
            ]),
            Self::Bru { file, line } => BTreeMap::from([
                ("file".into(), file.clone()),
                ("line".into(), line.to_string()),
            ]),
            Self::NotCurl | Self::MissingUrl | Self::UnknownFormat | Self::Empty => BTreeMap::new(),
        }
    }
}

/// Text that cannot be pretty-printed; `line`/`column` are 1-based.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FormatError {
    #[error("invalid JSON at {line}:{column}")]
    JsonInvalid { line: u32, column: u32 },
    #[error("invalid XML at {line}:{column}")]
    XmlInvalid { line: u32, column: u32 },
}

impl FormatError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::JsonInvalid { .. } => "format.json_invalid",
            Self::XmlInvalid { .. } => "format.xml_invalid",
        }
    }

    /// Values the localized message interpolates.
    pub fn args(&self) -> BTreeMap<String, String> {
        match self {
            Self::JsonInvalid { line, column } | Self::XmlInvalid { line, column } => {
                BTreeMap::from([
                    ("line".into(), line.to_string()),
                    ("column".into(), column.to_string()),
                ])
            }
        }
    }
}

/// The kind of an imported request: GraphQL when its body is, HTTP otherwise.
pub(crate) fn kind_of(body: &sendrook_model::Body) -> sendrook_model::RequestKind {
    match body {
        sendrook_model::Body::Graphql { .. } => sendrook_model::RequestKind::Graphql,
        _ => sendrook_model::RequestKind::Http,
    }
}
