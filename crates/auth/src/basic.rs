//! HTTP Basic (RFC 7617).

/// `Authorization` value `Basic base64(user:pass)`, UTF-8 encoded.
pub fn header_value(user: &str, pass: &str) -> String {
    let _ = (user, pass);
    String::new()
}
