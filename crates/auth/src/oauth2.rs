//! OAuth 2.0 sans-IO: builds token/authorize requests and parses provider replies.

use std::fmt;
use std::time::{Duration, SystemTime};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use sendrook_model::{OAuth2Auth, OAuth2ClientAuth};
use serde_json::{Map, Value};
use url::form_urlencoded;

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
    /// A reply that is neither a token nor an RFC 6749 §5.2 error object.
    fn invalid_response(status: u16) -> Self {
        Self {
            status,
            error: "invalid_response".into(),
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

const DEVICE_CODE_GRANT: &str = "urn:ietf:params:oauth:grant-type:device_code";
const DEFAULT_DEVICE_INTERVAL: Duration = Duration::from_secs(5);
/// RFC 8628 §3.5: `slow_down` adds 5 s to the poll interval.
const SLOW_DOWN_STEP: Duration = Duration::from_secs(5);

pub fn token_request(grant: &TokenGrant, cfg: &OAuth2Auth) -> FormRequest {
    let mut form: Vec<(String, String)> = Vec::new();
    let mut push = |k: &str, v: &str| form.push((k.to_owned(), v.to_owned()));
    match grant {
        TokenGrant::ClientCredentials => push("grant_type", "client_credentials"),
        TokenGrant::Password => {
            push("grant_type", "password");
            push("username", cfg.username.as_deref().unwrap_or(""));
            push("password", cfg.password.as_deref().unwrap_or(""));
        }
        TokenGrant::AuthorizationCode { code, verifier } => {
            push("grant_type", "authorization_code");
            push("code", code);
            if let Some(redirect) = &cfg.callback_url {
                push("redirect_uri", redirect);
            }
            if let Some(verifier) = verifier {
                push("code_verifier", verifier);
            }
        }
        TokenGrant::DeviceCode { device_code } => {
            push("grant_type", DEVICE_CODE_GRANT);
            push("device_code", device_code);
        }
        TokenGrant::Refresh { refresh_token } => {
            push("grant_type", "refresh_token");
            push("refresh_token", refresh_token);
        }
    }
    if matches!(grant, TokenGrant::ClientCredentials | TokenGrant::Password)
        && let Some(scope) = &cfg.scope
    {
        push("scope", scope);
    }
    if !matches!(grant, TokenGrant::Refresh { .. }) {
        if let Some(audience) = &cfg.audience {
            push("audience", audience);
        }
        if let Some(resource) = &cfg.resource {
            push("resource", resource);
        }
    }
    push_extra_params(&mut form, cfg);

    let mut headers = vec![("Accept".to_owned(), "application/json".to_owned())];
    match (cfg.client_auth, &cfg.client_secret) {
        // RFC 6749 §2.3.1: id and secret are form-encoded before Basic.
        (OAuth2ClientAuth::Basic, Some(secret)) => {
            let creds = format!("{}:{}", form_encode(&cfg.client_id), form_encode(secret));
            headers.push((
                "Authorization".to_owned(),
                format!("Basic {}", STANDARD.encode(creds)),
            ));
        }
        // Public client: only the id, in the body.
        (OAuth2ClientAuth::Basic, None) => {
            form.push(("client_id".to_owned(), cfg.client_id.clone()));
        }
        (OAuth2ClientAuth::Body, secret) => {
            form.push(("client_id".to_owned(), cfg.client_id.clone()));
            if let Some(secret) = secret {
                form.push(("client_secret".to_owned(), secret.clone()));
            }
        }
    }

    FormRequest {
        url: cfg.token_url.clone(),
        headers,
        form,
    }
}

/// Authorization endpoint URL; `code_challenge` = PKCE S256 challenge.
pub fn authorize_url(cfg: &OAuth2Auth, state: &str, code_challenge: Option<&str>) -> String {
    let mut params: Vec<(String, String)> = vec![
        ("response_type".into(), "code".into()),
        ("client_id".into(), cfg.client_id.clone()),
    ];
    if let Some(redirect) = &cfg.callback_url {
        params.push(("redirect_uri".into(), redirect.clone()));
    }
    if let Some(scope) = &cfg.scope {
        params.push(("scope".into(), scope.clone()));
    }
    params.push(("state".into(), state.to_owned()));
    if let Some(challenge) = code_challenge {
        params.push(("code_challenge".into(), challenge.to_owned()));
        params.push(("code_challenge_method".into(), "S256".into()));
    }
    if let Some(audience) = &cfg.audience {
        params.push(("audience".into(), audience.clone()));
    }
    if let Some(resource) = &cfg.resource {
        params.push(("resource".into(), resource.clone()));
    }
    push_extra_params(&mut params, cfg);

    let base = cfg.auth_url.as_deref().unwrap_or("");
    let query = form_urlencoded::Serializer::new(String::new())
        .extend_pairs(&params)
        .finish();
    let sep = if base.contains('?') { '&' } else { '?' };
    format!("{base}{sep}{query}")
}

pub fn parse_token_response(
    status: u16,
    body: &[u8],
    now: SystemTime,
) -> Result<TokenSet, OAuth2Error> {
    let json = parse_object(status, body)?;
    let access_token = match json.get("access_token").and_then(Value::as_str) {
        Some(token) if (200..300).contains(&status) => token.to_owned(),
        _ => return Err(error_reply(status, &json)),
    };
    let text = |key: &str| json.get(key).and_then(Value::as_str).map(str::to_owned);
    Ok(TokenSet {
        access_token,
        token_type: text("token_type").unwrap_or_else(|| "Bearer".to_owned()),
        refresh_token: text("refresh_token"),
        scope: text("scope"),
        expires_at: seconds(json.get("expires_in")).map(|d| now + d),
    })
}

pub fn parse_device_response(status: u16, body: &[u8]) -> Result<DeviceAuthorization, OAuth2Error> {
    let json = parse_object(status, body)?;
    let text = |key: &str| json.get(key).and_then(Value::as_str).map(str::to_owned);
    let (Some(device_code), Some(user_code), Some(verification_uri), Some(expires_in)) = (
        text("device_code"),
        text("user_code"),
        // Google still sends the pre-RFC `verification_url`.
        text("verification_uri").or_else(|| text("verification_url")),
        seconds(json.get("expires_in")),
    ) else {
        return Err(error_reply(status, &json));
    };
    if !(200..300).contains(&status) {
        return Err(error_reply(status, &json));
    }
    Ok(DeviceAuthorization {
        device_code,
        user_code,
        verification_uri,
        verification_uri_complete: text("verification_uri_complete"),
        interval: seconds(json.get("interval")).unwrap_or(DEFAULT_DEVICE_INTERVAL),
        expires_in,
    })
}

/// Outcome of a device-code token poll answered with `status`/`body`; `interval` is the current one.
pub fn poll_outcome(status: u16, body: &[u8], now: SystemTime, interval: Duration) -> PollOutcome {
    match parse_token_response(status, body, now) {
        Ok(token) => PollOutcome::Token(token),
        Err(err) => match err.error.as_str() {
            "authorization_pending" => PollOutcome::Pending,
            "slow_down" => PollOutcome::SlowDown {
                interval: interval + SLOW_DOWN_STEP,
            },
            "access_denied" => PollOutcome::Denied,
            "expired_token" => PollOutcome::Expired,
            _ => PollOutcome::Failed(err),
        },
    }
}

/// The `code` of a redirect query, after checking `state`. A callback without
/// `code` (e.g. `error=access_denied`) is `AuthError::Unsupported`.
pub fn parse_callback(query: &str, expected_state: &str) -> Result<String, AuthError> {
    let query = query.strip_prefix('?').unwrap_or(query);
    let mut state = None;
    let mut code = None;
    for (k, v) in form_urlencoded::parse(query.as_bytes()) {
        match k.as_ref() {
            "state" => state = Some(v.into_owned()),
            "code" => code = Some(v.into_owned()),
            _ => {}
        }
    }
    if state.as_deref() != Some(expected_state) {
        return Err(AuthError::Oauth2StateMismatch);
    }
    code.ok_or(AuthError::Unsupported)
}

/// `extra_params` is a `k=v&k2=v2` string appended as-is (decoded) to the form.
fn push_extra_params(params: &mut Vec<(String, String)>, cfg: &OAuth2Auth) {
    if let Some(extra) = &cfg.extra_params {
        params.extend(form_urlencoded::parse(extra.trim().as_bytes()).into_owned());
    }
}

fn form_encode(s: &str) -> String {
    form_urlencoded::byte_serialize(s.as_bytes()).collect()
}

fn parse_object(status: u16, body: &[u8]) -> Result<Map<String, Value>, OAuth2Error> {
    match serde_json::from_slice(body) {
        Ok(Value::Object(map)) => Ok(map),
        _ => Err(OAuth2Error::invalid_response(status)),
    }
}

fn error_reply(status: u16, json: &Map<String, Value>) -> OAuth2Error {
    match json.get("error").and_then(Value::as_str) {
        Some(error) => OAuth2Error {
            status,
            error: error.to_owned(),
            description: json
                .get("error_description")
                .and_then(Value::as_str)
                .map(str::to_owned),
        },
        None => OAuth2Error::invalid_response(status),
    }
}

/// A non-negative number of seconds, sent as a JSON number or numeric string.
fn seconds(value: Option<&Value>) -> Option<Duration> {
    match value? {
        Value::Number(n) => n.as_u64().map(Duration::from_secs),
        Value::String(s) => s.trim().parse().ok().map(Duration::from_secs),
        _ => None,
    }
}
