//! Bruno `assert` rows as no-code assertions.

use sendrook_model::{AssertOp, AssertTarget, Assertion, Extra};

use super::block::Row;

/// Every operator Bruno recognises as the first word of an assert value.
const BRUNO_OPERATORS: [&str; 28] = [
    "eq",
    "neq",
    "gt",
    "gte",
    "lt",
    "lte",
    "in",
    "notIn",
    "contains",
    "notContains",
    "length",
    "matches",
    "notMatches",
    "startsWith",
    "endsWith",
    "between",
    "isEmpty",
    "isNotEmpty",
    "isNull",
    "isUndefined",
    "isDefined",
    "isTruthy",
    "isFalsy",
    "isJson",
    "isNumber",
    "isString",
    "isBoolean",
    "isArray",
];

/// The assertion of a row, or the Bruno operator when the row has no mapping.
/// A value whose first word is not a Bruno operator is Bruno's implicit `eq`
/// against the whole value.
pub(crate) fn assertion(row: &Row) -> Result<Assertion, &str> {
    let value = row.value.trim();
    let (op, expected) = match value.split_once(char::is_whitespace) {
        Some((op, rest)) if BRUNO_OPERATORS.contains(&op) => (op, rest),
        None if BRUNO_OPERATORS.contains(&value) => (value, ""),
        _ => ("eq", value),
    };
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
