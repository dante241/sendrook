//! URL ⇄ query params ⇄ path params.

use crate::KeyValue;

/// Splits `input` into the URL without query and its decoded query params.
pub fn split_url(input: &str) -> (String, Vec<KeyValue>) {
    let Some((base, query)) = input.split_once('?') else {
        return (input.to_string(), Vec::new());
    };
    let params = query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            KeyValue::new(decode(key), decode(value))
        })
        .collect();
    (base.to_string(), params)
}

/// `base` plus the enabled `params` as a query string.
pub fn compose_url(base: &str, params: &[KeyValue]) -> String {
    let mut url = base.to_string();
    for (i, p) in params.iter().filter(|p| p.enabled).enumerate() {
        url.push(if i == 0 { '?' } else { '&' });
        encode_into(&mut url, &p.key, true);
        url.push('=');
        encode_into(&mut url, &p.value, false);
    }
    url
}

/// Names of the `:name` path segments of `url`, in order.
pub fn path_params(url: &str) -> Vec<String> {
    let path = url.split(['?', '#']).next().unwrap_or_default();
    path.split('/')
        .filter_map(|segment| segment.strip_prefix(':'))
        .filter(|name| {
            !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        })
        .map(str::to_string)
        .collect()
}

/// Escapes the characters that would change how the query splits back.
fn encode_into(out: &mut String, s: &str, is_key: bool) {
    for c in s.chars() {
        match c {
            '%' => out.push_str("%25"),
            '&' => out.push_str("%26"),
            '#' => out.push_str("%23"),
            ' ' => out.push_str("%20"),
            '=' if is_key => out.push_str("%3D"),
            _ => out.push(c),
        }
    }
}

/// Percent-decodes `s`; malformed escapes stay literal.
fn decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = bytes
            .get(i + 1..i + 3)
            .filter(|h| h.iter().all(u8::is_ascii_hexdigit))
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match (bytes[i], hex) {
            (b'%', Some(b)) => {
                out.push(b);
                i += 3;
            }
            (b, _) => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}
