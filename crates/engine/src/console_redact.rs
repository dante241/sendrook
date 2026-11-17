//! Redaction of sensitive headers and query parameters in console entries, and of
//! the secret values they held wherever else those values show up.

/// What every hidden value is replaced with.
pub(crate) const MASK: &str = "***";

/// Header names (any case) whose values are always masked.
const HEADERS: [&str; 6] = [
    "authorization",
    "proxy-authorization",
    "cookie",
    "set-cookie",
    "x-api-key",
    "api-key",
];

/// Query parameter names (any case) whose values are always masked.
const QUERY: [&str; 7] = [
    "token",
    "access_token",
    "refresh_token",
    "api_key",
    "apikey",
    "password",
    "client_secret",
];

/// Shorter known values are not hunted in free text: masking every `1` of a
/// preview because a cookie was `s=1` would hide more than it protects.
const MIN_SECRET: usize = 3;

/// Secret values seen in masked headers and query parameters, longest first.
#[derive(Debug, Default)]
pub(crate) struct Secrets(Vec<String>);

impl Secrets {
    /// Learns `value` as a secret of this entry.
    pub(crate) fn add_value(&mut self, value: &str) {
        let value = value.trim();
        if value.len() < MIN_SECRET || value == MASK || self.0.iter().any(|s| s == value) {
            return;
        }
        let at = self.0.partition_point(|s| s.len() >= value.len());
        self.0.insert(at, value.to_owned());
    }

    /// Byte length of the longest secret (0 without any).
    pub(crate) fn longest(&self) -> usize {
        self.0.first().map_or(0, String::len)
    }

    /// `text` with every known secret replaced by [`MASK`]; `None` when none occurs.
    pub(crate) fn scrub(&self, text: &str) -> Option<String> {
        if !self.0.iter().any(|s| text.contains(s.as_str())) {
            return None;
        }
        let mut out = text.to_owned();
        for s in &self.0 {
            if out.contains(s.as_str()) {
                out = out.replace(s.as_str(), MASK);
            }
        }
        Some(out)
    }

    /// Scrubs `text` in place; true when something was masked.
    pub(crate) fn scrub_in_place(&self, text: &mut String) -> bool {
        match self.scrub(text) {
            Some(clean) => {
                *text = clean;
                true
            }
            None => false,
        }
    }
}

fn is_secret_header(name: &str) -> bool {
    HEADERS.iter().any(|h| name.eq_ignore_ascii_case(h))
}

/// Learns the secret parts of a masked header value: the whole value, the credential
/// after an auth scheme, cookie values.
fn learn_header(name: &str, value: &str, secrets: &mut Secrets) {
    secrets.add_value(value);
    if name.eq_ignore_ascii_case("cookie") {
        for pair in value.split(';') {
            secrets.add_value(pair.split_once('=').map_or(pair, |(_, v)| v));
        }
    } else if name.eq_ignore_ascii_case("set-cookie") {
        let first = value.split(';').next().unwrap_or("");
        secrets.add_value(first.split_once('=').map_or(first, |(_, v)| v));
    } else if let Some((_, credential)) = value.trim().split_once(' ') {
        secrets.add_value(credential);
    }
}

/// `headers` with sensitive values masked (names, order and duplicates kept) and the
/// rest scrubbed of known secrets; learns the masked values first. True when anything
/// was hidden.
pub(crate) fn headers(
    headers: &[(String, String)],
    secrets: &mut Secrets,
) -> (Vec<(String, String)>, bool) {
    for (k, v) in headers {
        if is_secret_header(k) {
            learn_header(k, v, secrets);
        }
    }
    let mut redacted = false;
    let out = headers
        .iter()
        .map(|(k, v)| {
            if is_secret_header(k) {
                redacted = true;
                (k.clone(), MASK.to_owned())
            } else {
                let v = match secrets.scrub(v) {
                    Some(clean) => {
                        redacted = true;
                        clean
                    }
                    None => v.clone(),
                };
                (k.clone(), v)
            }
        })
        .collect();
    (out, redacted)
}

/// `url` without user info and with sensitive query values masked; learns the hidden
/// values. True when anything was hidden.
pub(crate) fn url(url: &str, secrets: &mut Secrets) -> (String, bool) {
    let mut redacted = false;
    let (rest, fragment) = match url.split_once('#') {
        Some((r, f)) => (r, Some(f)),
        None => (url, None),
    };
    let (base, query) = match rest.split_once('?') {
        Some((b, q)) => (b, Some(q)),
        None => (rest, None),
    };
    let mut out = String::with_capacity(url.len());
    match base.split_once("://") {
        Some((scheme, after)) => {
            let end = after.find('/').unwrap_or(after.len());
            let (authority, path) = after.split_at(end);
            out.push_str(scheme);
            out.push_str("://");
            match authority.rsplit_once('@') {
                Some((user_info, host)) => {
                    redacted = true;
                    secrets.add_value(user_info);
                    if let Some((_, password)) = user_info.split_once(':') {
                        secrets.add_value(password);
                    }
                    out.push_str(host);
                }
                None => out.push_str(authority),
            }
            out.push_str(path);
        }
        None => out.push_str(base),
    }
    if let Some(query) = query {
        out.push('?');
        for (i, pair) in query.split('&').enumerate() {
            if i > 0 {
                out.push('&');
            }
            match pair.split_once('=') {
                Some((key, value)) if is_secret_param(key) => {
                    redacted = true;
                    secrets.add_value(value);
                    secrets.add_value(&decode(value));
                    out.push_str(key);
                    out.push('=');
                    out.push_str(MASK);
                }
                _ => out.push_str(pair),
            }
        }
    }
    if let Some(fragment) = fragment {
        out.push('#');
        out.push_str(fragment);
    }
    (out, redacted)
}

fn is_secret_param(key: &str) -> bool {
    let key = decode(key);
    QUERY.iter().any(|q| key.eq_ignore_ascii_case(q))
}

/// Percent- and `+`-decoding of a query component (invalid escapes kept as is).
fn decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let hex = |i: usize| bytes.get(i).and_then(|b| char::from(*b).to_digit(16));
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match (bytes[i], hex(i + 1), hex(i + 2)) {
            (b'+', ..) => out.push(b' '),
            (b'%', Some(h), Some(l)) => {
                out.push((h * 16 + l) as u8);
                i += 2;
            }
            (b, ..) => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
