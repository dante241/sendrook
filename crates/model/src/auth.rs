//! Request authentication as stored in YAML, its wire form and OAuth2/secret IPC types.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::{AiProvider, Extra, HeaderOrigin, Id, PluginAuth};

fn is_false(b: &bool) -> bool {
    !*b
}

/// Request authentication; `Inherit` takes the parent's.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Auth {
    #[default]
    Inherit,
    None,
    Basic(BasicAuth),
    Bearer(BearerAuth),
    ApiKey(ApiKeyAuth),
    Digest(DigestAuth),
    Oauth2(OAuth2Auth),
    AwsSigv4(AwsSigV4Auth),
    Jwt(JwtAuth),
    Oauth1(OAuth1Auth),
    Plugin(PluginAuth),
}

impl Auth {
    pub fn is_inherit(&self) -> bool {
        matches!(self, Self::Inherit)
    }

    /// `true` for `Inherit` and `None`: the auth a format-3 workspace can hold.
    pub fn is_basic_or_none(&self) -> bool {
        matches!(self, Self::Inherit | Self::None)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct BasicAuth {
    pub username: String,
    pub password: String,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct BearerAuth {
    pub token: String,
    /// `None` = `Bearer`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefix: Option<String>,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ApiKeyAuth {
    pub key: String,
    pub value: String,
    pub add_to: AuthPlacement,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct DigestAuth {
    pub username: String,
    pub password: String,
    /// `None` = take the server's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub algorithm: Option<DigestAlgorithm>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub qop: Option<String>,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct OAuth2Auth {
    pub grant: OAuth2Grant,
    pub token_url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_url: Option<String>,
    pub client_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_secret: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audience: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resource: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
    pub pkce: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub callback_url: Option<String>,
    pub client_auth: OAuth2ClientAuth,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token_prefix: Option<String>,
    pub add_to: AuthPlacement,
    pub auto_refresh: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extra_params: Option<String>,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct AwsSigV4Auth {
    pub access_key: String,
    pub secret_key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_token: Option<String>,
    pub region: String,
    pub service: String,
    pub add_to: AuthPlacement,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct JwtAuth {
    pub algorithm: JwtAlgorithm,
    /// HMAC secret (HS*).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secret: Option<String>,
    /// `secret` is base64 encoded.
    #[serde(default, skip_serializing_if = "is_false")]
    pub secret_base64: bool,
    /// PKCS#8 PEM (RS*/ES*).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub private_key: Option<String>,
    /// PEM file inside the workspace, instead of `private_key`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub header_json: Option<String>,
    pub payload_json: String,
    pub add_to: AuthPlacement,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefix: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query_key: Option<String>,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct OAuth1Auth {
    pub signature_method: OAuth1Method,
    pub consumer_key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub consumer_secret: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token_secret: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub callback: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verifier: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub realm: Option<String>,
    pub add_to: OAuth1Placement,
    #[serde(default, skip_serializing_if = "is_false")]
    pub include_body_hash: bool,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum AuthPlacement {
    Header,
    Query,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum OAuth1Placement {
    Header,
    Query,
    /// Form-urlencoded body fields.
    Body,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum OAuth2Grant {
    ClientCredentials,
    AuthorizationCode,
    DeviceCode,
    Password,
}

/// How the client authenticates to the token endpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum OAuth2ClientAuth {
    Basic,
    Body,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "UPPERCASE")]
pub enum JwtAlgorithm {
    Hs256,
    Hs384,
    Hs512,
    Rs256,
    Rs384,
    Rs512,
    Es256,
    Es384,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "SCREAMING-KEBAB-CASE")]
pub enum OAuth1Method {
    HmacSha1,
    Plaintext,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum DigestAlgorithm {
    Md5,
    Md5Sess,
    Sha256,
    Sha256Sess,
}

/// Auth the transport applies per hop (challenge or signature over the final bytes);
/// everything else is resolved into headers/query before sending.
#[derive(Clone, Default, PartialEq, Eq)]
pub enum WireAuth {
    #[default]
    None,
    Digest {
        username: String,
        password: String,
        algorithm: Option<DigestAlgorithm>,
        qop: Option<String>,
    },
    AwsSigV4 {
        access_key: String,
        secret_key: String,
        session_token: Option<String>,
        region: String,
        service: String,
        add_to: AuthPlacement,
    },
}

/// Secrets print as `***`.
impl fmt::Debug for WireAuth {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::None => f.write_str("None"),
            Self::Digest {
                username,
                algorithm,
                qop,
                ..
            } => f
                .debug_struct("Digest")
                .field("username", username)
                .field("password", &"***")
                .field("algorithm", algorithm)
                .field("qop", qop)
                .finish(),
            Self::AwsSigV4 {
                access_key,
                session_token,
                region,
                service,
                add_to,
                ..
            } => f
                .debug_struct("AwsSigV4")
                .field("access_key", access_key)
                .field("secret_key", &"***")
                .field("session_token", &session_token.as_ref().map(|_| "***"))
                .field("region", region)
                .field("service", service)
                .field("add_to", add_to)
                .finish(),
        }
    }
}

/// The auth a request inherits and the container it comes from (`None` = nothing set).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct InheritedAuth {
    pub auth: Auth,
    pub owner: Option<HeaderOrigin>,
}

/// Where a secret value lives in the secret store.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SecretScope {
    Globals,
    Environment {
        id: Id,
    },
    Collection {
        id: Id,
    },
    Folder {
        id: Id,
    },
    ClientCert {
        host: String,
    },
    Proxy {
        host: String,
    },
    Ai {
        provider: AiProvider,
    },
    /// The MCP server's access token: one machine key, never a workspace variable.
    McpServer,
}

/// OAuth2 token state shown to the user; never the token itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct TokenInfo {
    pub token_type: String,
    pub scope: Option<String>,
    /// RFC 3339.
    pub expires_at: Option<String>,
    pub has_refresh: bool,
}

/// A started interactive OAuth2 flow (authorization code or device code).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct OAuth2Flow {
    pub flow_id: String,
    pub authorize_url: Option<String>,
    pub user_code: Option<String>,
    pub verification_uri: Option<String>,
    pub interval_secs: Option<u32>,
}
