//! Telling the format of import bytes from their content.

use serde_json::{Map, Value};

use crate::{ImportError, ImportFormat, value};

/// The format of `bytes`, judged by content; `file_name` only breaks ties.
pub fn detect(bytes: &[u8], file_name: &str) -> Result<ImportFormat, ImportError> {
    let text = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let start = text.trim_ascii_start();
    if start.is_empty() {
        return Err(ImportError::Empty);
    }
    if is_curl(start) {
        return Ok(ImportFormat::Curl);
    }
    // Before YAML: `.bru` text is not valid YAML.
    if is_bru_name(file_name) || opens_meta_block(start) {
        return Ok(ImportFormat::Bruno);
    }
    match value::decode(bytes)? {
        Value::Object(root) => detect_object(&root, file_name),
        _ => Err(ImportError::UnknownFormat),
    }
}

/// `curl` (or `curl.exe`) as the first word.
fn is_curl(text: &[u8]) -> bool {
    let word = text
        .split(|b| b.is_ascii_whitespace())
        .next()
        .unwrap_or_default();
    word.eq_ignore_ascii_case(b"curl") || word.eq_ignore_ascii_case(b"curl.exe")
}

/// `file_name` ends in `.bru`, in any case.
fn is_bru_name(file_name: &str) -> bool {
    file_name
        .len()
        .checked_sub(4)
        .and_then(|at| file_name.get(at..))
        .is_some_and(|ext| ext.eq_ignore_ascii_case(".bru"))
}

/// The first line of `text` (which starts with content) is `meta {`, spaces allowed.
fn opens_meta_block(text: &[u8]) -> bool {
    let line = text.split(|&b| b == b'\n').next().unwrap_or_default();
    line.strip_prefix(b"meta")
        .map(<[u8]>::trim_ascii)
        .is_some_and(|rest| rest == b"{")
}

fn detect_object(root: &Map<String, Value>, file_name: &str) -> Result<ImportFormat, ImportError> {
    let str_of = |key: &str| root.get(key).and_then(Value::as_str);
    if root
        .get("log")
        .and_then(Value::as_object)
        .is_some_and(|log| {
            log.get("entries").is_some_and(Value::is_array) && log.contains_key("version")
        })
    {
        return Ok(ImportFormat::Har);
    }
    if let Some(schema) = root
        .get("info")
        .and_then(|i| i.get("schema"))
        .and_then(Value::as_str)
        .filter(|s| s.contains("getpostman.com"))
    {
        // `…/collection/v2.1.0/collection.json` → `2.1.0`, as `postman::parse` reports it.
        let version = schema
            .split('/')
            .find_map(|s| {
                s.strip_prefix('v')
                    .filter(|v| v.starts_with(|c: char| c.is_ascii_digit()))
            })
            .unwrap_or(schema);
        return if version.starts_with("2.0") || version.starts_with("2.1") {
            Ok(ImportFormat::PostmanCollection)
        } else {
            Err(unsupported("postman", version))
        };
    }
    // Postman v1: top-level `requests` and `order`, no `info`.
    if root.contains_key("requests") && root.contains_key("order") && !root.contains_key("info") {
        return Err(unsupported("postman", "1"));
    }
    match str_of("_postman_variable_scope") {
        Some("environment") => return Ok(ImportFormat::PostmanEnvironment),
        Some("globals") => return Ok(ImportFormat::PostmanGlobals),
        _ => {}
    }
    if str_of("_type") == Some("export") {
        return match root.get("__export_format").and_then(Value::as_u64) {
            Some(4) => Ok(ImportFormat::Insomnia4),
            other => Err(unsupported(
                "insomnia",
                &other.map_or_else(String::new, |v| v.to_string()),
            )),
        };
    }
    if let Some(kind) = str_of("type").and_then(|t| t.strip_prefix("collection.insomnia.rest/")) {
        return if kind == "5.0" {
            Ok(ImportFormat::Insomnia5)
        } else {
            Err(unsupported("insomnia", kind))
        };
    }
    if let Some(version) = version_of(root, "openapi") {
        return if version.starts_with("3.") {
            Ok(ImportFormat::OpenApi3)
        } else {
            Err(unsupported("openapi", &version))
        };
    }
    if let Some(version) = version_of(root, "swagger") {
        return if version.starts_with("2.") {
            Ok(ImportFormat::Swagger2)
        } else {
            Err(unsupported("swagger", &version))
        };
    }
    // A Postman variables file without `_postman_variable_scope`: only the name tells.
    if root.get("values").is_some_and(Value::is_array) && root.contains_key("name") {
        let name = file_name.to_ascii_lowercase();
        if name.ends_with(".postman_environment.json") {
            return Ok(ImportFormat::PostmanEnvironment);
        }
        if name.ends_with(".postman_globals.json") {
            return Ok(ImportFormat::PostmanGlobals);
        }
    }
    Err(ImportError::UnknownFormat)
}

/// `root[key]` as text (YAML may hold the version as a number).
fn version_of(root: &Map<String, Value>, key: &str) -> Option<String> {
    match root.get(key)? {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn unsupported(format: &str, version: &str) -> ImportError {
    ImportError::UnsupportedVersion {
        format: format.to_owned(),
        version: version.to_owned(),
    }
}
