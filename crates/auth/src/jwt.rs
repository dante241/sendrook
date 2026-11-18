//! Self-signed JWT (RFC 7515/7519): HS*, RS*, ES*.

use std::time::SystemTime;

use sendrook_model::JwtAlgorithm;

use crate::AuthError;

#[derive(Clone, PartialEq, Eq)]
pub struct JwtInput {
    pub algorithm: JwtAlgorithm,
    /// HMAC key bytes (HS*).
    pub secret: Option<Vec<u8>>,
    /// PKCS#8 PEM (RS*/ES*).
    pub private_key_pem: Option<String>,
    /// Extra header fields as a JSON object.
    pub header_json: Option<String>,
    /// Claims as a JSON object; `iat` is added when missing.
    pub payload_json: String,
}

/// Compact `header.payload.signature`, base64url without padding.
pub fn sign(cfg: &JwtInput, now: SystemTime) -> Result<String, AuthError> {
    let _ = (cfg, now);
    Err(AuthError::Unsupported)
}
