//! The `Prefer` request header (RFC 7240).

/// What a request asks for through `Prefer`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Prefer {
    /// A 3-digit status code.
    pub code: Option<String>,
    pub example: Option<String>,
    pub dynamic: bool,
}

/// `Prefer` of every `Prefer` header value, in order.
pub fn parse_prefer(_values: &[&str]) -> Prefer {
    Prefer::default()
}

#[cfg(test)]
mod tests;
