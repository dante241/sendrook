//! The access token in the machine store and the session ids of the dispatcher.
#![expect(
    unused_variables,
    dead_code,
    reason = "skeleton until its module is implemented"
)]

use sendrook_engine::EngineError;
use sendrook_storage::SecretStore;

/// A new session id: 16 random bytes as 32 lowercase hex characters.
pub fn session_id() -> String {
    todo!()
}

/// The access token kept in the machine store; `mcp_server.token_unavailable` when it is
/// absent or the store cannot be used.
pub async fn read_token(store: &dyn SecretStore) -> Result<String, EngineError> {
    todo!()
}

/// The stored token, created first when there is none.
pub(crate) async fn ensure_token(store: &dyn SecretStore) -> Result<String, EngineError> {
    todo!()
}

/// Replaces the stored token with a new one.
pub(crate) async fn new_token(store: &dyn SecretStore) -> Result<String, EngineError> {
    todo!()
}

#[cfg(test)]
mod tests;
