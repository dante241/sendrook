//! OAuth 1.0a request signing (RFC 5849): HMAC-SHA1, PLAINTEXT.

use std::time::SystemTime;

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
    let _ = (input, now, nonce);
    Err(AuthError::Unsupported)
}

/// Signature base string (§3.4.1): `METHOD&base-uri&normalized-params`, where
/// `params` holds query, form and `oauth_*` pairs (without `oauth_signature`).
pub fn base_string(method: &str, url: &Url, params: &[(String, String)]) -> String {
    let _ = (method, url, params);
    String::new()
}
