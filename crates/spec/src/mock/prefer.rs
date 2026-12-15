//! The `Prefer` request header (RFC 7240).

/// What a request asks for through `Prefer`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Prefer {
    /// A 3-digit status code.
    pub code: Option<String>,
    pub example: Option<String>,
    pub dynamic: bool,
}

/// `Prefer` of every `Prefer` header value, in order: tokens split on `,` (outside
/// quotes), parameters after `;` dropped, names case-insensitive, values quoted or not,
/// the first token of a name wins; a `code` that is not 3 digits is ignored.
pub fn parse_prefer(values: &[&str]) -> Prefer {
    let mut prefer = Prefer::default();
    let (mut code, mut example, mut dynamic) = (false, false, false);
    for token in values.iter().flat_map(|v| tokens(v)) {
        let token = token.split(';').next().unwrap_or_default();
        let (name, value) = token.split_once('=').unwrap_or((token, ""));
        let value = value.trim();
        let value = (value.strip_prefix('"'))
            .and_then(|v| v.strip_suffix('"'))
            .unwrap_or(value);
        let name = name.trim();
        if name.eq_ignore_ascii_case("code") {
            if !code && value.len() == 3 && value.bytes().all(|b| b.is_ascii_digit()) {
                code = true;
                prefer.code = Some(value.to_owned());
            }
        } else if name.eq_ignore_ascii_case("example") {
            if !example && !value.is_empty() {
                example = true;
                prefer.example = Some(value.to_owned());
            }
        } else if name.eq_ignore_ascii_case("dynamic") && !dynamic {
            dynamic = true;
            prefer.dynamic = value.eq_ignore_ascii_case("true");
        }
    }
    prefer
}

/// The `,`-separated tokens of `value`; a `,` inside double quotes does not split.
fn tokens(value: &str) -> impl Iterator<Item = &str> {
    let mut quoted = false;
    value.split(move |c| {
        if c == '"' {
            quoted = !quoted;
        }
        c == ',' && !quoted
    })
}

#[cfg(test)]
mod tests;
