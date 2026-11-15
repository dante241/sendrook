//! Key/value rows ⇄ `Key: value` text (one row per line, `//` = disabled).

use crate::KeyValue;

pub fn to_text(_rows: &[KeyValue]) -> String {
    String::new()
}

pub fn from_text(_text: &str) -> Vec<KeyValue> {
    Vec::new()
}
