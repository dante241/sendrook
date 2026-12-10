use crate::Extra;
use serde::{Deserialize, Serialize};

/// Per-node overrides; `None` = inherit from the parent.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RequestSettings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub follow_redirects: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_redirects: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verify_tls: Option<bool>,
    /// `http://host:port` or `socks5://host:port`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proxy: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_cert: Option<ClientCert>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spill_bytes: Option<u64>,
    #[serde(flatten)]
    pub extra: Extra,
}

/// PEM certificate + key pair.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ClientCert {
    pub cert_path: String,
    pub key_path: String,
    #[serde(flatten)]
    pub extra: Extra,
}

impl ClientCert {
    pub fn new(cert_path: impl Into<String>, key_path: impl Into<String>) -> Self {
        Self {
            cert_path: cert_path.into(),
            key_path: key_path.into(),
            extra: Extra::new(),
        }
    }
}

/// Settings after applying defaults.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct EffectiveSettings {
    /// 0 = no limit.
    pub timeout_ms: u64,
    pub follow_redirects: bool,
    pub max_redirects: u32,
    pub verify_tls: bool,
    pub proxy: Option<String>,
    pub client_cert: Option<ClientCert>,
    pub spill_bytes: u64,
    /// Decode compressed bodies: `UserSettings.http.decompress`, not a settings layer.
    #[serde(default = "crate::yes")]
    pub decompress: bool,
}

impl RequestSettings {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Layer `child` over `self`; every value set in `child` wins (unknown keys merged, child wins).
    pub fn overlay(&self, child: &RequestSettings) -> RequestSettings {
        let mut extra = self.extra.clone();
        extra.extend(child.extra.clone());
        RequestSettings {
            timeout_ms: child.timeout_ms.or(self.timeout_ms),
            follow_redirects: child.follow_redirects.or(self.follow_redirects),
            max_redirects: child.max_redirects.or(self.max_redirects),
            verify_tls: child.verify_tls.or(self.verify_tls),
            proxy: child.proxy.clone().or_else(|| self.proxy.clone()),
            client_cert: child
                .client_cert
                .clone()
                .or_else(|| self.client_cert.clone()),
            spill_bytes: child.spill_bytes.or(self.spill_bytes),
            extra,
        }
    }

    /// Fill unset values with the single default set.
    pub fn effective(&self) -> EffectiveSettings {
        EffectiveSettings {
            timeout_ms: self.timeout_ms.unwrap_or(0),
            follow_redirects: self.follow_redirects.unwrap_or(true),
            max_redirects: self.max_redirects.unwrap_or(10),
            verify_tls: self.verify_tls.unwrap_or(true),
            proxy: self.proxy.clone(),
            client_cert: self.client_cert.clone(),
            spill_bytes: self.spill_bytes.unwrap_or(10 * 1024 * 1024),
            decompress: true,
        }
    }
}

impl Default for EffectiveSettings {
    fn default() -> Self {
        RequestSettings::default().effective()
    }
}
