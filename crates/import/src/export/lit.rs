//! Literal quoting shared by the exporters.

use std::fmt::Write as _;

/// `s` as one POSIX shell word: bare when safe, else single-quoted with `'\''`.
pub(crate) fn quote(s: &str) -> String {
    let safe = |b: u8| b.is_ascii_alphanumeric() || b"-_./:=@,+%".contains(&b);
    if !s.is_empty() && s.bytes().all(safe) {
        s.to_owned()
    } else {
        single_quote(s)
    }
}

/// `s` single-quoted for a POSIX shell, `'` written as `'\''`.
pub(crate) fn single_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// `s` percent-encoded byte-for-byte like the transport's form body
/// (`application/x-www-form-urlencoded`): alphanumerics and `*-._` kept, the rest `%XX`.
pub(crate) fn form_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"*-._".contains(&b) {
            out.push(char::from(b));
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

/// `fields` as the transport's form body: `key=value` pairs, in order, joined by `&`.
pub(crate) fn form_payload(fields: &[(String, String)]) -> String {
    fields
        .iter()
        .map(|(k, v)| format!("{}={}", form_encode(k), form_encode(v)))
        .collect::<Vec<_>>()
        .join("&")
}
