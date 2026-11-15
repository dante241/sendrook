//! File-name slugs safe on macOS, Windows and Linux (D4).

/// Base names Windows refuses regardless of extension.
const RESERVED: [&str; 24] = [
    "con", "prn", "aux", "nul", "com0", "com1", "com2", "com3", "com4", "com5", "com6", "com7",
    "com8", "com9", "lpt0", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

/// Display name → lowercase ASCII `[a-z0-9-]`, never empty, never Windows-reserved.
pub fn slugify(name: &str) -> String {
    let mut s = String::new();
    for c in deunicode::deunicode(name).chars() {
        if c.is_ascii_alphanumeric() {
            s.push(c.to_ascii_lowercase());
        } else if !s.is_empty() && !s.ends_with('-') {
            s.push('-');
        }
    }
    if s.ends_with('-') {
        s.pop();
    }
    if s.is_empty() {
        s.push_str("untitled");
    }
    if RESERVED.contains(&s.as_str()) {
        s.push_str("-1");
    }
    s
}

/// `stem` is `base` or `base-<n>` (a de-duplicated form of the same name).
pub fn is_variant(stem: &str, base: &str) -> bool {
    stem == base
        || stem
            .strip_prefix(base)
            .and_then(|rest| rest.strip_prefix('-'))
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}
