//! AC-17 (proxy: manual, NO_PROXY, PAC, per-request override, proxy auth, settings,
//! Debug masking) and AC-18 (extra CAs, host client-cert rules, PKCS#12, priority,
//! redirects, Debug masking). Proxies, PAC hosts and TLS servers are local.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use sendrook_engine::SharedOptions;
use sendrook_http::{
    ProxyConfig, ResolvedClientCert, SendOptions, host_matches, no_proxy_matches, resolver,
};
use sendrook_model::{
    ClientCert, HostClientCert, Item, NetworkSettings, ProxyMode, Request, RequestSettings,
    SecretScope, UserSettings, Workspace,
};
use sendrook_storage::secret_key;

use crate::m3b::common::*;
use crate::m3b::secrets::dump_err;

fn ws_of(reqs: Vec<Request>) -> Workspace {
    workspace(vec![collection(
        "C",
        reqs.into_iter().map(Item::Request).collect(),
    )])
}

fn net_opts(st: &Arc<sendrook_storage::MemoryStore>, network: NetworkSettings) -> SharedOptions {
    SharedOptions {
        network: Some(network),
        ..opts(st)
    }
}

fn manual(proxy_url: &str, no_proxy: &str) -> NetworkSettings {
    NetworkSettings {
        proxy_mode: ProxyMode::Manual,
        proxy_url: Some(proxy_url.into()),
        no_proxy: no_proxy.into(),
        ..Default::default()
    }
}

fn off() -> NetworkSettings {
    NetworkSettings {
        proxy_mode: ProxyMode::Off,
        ..Default::default()
    }
}

fn get(name: &str, url: &str) -> Request {
    request(name, "GET", url)
}

fn port_of(base: &str) -> u16 {
    base.rsplit(':')
        .next()
        .unwrap()
        .trim_end_matches('/')
        .parse()
        .unwrap()
}

fn write_pem(dir: &Path, name: &str, pem: &str) -> String {
    let p = dir.join(name);
    std::fs::write(&p, pem).unwrap();
    p.display().to_string()
}

async fn set_user(fx: &Fx, settings: UserSettings) {
    let rev = fx.engine.user_settings_snapshot().revision;
    fx.engine.set_user_settings_checked(settings, rev).unwrap();
}

// ---------------------------------------------------------------- AC-17

#[tokio::test]
async fn ac17_a_manual_proxy_with_no_proxy_localhost() {
    let srv = serve_ok();
    let px = proxy(None);
    let port = port_of(&srv.base);
    let via = get("Via", &format!("http://127.0.0.1:{port}/a"));
    let local = get("Local", &format!("http://localhost:{port}/b"));
    let fx = open(
        &ws_of(vec![via.clone(), local.clone()]),
        net_opts(&store(), manual(&px.url, "localhost")),
    )
    .await;
    let _ = fx.ok(via.id).await;
    assert_eq!(px.count(), 1);
    assert!(
        px.log()[0].target.starts_with("http://127.0.0.1:"),
        "{:?}",
        px.log()[0].target
    );
    let _ = fx.ok(local.id).await;
    assert_eq!(px.count(), 1, "localhost bypasses the proxy");
    assert_eq!(srv.count(), 2);
}

#[test]
fn ac17_b_no_proxy_matcher() {
    assert!(no_proxy_matches(".example.com", "a.example.com", 80));
    assert!(no_proxy_matches(".example.com", "example.com", 80));
    assert!(!no_proxy_matches(".example.com", "notexample.com", 80));
    assert!(no_proxy_matches("10.0.0.0/8", "10.1.2.3", 80));
    assert!(!no_proxy_matches("10.0.0.0/8", "11.1.2.3", 80));
    assert!(no_proxy_matches("*", "anything.test", 443));
    assert!(no_proxy_matches("host:8080", "host", 8080));
    assert!(!no_proxy_matches("host:8080", "host", 80));
    assert!(no_proxy_matches("a.test, host:8080", "a.test", 1));
}

const PAC_FAILOVER: &str =
    r#"function FindProxyForURL(u,h){return "PROXY 127.0.0.1:P1; PROXY 127.0.0.1:P2; DIRECT";}"#;

fn pac_net(pac_url: &str) -> NetworkSettings {
    NetworkSettings {
        proxy_mode: ProxyMode::Pac,
        pac_url: Some(pac_url.into()),
        ..Default::default()
    }
}

#[tokio::test]
async fn ac17_c_pac_file_and_http_fail_over_to_second_proxy() {
    let p1 = port_of(&dead_base());
    let srv = serve_ok();
    let target = get("T", &format!("{}/x", srv.base));
    for kind in ["file", "http"] {
        let p2 = proxy(None);
        let pac = PAC_FAILOVER
            .replace("P1", &p1.to_string())
            .replace("P2", &p2.port.to_string());
        let dir = tempfile::tempdir().unwrap();
        let pac_srv = {
            let pac = pac.clone();
            serve(move |_| {
                Reply::new(200, pac.clone())
                    .header("Content-Type", "application/x-ns-proxy-autoconfig")
            })
        };
        let url = match kind {
            "file" => {
                let p = dir.path().join("proxy.pac");
                std::fs::write(&p, &pac).unwrap();
                format!("file://{}", p.display())
            }
            _ => format!("{}/proxy.pac", pac_srv.base),
        };
        let fx = open(
            &ws_of(vec![target.clone()]),
            net_opts(&store(), pac_net(&url)),
        )
        .await;
        let _ = fx.ok(target.id).await;
        assert_eq!(p2.count(), 1, "{kind}: via P2");
    }
}

#[tokio::test]
async fn ac17_d_broken_or_missing_or_endless_pac_is_http_pac() {
    let srv = serve_ok();
    let target = get("T", &format!("{}/x", srv.base));
    let broken = serve(|h| match h.path() {
        "/syntax.pac" => Reply::new(200, "function FindProxyForURL(u,h){ return ("),
        "/loop.pac" => Reply::new(200, "function FindProxyForURL(u,h){ while(true){} }"),
        _ => Reply::new(404, "nope"),
    });
    for (path, bound) in [
        ("/syntax.pac", None),
        ("/missing.pac", None),
        ("/loop.pac", Some(Duration::from_millis(5500))),
    ] {
        let fx = open(
            &ws_of(vec![target.clone()]),
            net_opts(&store(), pac_net(&format!("{}{path}", broken.base))),
        )
        .await;
        let t0 = Instant::now();
        assert_eq!(err_code(fx.send(target.id).await), "http.pac", "{path}");
        if let Some(b) = bound {
            assert!(t0.elapsed() <= b, "{path} took {:?}", t0.elapsed());
        }
    }
    assert_eq!(srv.count(), 0, "never DIRECT on PAC failure");
}

#[tokio::test]
async fn ac17_e_request_proxy_setting_beats_resolver() {
    let srv = serve_ok();
    let (p1, p2) = (proxy(None), proxy(None));
    let mut direct = get("Direct", &format!("{}/d", srv.base));
    direct.settings.proxy = Some("direct".into());
    let mut tree = get("Tree", &format!("{}/t", srv.base));
    tree.settings.proxy = Some(p2.url.clone());
    let fx = open(
        &ws_of(vec![direct.clone(), tree.clone()]),
        net_opts(&store(), manual(&p1.url, "")),
    )
    .await;
    let _ = fx.ok(direct.id).await;
    assert_eq!(p1.count(), 0);
    assert_eq!(srv.count(), 1);
    let _ = fx.ok(tree.id).await;
    assert_eq!((p1.count(), p2.count()), (0, 1));
}

#[tokio::test]
async fn ac17_f_proxy_basic_auth_connect_and_absolute_form() {
    const WANT: &str = "Basic dTpw";
    let ca1 = ca("Proxy CA");
    let tls = tls_server(&ca1, None).await;
    let http = serve_ok();
    let dir = tempfile::tempdir().unwrap();
    let ca_path = write_pem(dir.path(), "ca.pem", &ca1.pem);
    let px = proxy(Some(WANT));
    let authed = format!("http://u:p@127.0.0.1:{}", px.port);
    let h = get("H", &format!("{}/plain", http.base));
    let s = get("S", &format!("https://127.0.0.1:{}/tls", tls.port));
    let net = NetworkSettings {
        ca_cert_paths: vec![ca_path.clone()],
        ..manual(&authed, "")
    };
    let fx = open(&ws_of(vec![h.clone(), s.clone()]), net_opts(&store(), net)).await;
    let _ = fx.ok(h.id).await;
    let _ = fx.ok(s.id).await;
    let log = px.log();
    let abs = log
        .iter()
        .find(|l| l.method == "GET")
        .expect("absolute-form");
    assert!(abs.target.starts_with("http://"), "{}", abs.target);
    assert_eq!(abs.proxy_authorization.as_deref(), Some(WANT));
    let conn = log.iter().find(|l| l.method == "CONNECT").expect("CONNECT");
    assert_eq!(conn.proxy_authorization.as_deref(), Some(WANT));

    // Wrong password -> 407 -> http.proxy_auth without the password anywhere.
    let bad = format!("http://u:wrongpw9@127.0.0.1:{}", px.port);
    let fx = open(
        &ws_of(vec![h.clone()]),
        net_opts(&store(), manual(&bad, "")),
    )
    .await;
    let err = err_of(fx.send(h.id).await);
    assert_eq!(err.code(), "http.proxy_auth");
    let d = dump_err(&err);
    assert!(!d.contains("wrongpw9"), "{d}");

    // Username-only URL: the password comes from SecretStore scope Proxy{host}.
    let st = store();
    let ws = ws_of(vec![h.clone()]);
    let key = secret_key(
        &ws.id,
        &SecretScope::Proxy {
            host: "127.0.0.1".into(),
        },
        "password",
    );
    assert_eq!(key, "sendrook/app/proxy/127.0.0.1");
    put(&st, &key, "p");
    let user_only = format!("http://u@127.0.0.1:{}", px.port);
    let before = px.count();
    let fx = open(&ws, net_opts(&st, manual(&user_only, ""))).await;
    let _ = fx.ok(h.id).await;
    let hit = &px.log()[before];
    assert_eq!(hit.proxy_authorization.as_deref(), Some(WANT));
}

#[tokio::test]
async fn ac17_g_pac_url_in_workspace_settings_is_extra_and_unused() {
    let s: RequestSettings =
        sendrook_model::from_yaml("pac_url: http://127.0.0.1:1/x.pac\n").unwrap();
    assert!(s.extra.contains_key("pac_url"), "{s:?}");

    let pac_hits = serve(|_| {
        Reply::new(
            200,
            r#"function FindProxyForURL(u,h){return "PROXY 127.0.0.1:1";}"#,
        )
    });
    let srv = serve_ok();
    let r = get("R", &format!("{}/x", srv.base));
    let mut ws = ws_of(vec![r.clone()]);
    ws.settings
        .extra
        .insert("pac_url".into(), format!("{}/x.pac", pac_hits.base).into());
    let fx = open(&ws, net_opts(&store(), off())).await;
    let _ = fx.ok(r.id).await;
    assert_eq!(pac_hits.count(), 0);
    assert_eq!(srv.count(), 1);
    assert!(
        text(&fx.path("sendrook.yaml")).contains("pac_url"),
        "kept in extra"
    );
}

#[tokio::test]
async fn ac17_h_resolver_from_user_settings_and_injected_resolver_wins() {
    let srv = serve_ok();
    let px = proxy(None);
    let r = get("R", &format!("{}/x", srv.base));
    let fx = open(&ws_of(vec![r.clone()]), opts(&store())).await;
    set_user(
        &fx,
        UserSettings {
            network: off(),
            ..Default::default()
        },
    )
    .await;
    let _ = fx.ok(r.id).await;
    assert_eq!((px.count(), srv.count()), (0, 1), "mode off -> direct");
    set_user(
        &fx,
        UserSettings {
            network: manual(&px.url, ""),
            ..Default::default()
        },
    )
    .await;
    let _ = fx.ok(r.id).await;
    assert_eq!(px.count(), 1, "next send uses the new manual proxy");

    // Injected resolver beats UserSettings.network.
    let injected = proxy(None);
    let st = store();
    let fx = open(
        &ws_of(vec![r.clone()]),
        SharedOptions {
            proxy_resolver: Some(resolver(ProxyConfig {
                mode: ProxyMode::Manual,
                proxy_url: Some(injected.url.clone()),
                ..Default::default()
            })),
            ..opts(&st)
        },
    )
    .await;
    set_user(
        &fx,
        UserSettings {
            network: off(),
            ..Default::default()
        },
    )
    .await;
    let _ = fx.ok(r.id).await;
    assert_eq!(injected.count(), 1);
}

#[test]
fn ac17_j_debug_never_prints_proxy_passwords() {
    let cfg = ProxyConfig {
        mode: ProxyMode::Manual,
        proxy_url: Some("http://u:pw1@h:3128".into()),
        proxy_password: Some("pw2".into()),
        ..Default::default()
    };
    let res = resolver(cfg.clone());
    let opts = SendOptions {
        proxy: Some(res.clone()),
        ..Default::default()
    };
    for d in [format!("{cfg:?}"), format!("{opts:?}"), format!("{res:?}")] {
        assert!(!d.contains("pw1") && !d.contains("pw2"), "{d}");
    }
    assert!(format!("{cfg:?}").contains("***"));
}

// ---------------------------------------------------------------- AC-18

fn https(name: &str, host: &str, port: u16) -> Request {
    get(name, &format!("https://{host}:{port}/"))
}

#[tokio::test]
async fn ac18_a_two_extra_cas_trusted() {
    let (c1, c2) = (ca("CA one"), ca("CA two"));
    let (s1, s2) = (tls_server(&c1, None).await, tls_server(&c2, None).await);
    let dir = tempfile::tempdir().unwrap();
    let (f1, f2) = (
        write_pem(dir.path(), "1.pem", &c1.pem),
        write_pem(dir.path(), "2.pem", &c2.pem),
    );
    let (r1, r2) = (
        https("One", "localhost", s1.port),
        https("Two", "localhost", s2.port),
    );
    let ws = ws_of(vec![r1.clone(), r2.clone()]);
    let both = NetworkSettings {
        ca_cert_paths: vec![f1.clone(), f2],
        ..off()
    };
    let fx = open(&ws, net_opts(&store(), both)).await;
    let _ = fx.ok(r1.id).await;
    let _ = fx.ok(r2.id).await;

    let one = NetworkSettings {
        ca_cert_paths: vec![f1],
        ..off()
    };
    let fx = open(&ws, net_opts(&store(), one)).await;
    let _ = fx.ok(r1.id).await;
    assert_eq!(err_code(fx.send(r2.id).await), "http.tls");
}

#[tokio::test]
async fn ac18_b_legacy_ca_cert_path_still_trusted() {
    let (c1, c2) = (ca("Legacy CA"), ca("New CA"));
    let (s1, s2) = (tls_server(&c1, None).await, tls_server(&c2, None).await);
    let dir = tempfile::tempdir().unwrap();
    let (f1, f2) = (
        write_pem(dir.path(), "1.pem", &c1.pem),
        write_pem(dir.path(), "2.pem", &c2.pem),
    );
    let (r1, r2) = (
        https("One", "localhost", s1.port),
        https("Two", "localhost", s2.port),
    );
    let fx = open(&ws_of(vec![r1.clone(), r2.clone()]), opts(&store())).await;
    set_user(
        &fx,
        UserSettings {
            ca_cert_path: Some(f1),
            network: NetworkSettings {
                ca_cert_paths: vec![f2],
                ..off()
            },
            ..Default::default()
        },
    )
    .await;
    let _ = fx.ok(r1.id).await;
    let _ = fx.ok(r2.id).await;
}

struct Mtls {
    server_ca: Ca,
    client_ca: Ca,
    dir: tempfile::TempDir,
    ca_path: String,
}

fn mtls() -> Mtls {
    let server_ca = ca("Server CA");
    let client_ca = ca("Client CA");
    let dir = tempfile::tempdir().unwrap();
    let ca_path = write_pem(dir.path(), "server-ca.pem", &server_ca.pem);
    Mtls {
        server_ca,
        client_ca,
        dir,
        ca_path,
    }
}

impl Mtls {
    /// Client leaf as `(cert path, key path)`; `trusted` = signed by the server's client CA.
    fn client(&self, name: &str, trusted: bool) -> (String, String) {
        let other = ca("Untrusted CA");
        let l = leaf(
            if trusted { &self.client_ca } else { &other },
            &[name],
            true,
        );
        (
            write_pem(self.dir.path(), &format!("{name}.crt"), &l.cert_pem),
            write_pem(self.dir.path(), &format!("{name}.key"), &l.key_pem),
        )
    }

    fn net(&self, rules: Vec<HostClientCert>) -> NetworkSettings {
        NetworkSettings {
            ca_cert_paths: vec![self.ca_path.clone()],
            client_certs: rules,
            ..off()
        }
    }
}

fn rule(host: &str, cert: &str, key: Option<&str>) -> HostClientCert {
    HostClientCert {
        host: host.into(),
        cert_path: cert.into(),
        key_path: key.map(str::to_string),
        extra: Default::default(),
    }
}

#[tokio::test]
async fn ac18_c_host_rule_presents_cert_only_for_matching_host() {
    let m = mtls();
    let srv = tls_server(&m.server_ca, Some(&m.client_ca)).await;
    let (cert, key) = m.client("client-a", true);
    let a = https("Local", "localhost", srv.port);
    let b = https("Ip", "127.0.0.1", srv.port);
    let fx = open(
        &ws_of(vec![a.clone(), b.clone()]),
        net_opts(&store(), m.net(vec![rule("localhost", &cert, Some(&key))])),
    )
    .await;
    let _ = fx.ok(a.id).await;
    let _ = fx.ok(b.id).await;
    assert_eq!(srv.presented(), [true, false]);
}

#[test]
fn ac18_d_host_matcher() {
    assert!(host_matches("*.corp.com", "a.corp.com", 443));
    assert!(host_matches("*.corp.com", "a.b.corp.com", 443));
    assert!(!host_matches("*.corp.com", "corp.com", 443));
    assert!(host_matches("api.corp.com:8443", "api.corp.com", 8443));
    assert!(!host_matches("api.corp.com:8443", "api.corp.com", 443));
    assert!(host_matches("API.Corp.com", "api.CORP.com", 443));
}

#[tokio::test]
async fn ac18_e_pkcs12_with_passphrase_from_secret_store() {
    let m = mtls();
    let srv = tls_server(&m.server_ca, Some(&m.client_ca)).await;
    let l = leaf(&m.client_ca, &["p12-client"], true);
    let p12 = m.dir.path().join("client.p12");
    std::fs::write(&p12, pkcs12(&l, "pp-right1")).unwrap();
    let r = https("Local", "localhost", srv.port);
    let ws = ws_of(vec![r.clone()]);
    let key = secret_key(
        &ws.id,
        &SecretScope::ClientCert {
            host: "localhost".into(),
        },
        "passphrase",
    );
    assert_eq!(key, "sendrook/app/client_cert/localhost");
    let net = || m.net(vec![rule("localhost", &p12.display().to_string(), None)]);

    let st = store();
    put(&st, &key, "pp-right1");
    let fx = open(&ws, net_opts(&st, net())).await;
    let _ = fx.ok(r.id).await;
    assert_eq!(srv.presented(), [true]);

    let st = store();
    put(&st, &key, "pp-wrong1");
    let fx = open(&ws, net_opts(&st, net())).await;
    let err = err_of(fx.send(r.id).await);
    assert_eq!(err.code(), "http.tls");
    let d = dump_err(&err);
    assert!(!d.contains("pp-wrong1") && !d.contains("pp-right1"), "{d}");
}

#[tokio::test]
async fn ac18_f_tree_cert_beats_host_rule_beats_defaults() {
    let m = mtls();
    let srv = tls_server(&m.server_ca, Some(&m.client_ca)).await;
    let (good_c, good_k) = m.client("good", true);
    let (bad_c, bad_k) = m.client("bad", false);
    let mut tree = https("Tree", "localhost", srv.port);
    // Tree cert lives inside the workspace root (copied after open, relative path).
    tree.settings.client_cert = Some(ClientCert::new("certs/good.crt", "certs/good.key"));
    let plain = https("Plain", "localhost", srv.port);
    let mut outside = https("Outside", "localhost", srv.port);
    outside.settings.client_cert = Some(ClientCert::new("../out.crt", "../out.key"));
    let ws = ws_of(vec![tree.clone(), plain.clone(), outside.clone()]);
    let fx = open(&ws, opts(&store())).await;
    let certs = fx.root().join("certs");
    std::fs::create_dir_all(&certs).unwrap();
    std::fs::copy(&good_c, certs.join("good.crt")).unwrap();
    std::fs::copy(&good_k, certs.join("good.key")).unwrap();

    let user = |rules: Vec<HostClientCert>, default: Option<(&str, &str)>| UserSettings {
        network: m.net(rules),
        defaults: RequestSettings {
            client_cert: default.map(|(c, k)| ClientCert::new(c, k)),
            ..Default::default()
        },
        ..Default::default()
    };
    // Tree (trusted) beats a host rule (untrusted).
    set_user(
        &fx,
        user(
            vec![rule("localhost", &bad_c, Some(&bad_k))],
            Some((&bad_c, &bad_k)),
        ),
    )
    .await;
    let _ = fx.ok(tree.id).await;
    // Host rule (trusted) beats defaults (untrusted); first matching rule wins.
    set_user(
        &fx,
        user(
            vec![
                rule("localhost", &good_c, Some(&good_k)),
                rule("localhost", &bad_c, Some(&bad_k)),
            ],
            Some((&bad_c, &bad_k)),
        ),
    )
    .await;
    let _ = fx.ok(plain.id).await;
    // No rule: defaults (trusted) apply.
    set_user(&fx, user(vec![], Some((&good_c, &good_k)))).await;
    let _ = fx.ok(plain.id).await;
    assert_eq!(srv.presented(), [true, true, true]);
    // Tree cert outside the root.
    assert_eq!(
        err_code(fx.send(outside.id).await),
        "workspace.path_outside"
    );
}

#[tokio::test]
async fn ac18_g_redirect_to_host_without_rule_drops_cert() {
    let m = mtls();
    let b = tls_server(&m.server_ca, Some(&m.client_ca)).await;
    let a = tls_server_reply(
        &m.server_ca,
        Some(&m.client_ca),
        Reply::new(302, "").header("Location", &format!("https://127.0.0.1:{}/next", b.port)),
    )
    .await;
    let (cert, key) = m.client("client-g", true);
    let r = https("Hop", "localhost", a.port);
    let fx = open(
        &ws_of(vec![r.clone()]),
        net_opts(&store(), m.net(vec![rule("localhost", &cert, Some(&key))])),
    )
    .await;
    let _ = fx.ok(r.id).await;
    assert_eq!(a.presented(), [true]);
    assert_eq!(b.presented(), [false]);
}

#[test]
fn ac18_h_debug_never_prints_client_cert_passphrase() {
    let cert = ResolvedClientCert {
        host: "h".into(),
        cert_path: PathBuf::from("/c.p12"),
        key_path: None,
        passphrase: Some("pp1".into()),
    };
    let opts = SendOptions {
        client_certs: vec![cert.clone()],
        ..Default::default()
    };
    for d in [format!("{cert:?}"), format!("{opts:?}")] {
        assert!(!d.contains("pp1"), "{d}");
        assert!(d.contains("***"), "{d}");
    }
}
