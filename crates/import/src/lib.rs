//! Sendrook import/export of foreign request formats (pure, no IO).
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;

pub mod curl;
pub mod format;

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
}

impl ImportError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::NotCurl => "import.curl_not_curl",
            Self::Syntax { .. } => "import.curl_syntax",
            Self::MissingUrl => "import.curl_missing_url",
        }
    }

    /// Values the localized message interpolates.
    pub fn args(&self) -> BTreeMap<String, String> {
        match self {
            Self::Syntax { position } => {
                BTreeMap::from([("position".into(), position.to_string())])
            }
            Self::NotCurl | Self::MissingUrl => BTreeMap::new(),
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
