//! Machine network settings (proxy, CA bundle, client certificates) and the cookie jar view.

use serde::{Deserialize, Serialize};

use crate::Extra;

/// Per-machine network settings, part of [`crate::UserSettings`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(default)]
pub struct NetworkSettings {
    pub proxy_mode: ProxyMode,
    /// `Manual` mode; may carry `user@` (the password lives in the secret store).
    pub proxy_url: Option<String>,
    /// Comma-separated hosts/domains/CIDRs that bypass the proxy.
    pub no_proxy: String,
    pub pac_url: Option<String>,
    /// Extra CA bundles trusted on top of the system store.
    pub ca_cert_paths: Vec<String>,
    pub client_certs: Vec<HostClientCert>,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum ProxyMode {
    Off,
    #[default]
    System,
    Env,
    Manual,
    Pac,
}

/// Client certificate for hosts matching `host` (pattern); `.p12`/`.pfx` = PKCS#12.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct HostClientCert {
    pub host: String,
    pub cert_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key_path: Option<String>,
    #[serde(flatten)]
    pub extra: Extra,
}

/// One cookie of the jar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct CookieRow {
    pub domain: String,
    pub path: String,
    pub name: String,
    pub value: String,
    /// RFC 3339; `None` = session cookie.
    pub expires: Option<String>,
    pub secure: bool,
    pub http_only: bool,
    pub same_site: Option<String>,
    pub host_only: bool,
    pub persistent: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct CookieSnapshot {
    pub revision: u64,
    pub cookies: Vec<CookieRow>,
}
