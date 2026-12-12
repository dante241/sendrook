//! Bruno `assert` rows as no-code assertions.

use sendrook_model::{AssertOp, AssertTarget, Assertion, Extra};

use super::block::Row;

/// The assertion of a row, or the Bruno operator when the row has no mapping.
pub(crate) fn assertion(row: &Row) -> Result<Assertion, &str> {
    let (op, expected) = row
        .value
        .split_once(char::is_whitespace)
        .unwrap_or((row.value.as_str(), ""));
    let op_code = match op {
        "eq" => AssertOp::Eq,
        "neq" => AssertOp::Ne,
        "gt" => AssertOp::Gt,
        "lt" => AssertOp::Lt,
        "contains" => AssertOp::Contains,
        "matches" => AssertOp::Matches,
        _ => return Err(op),
    };
    let target = target(&row.key).ok_or(op)?;
    Ok(Assertion {
        target,
        op: op_code,
        expected: expected.trim().to_owned(),
        enabled: row.enabled,
        extra: Extra::new(),
    })
}

/// `res.status`, `res.responseTime`, `res.headers.<name>` or `res.body<path>`.
fn target(key: &str) -> Option<AssertTarget> {
    match key {
        "res.status" => return Some(AssertTarget::Status),
        "res.responseTime" => return Some(AssertTarget::ResponseTime),
        _ => {}
    }
    if let Some(name) = key.strip_prefix("res.headers.") {
        return Some(AssertTarget::Header { name: name.into() });
    }
    let rest = key.strip_prefix("res.body")?;
    (rest.is_empty() || rest.starts_with(['.', '['])).then(|| AssertTarget::JsonPath {
        path: format!("${rest}"),
    })
}

/// A row written back as `.bru` text.
pub(crate) fn line(row: &Row) -> String {
    let off = if row.enabled { "" } else { "~" };
    format!("{off}{}: {}", row.key, row.value)
}
