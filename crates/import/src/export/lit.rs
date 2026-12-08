//! Literal quoting shared by the exporters.

/// `s` as one POSIX shell word: bare when safe, else single-quoted with `'\''`.
pub(crate) fn quote(s: &str) -> String {
    let safe = |b: u8| b.is_ascii_alphanumeric() || b"-_./:=@,+%".contains(&b);
    if !s.is_empty() && s.bytes().all(safe) {
        s.to_owned()
    } else {
        format!("'{}'", s.replace('\'', r"'\''"))
    }
}
