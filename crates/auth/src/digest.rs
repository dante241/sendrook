//! HTTP Digest (RFC 7616, RFC 2617).

use md5::{Digest, Md5};
use sendrook_model::DigestAlgorithm;

use crate::AuthError;

/// One `Digest` challenge of a `WWW-Authenticate` header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Challenge {
    pub realm: String,
    pub nonce: String,
    pub opaque: Option<String>,
    pub algorithm: DigestAlgorithm,
    pub qop: Vec<String>,
    pub stale: bool,
}

#[derive(Clone, PartialEq, Eq)]
pub struct DigestCredentials {
    pub username: String,
    pub password: String,
}

/// The `Digest` challenges of a `WWW-Authenticate` header (other schemes skipped).
/// Challenges with an algorithm this crate does not implement are skipped too.
pub fn parse_challenges(header: &str) -> Result<Vec<Challenge>, AuthError> {
    let mut out = Vec::new();
    for (scheme, params) in split_challenges(header) {
        if !scheme.eq_ignore_ascii_case("digest") {
            continue;
        }
        let find = |name: &str| {
            params
                .iter()
                .find(|(n, _)| n.eq_ignore_ascii_case(name))
                .map(|(_, v)| v.clone())
        };
        let realm = find("realm")
            .ok_or_else(|| AuthError::DigestChallengeInvalid("missing realm".into()))?;
        let nonce = find("nonce")
            .ok_or_else(|| AuthError::DigestChallengeInvalid("missing nonce".into()))?;
        let algorithm = match find("algorithm") {
            None => DigestAlgorithm::Md5,
            Some(a) => match parse_algorithm(&a) {
                Some(a) => a,
                None => continue,
            },
        };
        let qop = find("qop")
            .map(|q| {
                q.split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        out.push(Challenge {
            realm,
            nonce,
            opaque: find("opaque"),
            algorithm,
            qop,
            stale: find("stale").is_some_and(|s| s.eq_ignore_ascii_case("true")),
        });
    }
    Ok(out)
}

/// `Authorization` header value answering `ch` for `method uri`.
/// `qop=auth` is preferred over `auth-int` when the server offers both.
pub fn respond(
    ch: &Challenge,
    cred: &DigestCredentials,
    method: &str,
    uri: &str,
    body: &[u8],
    cnonce: &str,
    nc: u32,
) -> Result<String, AuthError> {
    let offers = |q: &str| ch.qop.iter().any(|o| o.eq_ignore_ascii_case(q));
    let qop = if offers("auth") {
        Some("auth")
    } else if offers("auth-int") {
        Some("auth-int")
    } else if ch.qop.is_empty() {
        None
    } else {
        return Err(AuthError::DigestChallengeInvalid("unsupported qop".into()));
    };
    let alg = ch.algorithm;
    let h = |s: &str| hash(alg, s.as_bytes());
    let mut ha1 = h(&format!("{}:{}:{}", cred.username, ch.realm, cred.password));
    if matches!(alg, DigestAlgorithm::Md5Sess | DigestAlgorithm::Sha256Sess) {
        ha1 = h(&format!("{ha1}:{}:{cnonce}", ch.nonce));
    }
    let ha2 = if qop == Some("auth-int") {
        h(&format!("{method}:{uri}:{}", hash(alg, body)))
    } else {
        h(&format!("{method}:{uri}"))
    };
    let nc = format!("{nc:08x}");
    let response = match qop {
        Some(q) => h(&format!("{ha1}:{}:{nc}:{cnonce}:{q}:{ha2}", ch.nonce)),
        None => h(&format!("{ha1}:{}:{ha2}", ch.nonce)),
    };

    let mut out = format!(
        "Digest username={}, realm={}, nonce={}, uri={}, algorithm={}, response=\"{response}\"",
        quote(&cred.username),
        quote(&ch.realm),
        quote(&ch.nonce),
        quote(uri),
        algorithm_token(alg),
    );
    if let Some(q) = qop {
        out.push_str(&format!(", qop={q}, nc={nc}, cnonce={}", quote(cnonce)));
    }
    if let Some(opaque) = &ch.opaque {
        out.push_str(&format!(", opaque={}", quote(opaque)));
    }
    Ok(out)
}

fn parse_algorithm(token: &str) -> Option<DigestAlgorithm> {
    [
        DigestAlgorithm::Md5,
        DigestAlgorithm::Md5Sess,
        DigestAlgorithm::Sha256,
        DigestAlgorithm::Sha256Sess,
    ]
    .into_iter()
    .find(|a| algorithm_token(*a).eq_ignore_ascii_case(token))
}

fn algorithm_token(alg: DigestAlgorithm) -> &'static str {
    match alg {
        DigestAlgorithm::Md5 => "MD5",
        DigestAlgorithm::Md5Sess => "MD5-sess",
        DigestAlgorithm::Sha256 => "SHA-256",
        DigestAlgorithm::Sha256Sess => "SHA-256-sess",
    }
}

fn hash(alg: DigestAlgorithm, data: &[u8]) -> String {
    match alg {
        DigestAlgorithm::Md5 | DigestAlgorithm::Md5Sess => hex(&Md5::digest(data)),
        DigestAlgorithm::Sha256 | DigestAlgorithm::Sha256Sess => {
            hex(ring::digest::digest(&ring::digest::SHA256, data).as_ref())
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        if c == '"' || c == '\\' {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('"');
    out
}

type Params = Vec<(String, String)>;

/// Splits a `WWW-Authenticate` value into `(scheme, params)`: a token followed by `=` is a
/// param of the current challenge, any other token starts a new challenge.
fn split_challenges(header: &str) -> Vec<(String, Params)> {
    let mut out: Vec<(String, Params)> = Vec::new();
    let mut chars = header.chars().peekable();
    loop {
        while chars.next_if(|c| c.is_whitespace() || *c == ',').is_some() {}
        let mut token = String::new();
        while let Some(c) = chars.next_if(|c| !c.is_whitespace() && *c != ',' && *c != '=') {
            token.push(c);
        }
        if token.is_empty() {
            match chars.next() {
                // Stray `=` (token68 padding) or end of input.
                Some(_) => continue,
                None => break,
            }
        }
        while chars.next_if(|c| *c == ' ' || *c == '\t').is_some() {}
        if chars.next_if_eq(&'=').is_none() {
            out.push((token, Vec::new()));
            continue;
        }
        while chars.next_if(|c| *c == ' ' || *c == '\t').is_some() {}
        let mut value = String::new();
        if chars.next_if_eq(&'"').is_some() {
            while let Some(c) = chars.next() {
                match c {
                    '\\' => value.extend(chars.next()),
                    '"' => break,
                    _ => value.push(c),
                }
            }
        } else {
            while let Some(c) = chars.next_if(|c| !c.is_whitespace() && *c != ',') {
                value.push(c);
            }
        }
        if let Some((_, params)) = out.last_mut() {
            params.push((token, value));
        }
    }
    out
}
