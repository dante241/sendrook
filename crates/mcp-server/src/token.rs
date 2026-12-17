//! The access token in the machine store and the session ids of the dispatcher.

use std::fmt::Write as _;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ring::rand::{SecureRandom, SystemRandom};
use sendrook_engine::EngineError;
use sendrook_model::{Id, SecretScope};
use sendrook_storage::{SecretStore, secret_key};

fn key() -> String {
    secret_key(&Id::new(), &SecretScope::McpServer, "token")
}

/// A new session id: 16 random bytes as 32 lowercase hex characters.
pub fn session_id() -> String {
    let mut bytes = [0u8; 16];
    #[expect(
        clippy::expect_used,
        reason = "the system random source does not fail on supported platforms"
    )]
    SystemRandom::new()
        .fill(&mut bytes)
        .expect("system random source");
    bytes.iter().fold(String::with_capacity(32), |mut out, b| {
        let _ = write!(out, "{b:02x}");
        out
    })
}

/// The access token kept in the machine store; `mcp_server.token_unavailable` when it is
/// absent or the store cannot be used.
pub async fn read_token(store: &dyn SecretStore) -> Result<String, EngineError> {
    match store.get(&key()) {
        Ok(Some(token)) => Ok(token),
        _ => Err(EngineError::McpServerTokenUnavailable),
    }
}

/// The stored token, created first when there is none.
pub(crate) async fn ensure_token(store: &dyn SecretStore) -> Result<String, EngineError> {
    match store.get(&key()) {
        Ok(Some(token)) => Ok(token),
        Ok(None) => new_token(store).await,
        Err(_) => Err(EngineError::McpServerTokenUnavailable),
    }
}

/// Replaces the stored token with a new one: 32 random bytes, base64url without padding.
pub(crate) async fn new_token(store: &dyn SecretStore) -> Result<String, EngineError> {
    let mut bytes = [0u8; 32];
    SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| EngineError::McpServerTokenUnavailable)?;
    let token = URL_SAFE_NO_PAD.encode(bytes);
    store
        .set(&key(), &token)
        .map_err(|_| EngineError::McpServerTokenUnavailable)?;
    Ok(token)
}

#[cfg(test)]
mod tests;
