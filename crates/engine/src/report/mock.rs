//! JSON lines of `sendrook mock`.

use sendrook_model::{MockHit, MockInfo};
use serde_json::Value;

use crate::EngineError;

/// `schema` of every mock JSON line.
pub const MOCK_SCHEMA: &str = "sendrook.mock/1";

/// The `listening` line.
pub fn mock_listening_json(_info: &MockInfo) -> Value {
    Value::Null
}

/// The `hit` line.
pub fn mock_hit_json(_hit: &MockHit) -> Value {
    Value::Null
}

/// The `reload` line.
pub fn mock_reload_json(_info: &MockInfo) -> Value {
    Value::Null
}

/// The `stopped` line.
pub fn mock_stopped_json() -> Value {
    Value::Null
}

/// The `error` line.
pub fn mock_error_json(_err: &EngineError) -> Value {
    Value::Null
}
