//! HTTP Digest (RFC 7616, RFC 2617).

use sendrook_model::DigestAlgorithm;

use crate::AuthError;

/// One `Digest` challenge of a `WWW-Authenticate` header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Challenge {
    pub realm: String,
    pub nonce: String,
    pub opaque: Option<String>,
    pub algorithm: DigestAlgorithm,
    pub qop: Vec<String>,
    pub stale: bool,
}

#[derive(Clone, PartialEq, Eq)]
pub struct DigestCredentials {
    pub username: String,
    pub password: String,
}

/// The `Digest` challenges of a `WWW-Authenticate` header (other schemes skipped).
pub fn parse_challenges(header: &str) -> Result<Vec<Challenge>, AuthError> {
    let _ = header;
    Err(AuthError::Unsupported)
}

/// `Authorization` header value answering `ch` for `method uri`.
pub fn respond(
    ch: &Challenge,
    cred: &DigestCredentials,
    method: &str,
    uri: &str,
    body: &[u8],
    cnonce: &str,
    nc: u32,
) -> Result<String, AuthError> {
    let _ = (ch, cred, method, uri, body, cnonce, nc);
    Err(AuthError::Unsupported)
}
