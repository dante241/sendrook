//! OAuth 1.0a request signing (RFC 5849): HMAC-SHA1, PLAINTEXT.

use std::fmt::Write as _;
use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use sendrook_model::{OAuth1Method, OAuth1Placement};
use url::Url;

use crate::AuthError;

#[derive(Clone, PartialEq, Eq)]
pub struct OAuth1Input {
    pub method: String,
    pub url: Url,
    /// Form-urlencoded body fields (signed per §3.4.1.3).
    pub form: Vec<(String, String)>,
    pub consumer_key: String,
    pub consumer_secret: String,
    pub token: Option<String>,
    pub token_secret: Option<String>,
    pub method_sig: OAuth1Method,
    pub callback: Option<String>,
    pub verifier: Option<String>,
    pub realm: Option<String>,
    pub add_to: OAuth1Placement,
}

/// Where the `oauth_*` parameters go, per `add_to`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OAuth1Output {
    /// `Authorization: OAuth …` value.
    pub header: Option<String>,
    pub query: Vec<(String, String)>,
    pub form: Vec<(String, String)>,
}

pub fn sign(input: &OAuth1Input, now: SystemTime, nonce: &str) -> Result<OAuth1Output, AuthError> {
    if input.url.host_str().is_none() {
        return Err(AuthError::Oauth1Invalid("URL has no host".into()));
    }
    let timestamp = now
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default();
    let method_name = match input.method_sig {
        OAuth1Method::HmacSha1 => "HMAC-SHA1",
        OAuth1Method::Plaintext => "PLAINTEXT",
    };

    let mut oauth: Vec<(String, String)> =
        vec![("oauth_consumer_key".into(), input.consumer_key.clone())];
    if let Some(token) = &input.token {
        oauth.push(("oauth_token".into(), token.clone()));
    }
    oauth.push(("oauth_signature_method".into(), method_name.into()));
    oauth.push(("oauth_timestamp".into(), timestamp.to_string()));
    oauth.push(("oauth_nonce".into(), nonce.into()));
    if let Some(callback) = &input.callback {
        oauth.push(("oauth_callback".into(), callback.clone()));
    }
    if let Some(verifier) = &input.verifier {
        oauth.push(("oauth_verifier".into(), verifier.clone()));
    }

    // §3.4.2: key = encode(consumer_secret) & encode(token_secret).
    let key = format!(
        "{}&{}",
        encode(&input.consumer_secret),
        encode(input.token_secret.as_deref().unwrap_or(""))
    );
    let signature = match input.method_sig {
        OAuth1Method::Plaintext => key,
        OAuth1Method::HmacSha1 => {
            let mut params: Vec<(String, String)> = input.url.query_pairs().into_owned().collect();
            params.extend(input.form.iter().cloned());
            params.extend(oauth.iter().cloned());
            let base = base_string(&input.method, &input.url, &params);
            let key =
                ring::hmac::Key::new(ring::hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY, key.as_bytes());
            STANDARD.encode(ring::hmac::sign(&key, base.as_bytes()))
        }
    };
    oauth.push(("oauth_signature".into(), signature));

    let mut out = OAuth1Output::default();
    match input.add_to {
        OAuth1Placement::Header => {
            let mut header = String::from("OAuth ");
            let mut fields: Vec<String> = Vec::with_capacity(oauth.len() + 1);
            if let Some(realm) = &input.realm {
                fields.push(format!("realm=\"{}\"", realm.replace(['"', '\\'], "")));
            }
            fields.extend(
                oauth
                    .iter()
                    .map(|(k, v)| format!("{}=\"{}\"", encode(k), encode(v))),
            );
            header.push_str(&fields.join(", "));
            out.header = Some(header);
        }
        OAuth1Placement::Query => out.query = oauth,
        OAuth1Placement::Body => out.form = oauth,
    }
    Ok(out)
}

/// Signature base string (§3.4.1): `METHOD&base-uri&normalized-params`, where
/// `params` holds query, form and `oauth_*` pairs (without `oauth_signature`).
pub fn base_string(method: &str, url: &Url, params: &[(String, String)]) -> String {
    // §3.4.1.2: scheme://host[:non-default port]/path, no query/fragment.
    let mut uri = format!("{}://{}", url.scheme(), url.host_str().unwrap_or(""));
    if let Some(port) = url.port() {
        let _ = write!(uri, ":{port}");
    }
    uri.push_str(url.path());

    // §3.4.1.3.2: encode, sort by name then value, join.
    let mut pairs: Vec<(String, String)> =
        params.iter().map(|(k, v)| (encode(k), encode(v))).collect();
    pairs.sort();
    let normalized = pairs
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join("&");

    format!(
        "{}&{}&{}",
        method.to_ascii_uppercase(),
        encode(&uri),
        encode(&normalized)
    )
}

/// §3.6 percent-encoding: everything but `ALPHA DIGIT - . _ ~`, upper-case hex.
fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(b));
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}
