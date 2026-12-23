//! Proxy routing: which proxies (in failover order) a request URL goes through.
//!
//! Modes: Off (direct), Env (`HTTP(S)_PROXY`/`ALL_PROXY`/`NO_PROXY`), System (OS settings
//! through `proxy-watch`), Manual (`proxy_url` + `no_proxy`) and Pac (script fetched
//! DIRECT, evaluated in QuickJS). A PAC failure is `http.pac`, never a silent DIRECT.
//! Windows "Automatically detect settings" (WPAD, on by default) is resolved by WinHTTP
//! as browsers do: a network announcing no script goes direct.
//! Debug output never shows proxy credentials.

use std::collections::HashMap;
use std::fmt;
use std::future::Future;
use std::net::IpAddr;
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use proxy_watch::pac::{PacPolicy, PacScript};
use proxy_watch::{IpNet, ProxyStep, ProxyWatcher};
use sendrook_model::{ProxyMode, RequestSettings, ResolvedBody, ResolvedRequest, ResponseBody};
use tokio::sync::OnceCell;
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::connect::without_userinfo;
use crate::{HttpError, Outcome, SendOptions};

/// A PAC download (DIRECT) gives up after this long.
const PAC_FETCH_TIMEOUT_MS: u64 = 10_000;
/// A PAC script run is interrupted after this long.
const PAC_EVAL_TIMEOUT: Duration = Duration::from_secs(2);
/// A downloaded PAC script is reused for this long.
const PAC_CACHE_TTL: Duration = Duration::from_secs(600);

type RouteFuture<'a> =
    Pin<Box<dyn Future<Output = Result<Vec<ProxyRoute>, HttpError>> + Send + 'a>>;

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
        ProxyMode::System => Arc::new(SystemProxyResolver {
            cfg,
            watcher: OnceCell::new(),
            pac: PacCache::default(),
            #[cfg(windows)]
            winhttp: OnceCell::new(),
        }),
        ProxyMode::Off | ProxyMode::Manual | ProxyMode::Pac => Arc::new(SettingsProxyResolver {
            cfg,
            pac: PacCache::default(),
        }),
    }
}

/// Whether `host:port` is listed in the NO_PROXY `list` (comma or space separated):
/// `*` = every host; `.example.com` / `*.example.com` / `example.com` = the domain and its
/// subdomains; an IP address or CIDR (`10.0.0.0/8`); `host:port` = that port only.
pub fn no_proxy_matches(list: &str, host: &str, port: u16) -> bool {
    let host = host
        .trim_start_matches('[')
        .trim_end_matches(']')
        .trim_end_matches('.')
        .to_ascii_lowercase();
    let ip = host.parse::<IpAddr>().ok();
    list.split(|c: char| c == ',' || c.is_whitespace())
        .filter(|entry| !entry.is_empty())
        .any(|entry| no_proxy_entry_matches(&entry.to_ascii_lowercase(), &host, ip, port))
}

fn no_proxy_entry_matches(entry: &str, host: &str, ip: Option<IpAddr>, port: u16) -> bool {
    if entry == "*" {
        return true;
    }
    if let Ok(net) = entry.parse::<IpNet>() {
        return ip.is_some_and(|ip| net.contains(&ip));
    }
    if let Ok(entry_ip) = entry.parse::<IpAddr>() {
        return ip == Some(entry_ip);
    }
    let (name, entry_port) = split_port(entry);
    if entry_port.is_some_and(|p| p != port) {
        return false;
    }
    if let Ok(entry_ip) = name.parse::<IpAddr>() {
        return ip == Some(entry_ip);
    }
    let name = name
        .trim_start_matches("*.")
        .trim_start_matches('.')
        .trim_end_matches('.');
    !name.is_empty()
        && (host == name
            || host
                .strip_suffix(name)
                .is_some_and(|rest| rest.ends_with('.')))
}

/// `host:port` / `[v6]:port` → (host, port); anything else has no port.
fn split_port(entry: &str) -> (&str, Option<u16>) {
    if let Some(rest) = entry.strip_prefix('[') {
        return match rest.split_once(']') {
            Some((host, tail)) => (host, tail.strip_prefix(':').and_then(|p| p.parse().ok())),
            None => (entry, None),
        };
    }
    match entry.rsplit_once(':') {
        Some((host, port)) if !host.contains(':') => match port.parse() {
            Ok(port) => (host, Some(port)),
            Err(_) => (entry, None),
        },
        _ => (entry, None),
    }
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

/// The operating system's proxy settings, followed by a `proxy-watch` watcher started on
/// first use; where the OS has no store to read, the environment variables.
pub struct SystemProxyResolver {
    cfg: ProxyConfig,
    /// `Mutex`: the macOS watcher is `Send` but not `Sync`.
    watcher: OnceCell<Option<Mutex<ProxyWatcher>>>,
    pac: PacCache,
    /// WinHTTP session doing WPAD discovery, opened on first auto-detect.
    #[cfg(windows)]
    winhttp: OnceCell<Option<Arc<proxy_watch::pac::WinHttpPacResolver>>>,
}

/// Off, Manual and Pac: everything comes from the user settings.
struct SettingsProxyResolver {
    cfg: ProxyConfig,
    pac: PacCache,
}

impl ProxyResolver for EnvProxyResolver {
    fn route<'a>(&'a self, url: &'a Url) -> RouteFuture<'a> {
        Box::pin(async move { env_routes(&self.cfg, url) })
    }
}

impl ProxyResolver for SystemProxyResolver {
    fn route<'a>(&'a self, url: &'a Url) -> RouteFuture<'a> {
        Box::pin(async move {
            let watcher = self
                .watcher
                .get_or_init(|| async {
                    // Reading the OS store can block for seconds (macOS).
                    tokio::task::spawn_blocking(|| ProxyWatcher::new().ok().map(Mutex::new))
                        .await
                        .ok()
                        .flatten()
                })
                .await;
            let Some(watcher) = watcher else {
                return env_routes(&self.cfg, url);
            };
            let config = (watcher.lock())
                .unwrap_or_else(PoisonError::into_inner)
                .current_shared();
            if let proxy_watch::ProxyMode::Pac { url: pac_url, .. } = &config.effective {
                return pac_routes(&self.pac, pac_url, url).await;
            }
            #[cfg(windows)]
            if matches!(config.effective, proxy_watch::ProxyMode::WpadAutoDetect) {
                return self.wpad_routes(config, url).await;
            }
            let target = url.clone();
            let steps = tokio::task::spawn_blocking(move || {
                proxy_watch::resolve_with_pac(&config, &target, None, &pac_policy())
            })
            .await
            .map_err(|e| HttpError::Proxy(e.to_string()))?
            .map_err(|e| HttpError::Proxy(format!("system proxy settings: {e}")))?;
            routes_from_steps(&steps).ok_or_else(|| {
                HttpError::Proxy("system proxy settings name no usable proxy".into())
            })
        })
    }
}

#[cfg(windows)]
impl SystemProxyResolver {
    /// Routes of `url` under auto-detect: WinHTTP finds the script (DHCP, then
    /// `wpad.<domain>`) and runs it; no script on the network is DIRECT.
    async fn wpad_routes(
        &self,
        config: Arc<proxy_watch::ProxyConfig>,
        url: &Url,
    ) -> Result<Vec<ProxyRoute>, HttpError> {
        let resolver = self
            .winhttp
            .get_or_init(|| async {
                tokio::task::spawn_blocking(|| {
                    proxy_watch::pac::WinHttpPacResolver::new()
                        .ok()
                        .map(|r| Arc::new(r.with_wpad(true)))
                })
                .await
                .ok()
                .flatten()
            })
            .await
            .clone()
            .ok_or_else(|| {
                HttpError::Proxy("system proxy settings: WinHTTP is unavailable".into())
            })?;
        let target = url.clone();
        let steps = tokio::task::spawn_blocking(move || resolver.resolve_config(&config, &target))
            .await
            .map_err(|e| HttpError::Proxy(e.to_string()))?
            .map_err(|e| HttpError::Proxy(format!("system proxy settings: {e}")))?;
        routes_from_steps(&steps)
            .ok_or_else(|| HttpError::Proxy("system proxy settings name no usable proxy".into()))
    }
}

impl ProxyResolver for SettingsProxyResolver {
    fn route<'a>(&'a self, url: &'a Url) -> RouteFuture<'a> {
        Box::pin(async move {
            let cfg = &self.cfg;
            match cfg.mode {
                ProxyMode::Off => Ok(vec![ProxyRoute::Direct]),
                ProxyMode::Pac => {
                    let pac_url = (cfg.pac_url.as_deref())
                        .ok_or_else(|| HttpError::Pac("no PAC URL configured".into()))?;
                    let pac_url = Url::parse(pac_url.trim())
                        .map_err(|e| HttpError::Pac(format!("invalid PAC URL: {e}")))?;
                    pac_routes(&self.pac, &pac_url, url).await
                }
                _ => manual_routes(
                    cfg.proxy_url.as_deref(),
                    cfg.proxy_password.as_deref(),
                    &cfg.no_proxy,
                    url,
                ),
            }
        })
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

impl fmt::Debug for SettingsProxyResolver {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        debug_resolver(f, "SettingsProxyResolver", &self.cfg)
    }
}

/// The route for an explicit proxy URL (`http://`, `socks5://`, `socks5h://`; no scheme =
/// `http://`). `password` completes a URL that carries only a username.
pub(crate) fn proxy_route(raw: &str, password: Option<&str>) -> Result<ProxyRoute, HttpError> {
    let raw = raw.trim();
    let parsed = if raw.contains("://") {
        Url::parse(raw)
    } else {
        Url::parse(&format!("http://{raw}"))
    };
    let mut url = parsed.map_err(|e| HttpError::Proxy(format!("invalid proxy URL: {e}")))?;
    if let Some(password) = password
        && !url.username().is_empty()
        && url.password().is_none()
    {
        // Only fails for URLs that cannot carry userinfo, and this one has a username.
        let _ = url.set_password(Some(password));
    }
    match url.scheme() {
        "http" => Ok(ProxyRoute::Http(url)),
        "socks5" | "socks5h" => Ok(ProxyRoute::Socks5(url)),
        other => Err(HttpError::Proxy(format!(
            "{}: unsupported proxy scheme {other}",
            without_userinfo(&url)
        ))),
    }
}

/// One proxy for every URL except those `no_proxy` lists; no proxy = DIRECT.
fn manual_routes(
    proxy_url: Option<&str>,
    password: Option<&str>,
    no_proxy: &str,
    url: &Url,
) -> Result<Vec<ProxyRoute>, HttpError> {
    let Some(proxy_url) = proxy_url.filter(|p| !p.trim().is_empty()) else {
        return Ok(vec![ProxyRoute::Direct]);
    };
    let host = url.host_str().unwrap_or_default();
    let port = url.port_or_known_default().unwrap_or(0);
    if no_proxy_matches(no_proxy, host, port) {
        return Ok(vec![ProxyRoute::Direct]);
    }
    Ok(vec![proxy_route(proxy_url, password)?])
}

/// The scheme's variable (`https_proxy` for https, else `http_proxy`), then `all_proxy`;
/// each name lowercase first, then uppercase.
fn env_routes(cfg: &ProxyConfig, url: &Url) -> Result<Vec<ProxyRoute>, HttpError> {
    let var = |name: &str| {
        [name.to_owned(), name.to_ascii_uppercase()]
            .into_iter()
            .find_map(|name| match &cfg.env {
                Some(env) => env.get(&name).cloned(),
                None => std::env::var(&name).ok(),
            })
            .filter(|value| !value.trim().is_empty())
    };
    let scheme_var = if url.scheme() == "https" {
        "https_proxy"
    } else {
        "http_proxy"
    };
    let proxy_url = var(scheme_var).or_else(|| var("all_proxy"));
    let no_proxy = var("no_proxy").unwrap_or_default();
    manual_routes(proxy_url.as_deref(), None, &no_proxy, url)
}

fn pac_policy() -> PacPolicy {
    PacPolicy::new().with_timeout(Some(PAC_EVAL_TIMEOUT))
}

/// Runs the PAC script at `pac_url` for `url`.
async fn pac_routes(
    cache: &PacCache,
    pac_url: &Url,
    url: &Url,
) -> Result<Vec<ProxyRoute>, HttpError> {
    let source = cache.script(pac_url).await?;
    let target = url.clone();
    let steps = tokio::task::spawn_blocking(move || {
        proxy_watch::pac::evaluate(&PacScript::new(source), &target, &pac_policy())
    })
    .await
    .map_err(|e| HttpError::Pac(e.to_string()))?
    .map_err(|e| HttpError::Pac(format!("{}: {e}", masked_url(pac_url))))?;
    routes_from_steps(&steps)
        .ok_or_else(|| HttpError::Pac(format!("{}: no usable route", masked_url(pac_url))))
}

/// `None` when no step is usable. HTTPS proxies are skipped; SOCKS (v4 in PAC) is tried
/// as SOCKS5, the only SOCKS client here.
fn routes_from_steps(steps: &[ProxyStep]) -> Option<Vec<ProxyRoute>> {
    let routes: Vec<_> = (steps.iter())
        .filter_map(|step| match step {
            ProxyStep::Direct => Some(ProxyRoute::Direct),
            ProxyStep::Http(_) => step.to_url().map(ProxyRoute::Http),
            ProxyStep::Socks4(_) | ProxyStep::Socks5(_) => step.to_url().map(ProxyRoute::Socks5),
            _ => None,
        })
        .collect();
    (!routes.is_empty()).then_some(routes)
}

/// The last downloaded PAC script, reused for [`PAC_CACHE_TTL`].
#[derive(Default)]
struct PacCache(Mutex<Option<(Url, Instant, String)>>);

impl PacCache {
    async fn script(&self, pac_url: &Url) -> Result<String, HttpError> {
        if let Some((url, at, source)) = &*self.0.lock().unwrap_or_else(PoisonError::into_inner)
            && url == pac_url
            && at.elapsed() < PAC_CACHE_TTL
        {
            return Ok(source.clone());
        }
        let source = fetch_pac(pac_url).await?;
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) =
            Some((pac_url.clone(), Instant::now(), source.clone()));
        Ok(source)
    }
}

/// `file://` read from disk; `http(s)://` fetched DIRECT (TLS verified).
async fn fetch_pac(pac_url: &Url) -> Result<String, HttpError> {
    let shown = masked_url(pac_url);
    let fail = |message: String| HttpError::Pac(format!("{shown}: {message}"));
    let bytes = match pac_url.scheme() {
        "file" => {
            let path = (pac_url.to_file_path()).map_err(|()| fail("not a local path".into()))?;
            tokio::fs::read(&path)
                .await
                .map_err(|e| fail(e.to_string()))?
        }
        "http" | "https" => {
            let mut settings = RequestSettings::default().effective();
            settings.timeout_ms = PAC_FETCH_TIMEOUT_MS;
            settings.proxy = None;
            let req = ResolvedRequest {
                method: "GET".into(),
                url: pac_url.to_string(),
                params: Vec::new(),
                headers: Vec::new(),
                disabled_auto_headers: Vec::new(),
                body: ResolvedBody::None,
                settings,
                auth: Default::default(),
            };
            let outcome = crate::send(&req, &SendOptions::default(), CancellationToken::new())
                .await
                .map_err(|e| fail(e.to_string()))?;
            let Outcome::Completed { response, .. } = outcome else {
                return Err(fail("cancelled".into()));
            };
            if !(200..300).contains(&response.status) {
                return Err(fail(format!("status {}", response.status)));
            }
            match response.body {
                ResponseBody::Memory(bytes) => bytes,
                ResponseBody::File(path) => tokio::fs::read(&path)
                    .await
                    .map_err(|e| fail(e.to_string()))?,
            }
        }
        other => return Err(fail(format!("unsupported PAC URL scheme {other}"))),
    };
    String::from_utf8(bytes).map_err(|_| fail("not UTF-8".into()))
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
