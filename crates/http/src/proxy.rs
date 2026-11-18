//! Proxy routing: which proxies (in failover order) a request URL goes through.
//!
//! Surface frozen in M3B T3; mode-specific resolution (env, system, manual, PAC) and
//! NO_PROXY matching land with T8. Debug output never shows proxy credentials (AR-72).

use std::collections::HashMap;
use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use sendrook_model::ProxyMode;
use url::Url;

use crate::HttpError;
use crate::connect::without_userinfo;

/// One way to reach the origin.
#[derive(Clone, PartialEq, Eq)]
pub enum ProxyRoute {
    Direct,
    Http(Url),
    Socks5(Url),
}

impl fmt::Debug for ProxyRoute {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Direct => f.write_str("Direct"),
            Self::Http(url) => f.debug_tuple("Http").field(&masked_url(url)).finish(),
            Self::Socks5(url) => f.debug_tuple("Socks5").field(&masked_url(url)).finish(),
        }
    }
}

/// Picks the routes for a URL, in the order they are tried.
pub trait ProxyResolver: Send + Sync + fmt::Debug {
    fn route<'a>(
        &'a self,
        url: &'a Url,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<ProxyRoute>, HttpError>> + Send + 'a>>;
}

#[derive(Clone, Default)]
pub struct ProxyConfig {
    pub mode: ProxyMode,
    /// May carry `user[:pass]@`.
    pub proxy_url: Option<String>,
    /// Used when `proxy_url` carries only a username.
    pub proxy_password: Option<String>,
    /// Comma-separated hosts/domains/CIDRs that bypass the proxy.
    pub no_proxy: String,
    pub pac_url: Option<String>,
    /// `None` = the process environment (CLI only).
    pub env: Option<HashMap<String, String>>,
}

impl fmt::Debug for ProxyConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ProxyConfig")
            .field("mode", &self.mode)
            .field("proxy_url", &self.proxy_url.as_deref().map(masked))
            .field(
                "proxy_password",
                &self.proxy_password.as_ref().map(|_| "***"),
            )
            .field("no_proxy", &self.no_proxy)
            .field("pac_url", &self.pac_url.as_deref().map(masked))
            // Variable values can carry proxy credentials: names only.
            .field(
                "env",
                &self.env.as_ref().map(|env| env.keys().collect::<Vec<_>>()),
            )
            .finish()
    }
}

/// The resolver for `cfg.mode`.
pub fn resolver(cfg: ProxyConfig) -> Arc<dyn ProxyResolver> {
    match cfg.mode {
        ProxyMode::Env => Arc::new(EnvProxyResolver { cfg }),
        _ => Arc::new(SystemProxyResolver { cfg }),
    }
}

/// Whether `host:port` is listed in the comma-separated NO_PROXY `list`.
pub fn no_proxy_matches(_list: &str, _host: &str, _port: u16) -> bool {
    false
}

/// Whether `host:port` matches a client-certificate host `pattern`.
pub fn host_matches(pattern: &str, host: &str, port: u16) -> bool {
    let pattern = pattern.trim();
    // `name:port` / `[v6]:port`; a bare IPv6 literal has several colons and no port.
    let (name, want_port) = match pattern.rsplit_once(':') {
        Some((name, p)) if !name.contains(':') || name.ends_with(']') => match p.parse::<u16>() {
            Ok(p) => (name, Some(p)),
            Err(_) => return false,
        },
        _ => (pattern, None),
    };
    if want_port.is_some_and(|p| p != port) {
        return false;
    }
    let bare = |h: &str| {
        h.trim_start_matches('[')
            .trim_end_matches(']')
            .to_ascii_lowercase()
    };
    let (name, host) = (bare(name), bare(host));
    match name.strip_prefix("*.") {
        // `*.corp.com` covers any depth below `corp.com`, never `corp.com` itself.
        Some(suffix) => host
            .strip_suffix(suffix)
            .and_then(|rest| rest.strip_suffix('.'))
            .is_some_and(|label| !label.is_empty()),
        None => !name.is_empty() && name == host,
    }
}

/// `HTTP_PROXY`/`HTTPS_PROXY`/`ALL_PROXY`/`NO_PROXY` from `cfg.env` or the process.
pub struct EnvProxyResolver {
    cfg: ProxyConfig,
}

/// The operating system's proxy settings.
pub struct SystemProxyResolver {
    cfg: ProxyConfig,
}

impl ProxyResolver for EnvProxyResolver {
    fn route<'a>(
        &'a self,
        _url: &'a Url,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<ProxyRoute>, HttpError>> + Send + 'a>> {
        Box::pin(async { Ok(vec![ProxyRoute::Direct]) })
    }
}

impl ProxyResolver for SystemProxyResolver {
    fn route<'a>(
        &'a self,
        _url: &'a Url,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<ProxyRoute>, HttpError>> + Send + 'a>> {
        Box::pin(async { Ok(vec![ProxyRoute::Direct]) })
    }
}

impl fmt::Debug for EnvProxyResolver {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        debug_resolver(f, "EnvProxyResolver", &self.cfg)
    }
}

impl fmt::Debug for SystemProxyResolver {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        debug_resolver(f, "SystemProxyResolver", &self.cfg)
    }
}

/// Mode and URLs only (credentials replaced).
fn debug_resolver(f: &mut fmt::Formatter<'_>, name: &str, cfg: &ProxyConfig) -> fmt::Result {
    f.debug_struct(name)
        .field("mode", &cfg.mode)
        .field("proxy_url", &cfg.proxy_url.as_deref().map(masked))
        .field("pac_url", &cfg.pac_url.as_deref().map(masked))
        .finish()
}

/// `url` with any userinfo shown as `***` (`http://***@host:port/`); unparsable = `***`.
fn masked(url: &str) -> String {
    Url::parse(url).map_or_else(|_| "***".to_owned(), |url| masked_url(&url))
}

fn masked_url(url: &Url) -> String {
    let mut shown = without_userinfo(url);
    if !url.username().is_empty() || url.password().is_some() {
        // Only fails for URLs that cannot carry userinfo, which then have none.
        let _ = shown.set_username("***");
    }
    shown.to_string()
}
