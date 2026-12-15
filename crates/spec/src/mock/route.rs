//! Path templates: split, compare and derive them from server and request URLs.

/// Media types tried, in order, when none of a response matches the request.
pub const MEDIA_FALLBACKS: [&str; 3] = ["application/json", "application/*+json", "*/*"];

/// The path part of a server URL (absolute or relative).
pub fn server_path(url: &str) -> &str {
    let path = match url.split_once("://") {
        Some((_, rest)) => rest.find('/').map_or("", |i| &rest[i..]),
        None => url,
    };
    path.split(['?', '#']).next().unwrap_or("")
}

/// Path segments of `path`.
pub fn segments(path: &str) -> Vec<String> {
    (path.split('/').filter(|s| !s.is_empty()))
        .map(str::to_owned)
        .collect()
}

/// Whether `segment` is a `{param}` segment.
pub fn is_param(segment: &str) -> bool {
    segment.starts_with('{') && segment.ends_with('}')
}

/// Whether `path` fits `template`.
pub fn matches(template: &[String], path: &[String]) -> bool {
    template.len() == path.len() && (template.iter().zip(path)).all(|(t, p)| is_param(t) || t == p)
}

/// Literal (non-parameter) segments of `template`.
pub fn literal_count(template: &[String]) -> usize {
    template.iter().filter(|s| !is_param(s)).count()
}

/// The path template of a request URL: `scheme://authority` or a leading `{{var}}`
/// segment dropped, `:name` and whole `{{name}}` segments turned into `{name}`, cut at
/// `?`/`#`; `/` when nothing is left.
pub fn request_template(url: &str) -> String {
    let url = url.split(['?', '#']).next().unwrap_or("");
    let mut parts = server_path(url).split('/').peekable();
    if url.starts_with("{{") {
        parts.next_if(|s| variable(s).is_some());
    }
    let mut out = String::new();
    for part in parts.filter(|s| !s.is_empty()) {
        out.push('/');
        let colon = part.strip_prefix(':').filter(|n| !n.is_empty());
        match variable(part).or(colon) {
            Some(name) => {
                out.push('{');
                out.push_str(name);
                out.push('}');
            }
            None => out.push_str(part),
        }
    }
    if out.is_empty() {
        out.push('/');
    }
    out
}

/// The name of a whole `{{name}}` segment.
fn variable(segment: &str) -> Option<&str> {
    let name = segment.strip_prefix("{{")?.strip_suffix("}}")?;
    (!name.is_empty() && !name.contains(['{', '}'])).then_some(name)
}

#[cfg(test)]
mod tests;
