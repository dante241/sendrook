//! Path templates: split, compare and derive them from server and request URLs.

/// Media types tried, in order, when none of a response matches the request.
pub const MEDIA_FALLBACKS: [&str; 3] = ["application/json", "application/*+json", "*/*"];

/// The path part of a server URL.
pub fn server_path(_url: &str) -> &str {
    ""
}

/// Path segments of `path`.
pub fn segments(_path: &str) -> Vec<String> {
    Vec::new()
}

/// Whether `segment` is a `{param}` segment.
pub fn is_param(_segment: &str) -> bool {
    false
}

/// Whether `path` fits `template`.
pub fn matches(_template: &[String], _path: &[String]) -> bool {
    false
}

/// Literal (non-parameter) segments of `template`.
pub fn literal_count(_template: &[String]) -> usize {
    0
}

/// The path template of a request URL.
pub fn request_template(_url: &str) -> String {
    String::new()
}

#[cfg(test)]
mod tests;
