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

/// `scheme://user:pass@host` → `scheme://user:***@host`; the user info runs to the last
/// `@`, so a password holding `/`, `?` or `#` is masked whole.
pub(crate) fn mask_proxy_password(proxy: &str) -> String {
    let start = proxy.find("://").map_or(0, |i| i + 3);
    let Some(at) = proxy[start..].rfind('@').map(|i| start + i) else {
        return proxy.to_owned();
    };
    match proxy[start..at].find(':') {
        Some(colon) => format!("{}:***{}", &proxy[..start + colon], &proxy[at..]),
        None => proxy.to_owned(),
    }
}

/// `s` safe inside a one-line code comment: control characters (line breaks included)
/// and U+2028/U+2029 (line terminators in JS) written as escapes, so user data cannot
/// end the comment.
pub(crate) fn comment_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') {
            out.extend(c.escape_default());
        } else {
            out.push(c);
        }
    }
    out
}
