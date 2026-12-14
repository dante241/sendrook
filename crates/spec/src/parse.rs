//! Spec text → JSON value + OpenAPI dialect.

use sendrook_import::ImportError;
use sendrook_import::openapi::decode;
use serde_json::Value;

use crate::SpecError;
use crate::schema::Dialect;

/// `text` (YAML or JSON) as an OpenAPI 3.0/3.1 document.
pub fn parse(text: &str) -> Result<(Value, Dialect), SpecError> {
    let root = decode(text.as_bytes()).map_err(|e| match e {
        ImportError::Json { line, column } | ImportError::Yaml { line, column } => {
            SpecError::Syntax {
                line: position(line),
                column: position(column),
            }
        }
        _ => SpecError::NotOpenapi,
    })?;
    let doc = root.as_object().ok_or(SpecError::NotOpenapi)?;
    if let Some(version) = doc.get("swagger") {
        return Err(SpecError::VersionUnsupported {
            version: version_text(version),
        });
    }
    let version = version_text(doc.get("openapi").ok_or(SpecError::NotOpenapi)?);
    let dialect = if version.starts_with("3.0.") {
        Dialect::V30
    } else if version.starts_with("3.1.") {
        Dialect::V31
    } else {
        return Err(SpecError::VersionUnsupported { version });
    };
    Ok((root, dialect))
}

/// A 1-based parser position; `0` (no position) becomes `1`.
fn position(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX).max(1)
}

fn version_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests;
