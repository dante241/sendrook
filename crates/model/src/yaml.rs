use serde::Serialize;
use serde::de::DeserializeOwned;

#[derive(Debug, thiserror::Error)]
pub enum ModelError {
    /// `line`/`column` are 1-based; 0 when the parser reported no position.
    #[error("YAML error at {line}:{column}: {message}")]
    Yaml {
        line: u64,
        column: u64,
        message: String,
    },
    #[error("cannot serialize to YAML: {0}")]
    Serialize(String),
}

impl ModelError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Yaml { .. } => "model.yaml",
            Self::Serialize(_) => "model.serialize",
        }
    }
}

/// Deterministic YAML: LF only, trailing `\n`, `|` blocks for multi-line strings.
pub fn to_yaml<T: Serialize>(v: &T) -> Result<String, ModelError> {
    let mut s = serde_saphyr::to_string(v).map_err(|e| ModelError::Serialize(e.to_string()))?;
    if !s.ends_with('\n') {
        s.push('\n');
    }
    Ok(s)
}

pub fn from_yaml<T: DeserializeOwned>(s: &str) -> Result<T, ModelError> {
    let opts = serde_saphyr::options! { strict_booleans: true, with_snippet: false };
    serde_saphyr::from_str_with_options(s, opts).map_err(|e| {
        let (line, column) = e.location().map_or((0, 0), |l| (l.line(), l.column()));
        ModelError::Yaml {
            line,
            column,
            message: e.to_string(),
        }
    })
}
