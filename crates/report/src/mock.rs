//! JSON lines of `sendrook mock`.

use sendrook_model::{Diagnostic, MockHit, MockInfo};
use serde_json::{Value, json};

use sendrook_engine::EngineError;

/// `schema` of every mock JSON line.
pub const MOCK_SCHEMA: &str = "sendrook.mock/1";

/// The `listening` line.
pub fn mock_listening_json(info: &MockInfo) -> Value {
    json!({
        "schema": MOCK_SCHEMA,
        "event": "listening",
        "url": info.url,
        "operations": info.operations,
        "examples": info.examples,
        "warnings": info.warnings,
    })
}

/// The `hit` line: every field of `hit` next to `schema` and `event`.
pub fn mock_hit_json(hit: &MockHit) -> Value {
    let mut line = json!({ "schema": MOCK_SCHEMA, "event": "hit" });
    if let (Value::Object(line), Ok(Value::Object(fields))) = (&mut line, serde_json::to_value(hit))
    {
        line.extend(fields);
    }
    line
}

/// The `reload` line; `error` is null when the source was read.
pub fn mock_reload_json(info: &MockInfo) -> Value {
    json!({
        "schema": MOCK_SCHEMA,
        "event": "reload",
        "operations": info.operations,
        "examples": info.examples,
        "error": info.error.as_ref().map(error_value),
    })
}

/// The `stopped` line.
pub fn mock_stopped_json() -> Value {
    json!({ "schema": MOCK_SCHEMA, "event": "stopped" })
}

/// The `error` line of a start that failed.
pub fn mock_error_json(err: &EngineError) -> Value {
    mock_diagnostic_error_json(&err.diagnostic())
}

/// [`mock_error_json`] of an error already in diagnostic form.
pub fn mock_diagnostic_error_json(error: &Diagnostic) -> Value {
    json!({ "schema": MOCK_SCHEMA, "event": "error", "error": error_value(error) })
}

/// `{code, message, args}`, `args` written even when empty.
fn error_value(d: &Diagnostic) -> Value {
    json!({ "code": d.code, "message": d.message, "args": d.args })
}
