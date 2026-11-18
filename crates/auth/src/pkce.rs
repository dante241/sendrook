//! PKCE (RFC 7636).

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;

/// Longest verifier RFC 7636 §4.1 allows.
const MAX_VERIFIER_LEN: usize = 128;

/// Code verifier (43..=128 unreserved chars) from caller-supplied entropy:
/// `BASE64URL(entropy)` (RFC 7636 App. B), cut to 128 chars. Pass ≥ 32 bytes.
pub fn verifier(entropy: &[u8]) -> String {
    let mut v = URL_SAFE_NO_PAD.encode(entropy);
    v.truncate(MAX_VERIFIER_LEN);
    v
}

/// `BASE64URL(SHA256(verifier))` without padding.
pub fn challenge_s256(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(ring::digest::digest(
        &ring::digest::SHA256,
        verifier.as_bytes(),
    ))
}
