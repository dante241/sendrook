//! Transport options of a send: trusted CAs, proxy, client certificates and the
//! clock/entropy of per-hop auth.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use sendrook_http::{
    HopClock, HopEntropy, ProxyConfig, ProxyResolver, ResolvedClientCert, SendOptions, resolver,
};
use sendrook_model::{Id, NetworkSettings, SecretScope, UserSettings};

use crate::{Engine, EngineError};
use sendrook_storage::{SecretStore, secret_key};

/// Proxy resolver and client certificates built from the last network settings seen, so
/// PAC and system-proxy state outlive one send and the secret store is read again only
/// when the settings, the workspace or its `vars_revision` (bumped by `secret_set`) change.
#[derive(Default)]
pub(crate) struct NetworkCache(Mutex<Option<Arc<Built>>>);

impl NetworkCache {
    /// Forgets the built settings, with the proxy resolver and its OS watcher.
    pub(crate) fn clear(&self) {
        let built = self.0.lock().unwrap_or_else(PoisonError::into_inner).take();
        drop(built);
    }
}

struct Built {
    /// Workspace root whose secret store was read, and its `vars_revision` then.
    root: PathBuf,
    vars_revision: u64,
    network: NetworkSettings,
    proxy: Arc<dyn ProxyResolver>,
    client_certs: Vec<ResolvedClientCert>,
}

impl Engine {
    /// The [`SendOptions`] of a send under `user` settings. `SharedOptions.network`,
    /// when set, replaces `user.network` and `user.ca_cert_path` entirely.
    pub async fn send_options_for(&self, user: &UserSettings) -> Result<SendOptions, EngineError> {
        send_options(self, user).await
    }
}

/// The [`SendOptions`] of a send under `user` settings. `SharedOptions.network`, when
/// set, replaces `user.network` and `user.ca_cert_path` entirely.
pub(crate) async fn send_options(
    engine: &Engine,
    user: &UserSettings,
) -> Result<SendOptions, EngineError> {
    let shared = &engine.shared.options;
    let (network, legacy_ca) = match &shared.network {
        Some(n) => (n, None),
        None => (&user.network, user.ca_cert_path.as_ref()),
    };
    let built = built(engine, network).await?;
    Ok(SendOptions {
        extra_roots: legacy_ca
            .into_iter()
            .chain(&network.ca_cert_paths)
            .map(PathBuf::from)
            .collect(),
        proxy: Some(shared.proxy_resolver.clone().unwrap_or(built.proxy.clone())),
        client_certs: built.client_certs.clone(),
        default_client_cert: user.defaults.client_cert.clone(),
        auth_clock: shared.auth_clock.clone().map(HopClock),
        auth_cnonce: shared
            .auth_entropy
            .clone()
            .map(|e| HopEntropy(Arc::new(move || hex(&e(16))))),
        tls: Arc::clone(&engine.shared.tls),
        ..SendOptions::default()
    })
}

/// The cached [`Built`] for `network`, rebuilt (secret lookups on the blocking pool)
/// when it was built for other settings, another root or another `vars_revision`.
async fn built(engine: &Engine, network: &NetworkSettings) -> Result<Arc<Built>, EngineError> {
    let (root, vars_revision) = {
        let s = engine.session().await?;
        (s.root.clone(), s.vars_revision)
    };
    let cache = &engine.shared.network.0;
    if let Some(b) = cache
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        && b.network == *network
        && b.root == root
        && b.vars_revision == vars_revision
    {
        return Ok(b.clone());
    }
    let store = engine.secret_store(&root);
    let injected = engine.shared.options.proxy_resolver.is_some();
    let net = network.clone();
    let (proxy, client_certs) = engine
        .blocking(move || build(&*store, &net, injected))
        .await??;
    let built = Arc::new(Built {
        root,
        vars_revision,
        network: network.clone(),
        proxy,
        client_certs,
    });
    *cache.lock().unwrap_or_else(PoisonError::into_inner) = Some(built.clone());
    Ok(built)
}

/// Blocking: the proxy resolver (password read unless a resolver is injected) and the
/// client-cert rules with their PKCS#12 passphrases read from `store`.
fn build(
    store: &dyn SecretStore,
    network: &NetworkSettings,
    injected: bool,
) -> Result<(Arc<dyn ProxyResolver>, Vec<ResolvedClientCert>), EngineError> {
    let proxy_password = match network.proxy_url.as_deref().and_then(user_only_host) {
        Some(host) if !injected => store.get(&app_key(SecretScope::Proxy { host }, "password"))?,
        _ => None,
    };
    let proxy = resolver(ProxyConfig {
        mode: network.proxy_mode,
        proxy_url: network.proxy_url.clone(),
        proxy_password,
        no_proxy: network.no_proxy.clone(),
        pac_url: network.pac_url.clone(),
        env: None,
    });
    let client_certs = network
        .client_certs
        .iter()
        .map(|rule| {
            let cert_path = PathBuf::from(&rule.cert_path);
            let passphrase = if is_pkcs12(&cert_path) {
                store.get(&app_key(
                    SecretScope::ClientCert {
                        host: rule.host.clone(),
                    },
                    "passphrase",
                ))?
            } else {
                None
            };
            Ok(ResolvedClientCert {
                host: rule.host.clone(),
                cert_path,
                key_path: rule.key_path.as_ref().map(PathBuf::from),
                passphrase,
            })
        })
        .collect::<Result<_, EngineError>>()?;
    Ok((proxy, client_certs))
}

/// Store key of a machine secret (`sendrook/app/<kind>/<host>`; no workspace part).
fn app_key(scope: SecretScope, key: &str) -> String {
    secret_key(&Id::new(), &scope, key)
}

/// Host of a proxy URL carrying a username but no password (`http://u@host:port`).
fn user_only_host(url: &str) -> Option<String> {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let (userinfo, hostport) = authority.rsplit_once('@')?;
    if userinfo.is_empty() || userinfo.contains(':') {
        return None;
    }
    let host = match hostport.strip_prefix('[') {
        Some(v6) => v6.split(']').next().unwrap_or_default(),
        None => hostport.split(':').next().unwrap_or_default(),
    };
    (!host.is_empty()).then(|| host.to_ascii_lowercase())
}

fn is_pkcs12(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("p12") || e.eq_ignore_ascii_case("pfx"))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}
