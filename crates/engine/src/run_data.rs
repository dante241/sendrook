//! Data files of a collection run (CSV or JSON rows of variables).

use std::collections::BTreeSet;
use std::path::Path;

use sendrook_model::{RunData, Variables};
use serde_json::{Map, Value};

use crate::EngineError;

const UTF8_BOM: &[u8] = b"\xEF\xBB\xBF";

/// Reads the rows of the data file `path`, chosen by its extension (`.csv` or `.json`).
pub fn load_run_data(path: &Path) -> Result<RunData, EngineError> {
    let shown = path.display().to_string();
    let extension = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if extension != "csv" && extension != "json" {
        return Err(EngineError::RunDataUnsupported {
            path: shown,
            extension,
        });
    }
    let bytes = std::fs::read(path).map_err(|e| EngineError::RunDataIo {
        path: shown.clone(),
        message: e.to_string(),
    })?;
    let rows = if extension == "csv" {
        csv_rows(&bytes)
    } else {
        json_rows(&bytes)
    }
    .map_err(|(line, column, message)| EngineError::RunDataInvalid {
        path: shown.clone(),
        line,
        column,
        message,
    })?;
    if rows.is_empty() {
        return Err(EngineError::RunDataEmpty { path: shown });
    }
    let name = path
        .file_name()
        .map_or_else(|| shown.clone(), |n| n.to_string_lossy().into_owned());
    Ok(RunData { name, rows })
}

/// A parse failure: line and optional column (both from 1) and a message.
type Invalid = (u32, Option<u32>, String);

fn to_u32(n: impl TryInto<u32>) -> u32 {
    n.try_into().unwrap_or(u32::MAX)
}

fn csv_rows(bytes: &[u8]) -> Result<Vec<Variables>, Invalid> {
    let bytes = bytes.strip_prefix(UTF8_BOM).unwrap_or(bytes);
    let mut reader = csv::ReaderBuilder::new().from_reader(bytes);
    let headers = reader.headers().map_err(csv_invalid)?.clone();
    let mut seen = BTreeSet::new();
    for (index, name) in headers.iter().enumerate() {
        if name.is_empty() {
            return Err((1, None, format!("column {} has no name", index + 1)));
        }
        if !seen.insert(name) {
            return Err((1, None, format!("column name {name} is repeated")));
        }
    }
    reader
        .records()
        .map(|record| {
            let record = record.map_err(csv_invalid)?;
            Ok(headers
                .iter()
                .zip(record.iter())
                .map(|(k, v)| (k.to_owned(), v.to_owned()))
                .collect())
        })
        .collect()
}

fn csv_invalid(error: csv::Error) -> Invalid {
    let (pos, message) = match error.kind() {
        csv::ErrorKind::UnequalLengths {
            pos,
            expected_len,
            len,
        } => (
            pos.as_ref(),
            format!("expected {expected_len} fields, found {len}"),
        ),
        csv::ErrorKind::Utf8 { pos, err } => (pos.as_ref(), format!("not valid UTF-8: {err}")),
        _ => (None, error.to_string()),
    };
    (pos.map_or(1, |p| to_u32(p.line())), None, message)
}

fn json_rows(bytes: &[u8]) -> Result<Vec<Variables>, Invalid> {
    let objects = serde_json::from_slice::<Vec<Map<String, Value>>>(bytes).map_err(|e| {
        let text = e.to_string();
        let suffix = format!(" at line {} column {}", e.line(), e.column());
        let message = if e.is_data() {
            json_shape_message(bytes)
        } else {
            text.strip_suffix(&suffix).unwrap_or(&text).to_owned()
        };
        let column = (e.column() > 0).then(|| to_u32(e.column()));
        (to_u32(e.line()).max(1), column, message)
    })?;
    Ok(objects
        .into_iter()
        .map(|object| {
            object
                .into_iter()
                .map(|(k, v)| match v {
                    Value::String(s) => (k, s),
                    other => (k, other.to_string()),
                })
                .collect()
        })
        .collect())
}

/// Explains why well-formed JSON is not an array of objects.
fn json_shape_message(bytes: &[u8]) -> String {
    let Ok(Value::Array(elements)) = serde_json::from_slice::<Value>(bytes) else {
        return "the root must be an array of objects".to_owned();
    };
    match elements.iter().position(|v| !v.is_object()) {
        Some(index) => format!("element {index} is not an object"),
        None => "the root must be an array of objects".to_owned(),
    }
}
