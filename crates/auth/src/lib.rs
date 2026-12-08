//! Sendrook auth schemes as pure functions (no IO, no async runtime).
//!
//! Clocks, nonces and entropy are passed in so every scheme is testable
//! against its RFC vectors.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

pub mod basic;
pub mod digest;
pub mod jwt;
pub mod oauth1;
pub mod oauth2;
pub mod pkce;
pub mod sigv4;

/// Auth failure. Messages never carry secret values (AR-72).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AuthError {
    #[error("invalid Digest challenge: {0}")]
    DigestChallengeInvalid(String),
    #[error("invalid JWT signing key: {0}")]
    JwtKeyInvalid(String),
    #[error("invalid JWT claims: {0}")]
    JwtClaimsInvalid(String),
    #[error("invalid AWS Signature v4 input: {0}")]
    Sigv4Invalid(String),
    #[error("invalid OAuth 1.0a input: {0}")]
    Oauth1Invalid(String),
    #[error("OAuth 2.0 state mismatch")]
    Oauth2StateMismatch,
    #[error("auth scheme not supported")]
    Unsupported,
}

impl AuthError {
    /// Stable `<domain>.<name>` code (AR-62).
    pub fn code(&self) -> &'static str {
        match self {
            Self::DigestChallengeInvalid(_) => "auth.digest_challenge_invalid",
            Self::JwtKeyInvalid(_) => "auth.jwt_key_invalid",
            Self::JwtClaimsInvalid(_) => "auth.jwt_claims_invalid",
            Self::Sigv4Invalid(_) => "auth.sigv4_invalid",
            Self::Oauth1Invalid(_) => "auth.oauth1_invalid",
            Self::Oauth2StateMismatch => "auth.oauth2_state_mismatch",
            Self::Unsupported => "auth.unsupported",
        }
    }

    /// Values the localized message interpolates: the detail as `reason`, without
    /// the English sentence around it (none for the unit variants).
    pub fn args(&self) -> Vec<(&'static str, String)> {
        match self {
            Self::DigestChallengeInvalid(r)
            | Self::JwtKeyInvalid(r)
            | Self::JwtClaimsInvalid(r)
            | Self::Sigv4Invalid(r)
            | Self::Oauth1Invalid(r) => vec![("reason", r.clone())],
            Self::Oauth2StateMismatch | Self::Unsupported => Vec::new(),
        }
    }
}
