//! Key/value rows ⇄ `Key: value` text (one row per line, `//` = disabled).

use crate::KeyValue;

pub fn to_text(rows: &[KeyValue]) -> String {
    rows.iter()
        .map(|r| {
            let prefix = if r.enabled { "" } else { "//" };
            format!("{prefix}{}: {}", r.key, r.value)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Blank lines are skipped; a line without `:` is a key with an empty value.
pub fn from_text(text: &str) -> Vec<KeyValue> {
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let line = line.trim_start();
            let (enabled, line) = match line.strip_prefix("//") {
                Some(rest) => (false, rest.trim_start()),
                None => (true, line),
            };
            let (key, value) = line.split_once(':').unwrap_or((line, ""));
            KeyValue {
                enabled,
                ..KeyValue::new(key.trim(), value.strip_prefix(' ').unwrap_or(value))
            }
        })
        .collect()
}
