//! Redaction of sensitive headers and query parameters in console and history entries,
//! and of the secret values they held wherever else those values show up.

use sendrook_model::{SentHeader, SentRequest};

use crate::sensitive::{HEADERS, QUERY};

/// What every hidden value is replaced with.
pub(crate) const MASK: &str = "***";

/// Shorter known values are not hunted in free text: masking every `1` of a
/// preview because a cookie was `s=1` would hide more than it protects. Values this
/// send inserted ([`Secrets::add_value`]) are still masked as whole header or query
/// values.
const MIN_SECRET: usize = 3;

/// Secret values of one console entry.
#[derive(Debug, Default, Clone)]
pub(crate) struct Secrets {
    /// Hunted in free text, longest first.
    hunted: Vec<String>,
    /// Inserted values too short to hunt, masked only as a whole value.
    exact: Vec<String>,
}

impl Secrets {
    /// Learns `value`, inserted by this send, as a secret: hunted in free text, and
    /// masked as a whole header or query value whatever its length.
    pub(crate) fn add_value(&mut self, value: &str) {
        let value = value.trim();
        if !value.is_empty() && value.len() < MIN_SECRET && !self.is_exact(value) {
            self.exact.push(value.to_owned());
        }
        self.learn(value);
    }

    /// Learns `value` as a secret to hunt in free text (too short ones are ignored),
    /// with the forms a JSON body or log line turns it into: escaped inside a JSON
    /// string, and re-serialized compactly when it is a JSON array or object.
    fn learn(&mut self, value: &str) {
        let value = value.trim();
        self.hunt(value);
        if let Ok(quoted) = serde_json::to_string(value) {
            self.hunt(&quoted[1..quoted.len() - 1]);
        }
        if let Ok(json @ (serde_json::Value::Array(_) | serde_json::Value::Object(_))) =
            serde_json::from_str(value)
        {
            let compact = json.to_string();
            self.hunt(&compact);
            if let Ok(quoted) = serde_json::to_string(&compact) {
                self.hunt(&quoted[1..quoted.len() - 1]);
            }
        }
    }

    /// Hunts `value` in free text unless too short, the mask itself or known already.
    fn hunt(&mut self, value: &str) {
        if value.len() < MIN_SECRET || value == MASK || self.hunted.iter().any(|s| s == value) {
            return;
        }
        let at = self.hunted.partition_point(|s| s.len() >= value.len());
        self.hunted.insert(at, value.to_owned());
    }

    /// True when `value` as a whole is a short inserted value.
    fn is_exact(&self, value: &str) -> bool {
        let value = value.trim();
        self.exact.iter().any(|s| s == value)
    }

    /// True when the query `value` (raw or percent-decoded) is a short inserted value
    /// or holds a known secret: an encoded secret never matches the raw text scrub.
    fn hides(&self, value: &str) -> bool {
        let decoded = decode(value);
        [value, decoded.as_str()]
            .into_iter()
            .any(|v| self.is_exact(v) || self.hunted.iter().any(|s| v.contains(s.as_str())))
    }

    /// Byte length of the longest secret (0 without any).
    pub(crate) fn longest(&self) -> usize {
        self.hunted.first().map_or(0, String::len)
    }

    /// `text` with every known secret replaced by [`MASK`]; `None` when none occurs.
    pub(crate) fn scrub(&self, text: &str) -> Option<String> {
        if !self.hunted.iter().any(|s| text.contains(s.as_str())) {
            return None;
        }
        let mut out = text.to_owned();
        for s in &self.hunted {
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

    /// The secrets of `values`, each inserted by one send (see [`Secrets::add_value`]).
    pub(crate) fn of(values: &[String]) -> Self {
        let mut secrets = Secrets::default();
        for v in values {
            secrets.add_value(v);
        }
        secrets
    }

    /// `bytes` with every known secret replaced by [`MASK`]; `None` when none occurs.
    pub(crate) fn scrub_bytes(&self, bytes: &[u8]) -> Option<Vec<u8>> {
        let mut out: Option<Vec<u8>> = None;
        for s in &self.hunted {
            let text = out.as_deref().unwrap_or(bytes);
            if let Some(clean) = replace_bytes(text, s.as_bytes()) {
                out = Some(clean);
            }
        }
        out
    }
}

/// `text` with every `needle` replaced by [`MASK`]; `None` when none occurs.
fn replace_bytes(text: &[u8], needle: &[u8]) -> Option<Vec<u8>> {
    let first = *needle.first()?;
    let (mut out, mut i, mut found) = (Vec::with_capacity(text.len()), 0, false);
    while i < text.len() {
        if text[i] == first && text[i..].starts_with(needle) {
            out.extend_from_slice(MASK.as_bytes());
            i += needle.len();
            found = true;
        } else {
            out.push(text[i]);
            i += 1;
        }
    }
    found.then_some(out)
}

pub(crate) fn is_secret_header(name: &str) -> bool {
    HEADERS.iter().any(|h| name.eq_ignore_ascii_case(h))
}

/// A completed exchange with its sensitive values hidden.
pub(crate) struct RedactedExchange {
    pub(crate) sent: SentRequest,
    pub(crate) response_headers: Vec<(String, String)>,
    pub(crate) redacted: bool,
}

/// `sent` and the response headers with sensitive values masked and known secrets
/// scrubbed; learns the masked values first, so later scrubs of the exchange (body,
/// URL recorded earlier) hide them too.
pub(crate) fn redact_exchange(
    secrets: &mut Secrets,
    sent: &SentRequest,
    response_headers: &[(String, String)],
) -> RedactedExchange {
    let pairs: Vec<_> = (sent.headers.iter())
        .map(|h| (h.name.clone(), h.value.clone()))
        .collect();
    let (pairs, r1) = headers(&pairs, secrets);
    let sent_headers = (pairs.into_iter().zip(&sent.headers))
        .map(|((name, value), h)| SentHeader {
            name,
            value,
            origin: h.origin.clone(),
        })
        .collect();
    let (mut sent_url, r2) = url(&sent.url, secrets);
    let (response_headers, r3) = headers(response_headers, secrets);
    // Scrubbed only once every secret of the exchange is known.
    let r4 = secrets.scrub_in_place(&mut sent_url);
    RedactedExchange {
        sent: SentRequest {
            url: sent_url,
            headers: sent_headers,
            ..sent.clone()
        },
        response_headers,
        redacted: r1 || r2 || r3 || r4,
    }
}

/// Learns the secret parts of a masked header value: the whole value, the credential
/// after an auth scheme, cookie values.
fn learn_header(name: &str, value: &str, secrets: &mut Secrets) {
    secrets.learn(value);
    if name.eq_ignore_ascii_case("cookie") {
        for pair in value.split(';') {
            secrets.learn(pair.split_once('=').map_or(pair, |(_, v)| v));
        }
    } else if name.eq_ignore_ascii_case("set-cookie") {
        let first = value.split(';').next().unwrap_or("");
        secrets.learn(first.split_once('=').map_or(first, |(_, v)| v));
    } else if let Some((_, credential)) = value.trim().split_once(' ') {
        secrets.learn(credential);
    }
}

/// Learns the secret parts of the sensitive values of `headers` (see [`headers`]).
pub(crate) fn learn_headers(headers: &[(String, String)], secrets: &mut Secrets) {
    for (k, v) in headers {
        if is_secret_header(k) {
            learn_header(k, v, secrets);
        }
    }
}

/// `headers` with sensitive values masked (names, order and duplicates kept) and the
/// rest scrubbed of known secrets; learns the masked values first. True when anything
/// was hidden.
pub(crate) fn headers(
    headers: &[(String, String)],
    secrets: &mut Secrets,
) -> (Vec<(String, String)>, bool) {
    learn_headers(headers, secrets);
    let mut redacted = false;
    let out = headers
        .iter()
        .map(|(k, v)| {
            if is_secret_header(k) || secrets.is_exact(v) {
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
                    secrets.learn(user_info);
                    if let Some((_, password)) = user_info.split_once(':') {
                        secrets.learn(password);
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
                Some((key, value)) if is_secret_param(key) || secrets.hides(value) => {
                    redacted = true;
                    secrets.learn(value);
                    secrets.learn(&decode(value));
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

pub(crate) fn is_secret_param(key: &str) -> bool {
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
