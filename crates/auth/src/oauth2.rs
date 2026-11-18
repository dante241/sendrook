//! OAuth 2.0 sans-IO: builds token/authorize requests and parses provider replies.

use std::fmt;
use std::time::{Duration, SystemTime};

use sendrook_model::OAuth2Auth;

use crate::AuthError;

/// What to exchange at the token endpoint.
#[derive(Clone, PartialEq, Eq)]
pub enum TokenGrant {
    ClientCredentials,
    Password,
    AuthorizationCode {
        code: String,
        verifier: Option<String>,
    },
    DeviceCode {
        device_code: String,
    },
    Refresh {
        refresh_token: String,
    },
}

/// A form POST to send.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct FormRequest {
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub form: Vec<(String, String)>,
}

#[derive(Clone, PartialEq, Eq)]
pub struct TokenSet {
    pub access_token: String,
    pub token_type: String,
    pub refresh_token: Option<String>,
    pub scope: Option<String>,
    pub expires_at: Option<SystemTime>,
}

/// Tokens print as `***`.
impl fmt::Debug for TokenSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TokenSet")
            .field("access_token", &"***")
            .field("token_type", &self.token_type)
            .field("refresh_token", &self.refresh_token.as_ref().map(|_| "***"))
            .field("scope", &self.scope)
            .field("expires_at", &self.expires_at)
            .finish()
    }
}

/// Provider error reply (RFC 6749 §5.2).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("OAuth 2.0 error {status}: {error}")]
pub struct OAuth2Error {
    pub status: u16,
    pub error: String,
    pub description: Option<String>,
}

impl OAuth2Error {
    fn unsupported(status: u16) -> Self {
        Self {
            status,
            error: "unsupported".into(),
            description: None,
        }
    }
}

/// Device authorization reply (RFC 8628 §3.2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceAuthorization {
    pub device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    pub verification_uri_complete: Option<String>,
    /// 5 s when the provider sends none.
    pub interval: Duration,
    pub expires_in: Duration,
}

/// One device-code poll reply (RFC 8628 §3.5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PollOutcome {
    Pending,
    SlowDown { interval: Duration },
    Denied,
    Expired,
    Token(TokenSet),
    Failed(OAuth2Error),
}

pub fn token_request(grant: &TokenGrant, cfg: &OAuth2Auth) -> FormRequest {
    let _ = (grant, cfg);
    FormRequest::default()
}

/// Authorization endpoint URL; `code_challenge` = PKCE S256 challenge.
pub fn authorize_url(cfg: &OAuth2Auth, state: &str, code_challenge: Option<&str>) -> String {
    let _ = (cfg, state, code_challenge);
    String::new()
}

pub fn parse_token_response(
    status: u16,
    body: &[u8],
    now: SystemTime,
) -> Result<TokenSet, OAuth2Error> {
    let _ = (body, now);
    Err(OAuth2Error::unsupported(status))
}

pub fn parse_device_response(status: u16, body: &[u8]) -> Result<DeviceAuthorization, OAuth2Error> {
    let _ = body;
    Err(OAuth2Error::unsupported(status))
}

/// Outcome of a device-code token poll answered with `status`/`body`; `interval` is the current one.
pub fn poll_outcome(status: u16, body: &[u8], now: SystemTime, interval: Duration) -> PollOutcome {
    let _ = (body, now, interval);
    PollOutcome::Failed(OAuth2Error::unsupported(status))
}

/// The `code` of a redirect query, after checking `state`.
pub fn parse_callback(query: &str, expected_state: &str) -> Result<String, AuthError> {
    let _ = (query, expected_state);
    Err(AuthError::Unsupported)
}
