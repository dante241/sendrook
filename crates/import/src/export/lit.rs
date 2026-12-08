//! Literal quoting shared by the exporters.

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
