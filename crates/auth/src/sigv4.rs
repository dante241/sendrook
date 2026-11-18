//! AWS Signature Version 4.

use std::time::SystemTime;

use sendrook_model::AuthPlacement;
use url::Url;

use crate::AuthError;

#[derive(Clone, PartialEq, Eq)]
pub struct SigV4Input {
    pub method: String,
    /// Encoded exactly as it goes on the wire.
    pub url: Url,
    pub headers: Vec<(String, String)>,
    /// Hex SHA-256 of the body bytes as sent.
    pub body_sha256: String,
    pub access_key: String,
    pub secret_key: String,
    pub session_token: Option<String>,
    pub region: String,
    pub service: String,
    pub add_to: AuthPlacement,
}

/// What to add to the request: headers (`add_to: header`) or query pairs (`add_to: query`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SigV4Output {
    pub headers: Vec<(String, String)>,
    pub query: Vec<(String, String)>,
    pub signature: String,
}

pub fn sign(input: &SigV4Input, now: SystemTime) -> Result<SigV4Output, AuthError> {
    let _ = (input, now);
    Err(AuthError::Unsupported)
}
