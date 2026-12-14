//! Validation against the official OpenAPI schemas.

use std::collections::BTreeMap;

use serde_json::Value;

/// OpenAPI dialect of a document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialect {
    V30,
    V31,
}

/// One reduced schema error at `pointer`.
#[derive(Debug, Clone, PartialEq)]
pub struct SchemaIssue {
    pub pointer: String,
    pub code: &'static str,
    pub args: BTreeMap<String, String>,
}

/// Schema errors of `root`, at most one per pointer.
pub fn validate(_root: &Value, _version: Dialect) -> Vec<SchemaIssue> {
    vec![]
}

#[cfg(test)]
mod tests;
