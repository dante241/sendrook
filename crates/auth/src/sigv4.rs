//! AWS Signature Version 4.

use std::time::{SystemTime, UNIX_EPOCH};

use ring::{digest, hmac};
use sendrook_model::AuthPlacement;
use url::Url;

use crate::AuthError;

const ALGORITHM: &str = "AWS4-HMAC-SHA256";

#[derive(Clone, PartialEq, Eq)]
pub struct SigV4Input {
    pub method: String,
    /// Encoded exactly as it goes on the wire.
    pub url: Url,
    pub headers: Vec<(String, String)>,
    /// Hex SHA-256 of the body bytes as sent.
    pub body_sha256: String,
    pub access_key: String,
    pub secret_key: String,
    pub session_token: Option<String>,
    pub region: String,
    pub service: String,
    pub add_to: AuthPlacement,
}

/// What to add to the request: headers (`add_to: header`) or query pairs (`add_to: query`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SigV4Output {
    pub headers: Vec<(String, String)>,
    pub query: Vec<(String, String)>,
    pub signature: String,
}

pub fn sign(input: &SigV4Input, now: SystemTime) -> Result<SigV4Output, AuthError> {
    for (value, field) in [
        (&input.access_key, "access key"),
        (&input.secret_key, "secret key"),
        (&input.region, "region"),
        (&input.service, "service"),
    ] {
        if value.trim().is_empty() {
            return Err(AuthError::Sigv4Invalid(format!("missing {field}")));
        }
    }
    let secs = now
        .duration_since(UNIX_EPOCH)
        .map_err(|_| AuthError::Sigv4Invalid("clock before 1970".into()))?
        .as_secs();
    let amz_date = amz_date(secs);
    let date = &amz_date[..8];
    let scope = format!("{date}/{}/{}/aws4_request", input.region, input.service);
    let is_s3 = input.service == "s3";
    let by_query = input.add_to == AuthPlacement::Query;

    // Headers the signer adds; they are both signed and sent.
    let mut added: Vec<(String, String)> = vec![("X-Amz-Date".into(), amz_date.clone())];
    if let (Some(token), false) = (&input.session_token, by_query) {
        added.push(("X-Amz-Security-Token".into(), token.clone()));
    }
    let has = |name: &str| {
        input
            .headers
            .iter()
            .any(|(n, _)| n.eq_ignore_ascii_case(name))
    };
    if is_s3 && !has("x-amz-content-sha256") {
        added.push(("X-Amz-Content-Sha256".into(), input.body_sha256.clone()));
    }

    let host = match (input.url.host_str(), input.url.port()) {
        (Some(h), Some(p)) => format!("{h}:{p}"),
        (Some(h), None) => h.to_string(),
        (None, _) => return Err(AuthError::Sigv4Invalid("URL has no host".into())),
    };
    let mut headers: Vec<(String, String)> = vec![("host".into(), host)];
    for (name, value) in input.headers.iter().chain(&added) {
        let name = name.to_ascii_lowercase();
        if name == "host" {
            continue;
        }
        let value = value.split_whitespace().collect::<Vec<_>>().join(" ");
        match headers.iter_mut().find(|(n, _)| *n == name) {
            Some((_, v)) => {
                v.push(',');
                v.push_str(&value);
            }
            None => headers.push((name, value)),
        }
    }
    headers.sort_by(|a, b| a.0.cmp(&b.0));
    let signed_headers = headers
        .iter()
        .map(|(n, _)| n.as_str())
        .collect::<Vec<_>>()
        .join(";");
    let canonical_headers: String = headers.iter().map(|(n, v)| format!("{n}:{v}\n")).collect();

    let credential = format!("{}/{scope}", input.access_key);
    let mut auth_query: Vec<(String, String)> = Vec::new();
    if by_query {
        auth_query.push(("X-Amz-Algorithm".into(), ALGORITHM.into()));
        auth_query.push(("X-Amz-Credential".into(), credential.clone()));
        auth_query.push(("X-Amz-Date".into(), amz_date.clone()));
        if let Some(token) = &input.session_token {
            auth_query.push(("X-Amz-Security-Token".into(), token.clone()));
        }
        auth_query.push(("X-Amz-SignedHeaders".into(), signed_headers.clone()));
    }

    let canonical_request = format!(
        "{}\n{}\n{}\n{canonical_headers}\n{signed_headers}\n{}",
        input.method,
        canonical_uri(input.url.path(), is_s3),
        canonical_query(input.url.query(), &auth_query),
        input.body_sha256,
    );
    let string_to_sign = format!(
        "{ALGORITHM}\n{amz_date}\n{scope}\n{}",
        hex(digest::digest(&digest::SHA256, canonical_request.as_bytes()).as_ref())
    );
    let mut key = format!("AWS4{}", input.secret_key).into_bytes();
    for part in [date, &input.region, &input.service, "aws4_request"] {
        key = hmac_sha256(&key, part.as_bytes());
    }
    let signature = hex(&hmac_sha256(&key, string_to_sign.as_bytes()));

    if by_query {
        auth_query.push(("X-Amz-Signature".into(), signature.clone()));
        return Ok(SigV4Output {
            headers: added,
            query: auth_query,
            signature,
        });
    }
    added.push((
        "Authorization".into(),
        format!(
            "{ALGORITHM} Credential={credential}, SignedHeaders={signed_headers}, Signature={signature}"
        ),
    ));
    Ok(SigV4Output {
        headers: added,
        query: Vec::new(),
        signature,
    })
}

/// S3 signs the wire path as is; every other service URI-encodes it once more.
fn canonical_uri(path: &str, is_s3: bool) -> String {
    let path = if path.is_empty() { "/" } else { path };
    if is_s3 {
        path.to_string()
    } else {
        encode(path.as_bytes(), true)
    }
}

/// Wire query + `extra` pairs, each name/value decoded then strictly re-encoded, sorted.
fn canonical_query(query: Option<&str>, extra: &[(String, String)]) -> String {
    let mut pairs: Vec<(String, String)> = query
        .unwrap_or("")
        .split('&')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let (n, v) = p.split_once('=').unwrap_or((p, ""));
            (
                encode(&percent_decode(n), false),
                encode(&percent_decode(v), false),
            )
        })
        .chain(
            extra
                .iter()
                .map(|(n, v)| (encode(n.as_bytes(), false), encode(v.as_bytes(), false))),
        )
        .collect();
    pairs.sort();
    pairs
        .iter()
        .map(|(n, v)| format!("{n}={v}"))
        .collect::<Vec<_>>()
        .join("&")
}

/// RFC 3986 encoding: unreserved bytes (and `/` when `keep_slash`) stay, the rest is `%XX`.
fn encode(bytes: &[u8], keep_slash: bool) -> String {
    let mut out = String::with_capacity(bytes.len());
    for &b in bytes {
        if b.is_ascii_alphanumeric()
            || matches!(b, b'-' | b'.' | b'_' | b'~')
            || (keep_slash && b == b'/')
        {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn percent_decode(s: &str) -> Vec<u8> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let decoded = (bytes[i] == b'%')
            .then(|| bytes.get(i + 1..i + 3))
            .flatten()
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match decoded {
            Some(b) => {
                out.push(b);
                i += 3;
            }
            None => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }
    out
}

fn hmac_sha256(key: &[u8], data: &[u8]) -> Vec<u8> {
    hmac::sign(&hmac::Key::new(hmac::HMAC_SHA256, key), data)
        .as_ref()
        .to_vec()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// `YYYYMMDD'T'HHMMSS'Z'` (UTC) for seconds since the Unix epoch.
fn amz_date(secs: u64) -> String {
    let days = secs / 86_400;
    let rem = secs % 86_400;
    // Civil-from-days (H. Hinnant), valid for every date after 1970.
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + u64::from(month <= 2);
    format!(
        "{year:04}{month:02}{day:02}T{:02}{:02}{:02}Z",
        rem / 3_600,
        rem % 3_600 / 60,
        rem % 60
    )
}
