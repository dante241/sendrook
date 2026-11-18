//! PKCE (RFC 7636).

/// Code verifier (43..=128 unreserved chars) from caller-supplied entropy.
pub fn verifier(entropy: &[u8]) -> String {
    let _ = entropy;
    String::new()
}

/// `BASE64URL(SHA256(verifier))` without padding.
pub fn challenge_s256(verifier: &str) -> String {
    let _ = verifier;
    String::new()
}
