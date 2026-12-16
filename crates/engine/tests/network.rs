//! T16: the engine builds the transport options of a send from the network settings:
//! proxy resolver from `SharedOptions.network` (when `Some`) else `UserSettings.network`
//! (follows settings changes; an injected `SharedOptions.proxy_resolver` wins), `pac_url`
//! only from user settings, proxy password and PKCS#12 passphrase from the secret store,
//! extra CAs = `ca_cert_path` + `network.ca_cert_paths`, host client-cert rules with the
//! tree > host rule > defaults priority. Everything is local (AR-101).

#[path = "acceptance_m3b/common.rs"]
mod common;

use std::path::Path;
use std::sync::Arc;

use common::*;
use sendrook_engine::{EngineError, SharedOptions};
use sendrook_http::{ProxyConfig, resolver};
use sendrook_model::{
    Auth, AuthPlacement, Body, ClientCert, ConsoleEntry, ConsoleOutcome, Extra, HostClientCert,
    Item, JwtAlgorithm, JwtAuth, NetworkSettings, OAuth2Auth, OAuth2ClientAuth, OAuth2Grant,
    ProxyMode, Request, RequestSettings, SecretScope, SendContext, UserSettings, Workspace,
};
use sendrook_storage::{MemoryStore, secret_key};

fn ws_of(reqs: Vec<Request>) -> Workspace {
    workspace(vec![collection(
        "C",
        reqs.into_iter().map(Item::Request).collect(),
    )])
}

fn net_opts(st: &Arc<MemoryStore>, network: NetworkSettings) -> SharedOptions {
    SharedOptions {
        network: Some(network),
        ..opts(st)
    }
}

fn manual(proxy_url: &str) -> NetworkSettings {
    NetworkSettings {
        proxy_mode: ProxyMode::Manual,
        proxy_url: Some(proxy_url.into()),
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

fn https(name: &str, host: &str, port: u16) -> Request {
    get(name, &format!("https://{host}:{port}/"))
}

fn write_pem(dir: &Path, name: &str, pem: &str) -> String {
    let p = dir.join(name);
    std::fs::write(&p, pem).unwrap();
    p.display().to_string()
}

fn dump_err(e: &EngineError) -> String {
    format!("{} | {} | {:?} | {:?}", e.code(), e, e.args(), e)
}

fn set_user(fx: &Fx, settings: UserSettings) {
    let rev = fx.engine.user_settings_snapshot().revision;
    fx.engine.set_user_settings_checked(settings, rev).unwrap();
}

fn user_net(network: NetworkSettings) -> UserSettings {
    UserSettings {
        network,
        ..Default::default()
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

/// Server CA (trusted through a PEM file) + client CA (trusted by mTLS servers).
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
    /// Client leaf as `(cert path, key path)`; `trusted` = signed by the client CA.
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

// ---------------------------------------------------------------- AC-17

#[tokio::test]
async fn ac17_f_proxy_password_from_secret_store_for_username_only_url() {
    const WANT: &str = "Basic dTpw";
    let srv = serve_ok();
    let px = proxy(Some(WANT));
    let h = get("H", &format!("{}/plain", srv.base));
    let ws = ws_of(vec![h.clone()]);
    let key = secret_key(
        &ws.id,
        &SecretScope::Proxy {
            host: "127.0.0.1".into(),
        },
        "password",
    );
    let user_only = format!("http://u@127.0.0.1:{}", px.port);

    // From SharedOptions.network.
    let st = store();
    put(&st, &key, "p");
    let fx = open(&ws, net_opts(&st, manual(&user_only))).await;
    let _ = fx.ok(h.id).await;
    assert_eq!(px.count(), 1);
    assert_eq!(px.log()[0].proxy_authorization.as_deref(), Some(WANT));

    // From UserSettings.network.
    let st = store();
    put(&st, &key, "p");
    let fx = open(&ws, opts(&st)).await;
    set_user(&fx, user_net(manual(&user_only)));
    let _ = fx.ok(h.id).await;
    assert_eq!(px.count(), 2);
    assert_eq!(px.log()[1].proxy_authorization.as_deref(), Some(WANT));
}

#[tokio::test]
async fn ac17_f_proxy_basic_auth_connect_absolute_form_and_407() {
    const WANT: &str = "Basic dTpw";
    let c = ca("Proxy CA");
    let tls = tls_server(&c, None).await;
    let http = serve_ok();
    let dir = tempfile::tempdir().unwrap();
    let ca_file = write_pem(dir.path(), "ca.pem", &c.pem);
    let px = proxy(Some(WANT));
    let h = get("H", &format!("{}/plain", http.base));
    let s = https("S", "127.0.0.1", tls.port);
    let ws = ws_of(vec![h.clone(), s.clone()]);

    // Inline `u:p@` credentials: absolute-form (http) and CONNECT (https).
    let net = NetworkSettings {
        ca_cert_paths: vec![ca_file],
        ..manual(&format!("http://u:p@127.0.0.1:{}", px.port))
    };
    let fx = open(&ws, net_opts(&store(), net)).await;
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

    // Rejected credentials: 407 -> http.proxy_auth without the password.
    let bad = format!("http://u:wrongpw9@127.0.0.1:{}", px.port);
    let fx = open(&ws, net_opts(&store(), manual(&bad))).await;
    let err = err_of(fx.send(h.id).await);
    assert_eq!(err.code(), "http.proxy_auth");
    let d = dump_err(&err);
    assert!(!d.contains("wrongpw9"), "{d}");
}

#[tokio::test]
async fn ac17_g_pac_url_only_from_user_settings() {
    let s: RequestSettings =
        sendrook_model::from_yaml("pac_url: http://127.0.0.1:1/x.pac\n").unwrap();
    assert!(s.extra.contains_key("pac_url"), "{s:?}");

    let px = proxy(None);
    let pac = format!(
        r#"function FindProxyForURL(u,h){{return "PROXY 127.0.0.1:{}";}}"#,
        px.port
    );
    let pac_srv = serve(move |_| Reply::new(200, pac.clone()));
    let srv = serve_ok();
    let r = get("R", &format!("{}/x", srv.base));
    let mut ws = ws_of(vec![r.clone()]);
    ws.settings
        .extra
        .insert("pac_url".into(), format!("{}/ws.pac", pac_srv.base).into());
    let fx = open(&ws, opts(&store())).await;

    // `pac_url` in sendrook.yaml settings is ignored.
    set_user(&fx, user_net(off()));
    let _ = fx.ok(r.id).await;
    assert_eq!((pac_srv.count(), px.count(), srv.count()), (0, 0, 1));

    // `pac_url` in user settings is used.
    set_user(
        &fx,
        user_net(NetworkSettings {
            proxy_mode: ProxyMode::Pac,
            pac_url: Some(format!("{}/user.pac", pac_srv.base)),
            ..Default::default()
        }),
    );
    let _ = fx.ok(r.id).await;
    assert_eq!(px.count(), 1, "routed by the user PAC");
}

#[tokio::test]
async fn ac17_h_resolver_follows_user_settings_and_injected_resolver_wins() {
    let srv = serve_ok();
    let (pa, pb) = (proxy(None), proxy(None));
    let r = get("R", &format!("{}/x", srv.base));
    let fx = open(&ws_of(vec![r.clone()]), opts(&store())).await;

    set_user(&fx, user_net(off()));
    let _ = fx.ok(r.id).await;
    assert_eq!((pa.count(), pb.count(), srv.count()), (0, 0, 1), "off");

    set_user(&fx, user_net(manual(&pa.url)));
    let _ = fx.ok(r.id).await;
    assert_eq!((pa.count(), pb.count()), (1, 0), "manual A");

    set_user(&fx, user_net(manual(&pb.url)));
    let _ = fx.ok(r.id).await;
    assert_eq!(
        (pa.count(), pb.count()),
        (1, 1),
        "manual B after settings_set"
    );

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
    set_user(&fx, user_net(manual(&pa.url)));
    let _ = fx.ok(r.id).await;
    assert_eq!((injected.count(), pa.count()), (1, 1));
}

#[tokio::test]
async fn shared_network_ignores_user_network_and_legacy_ca() {
    let c = ca("User CA");
    let tls = tls_server(&c, None).await;
    let srv = serve_ok();
    let px = proxy(None);
    let dir = tempfile::tempdir().unwrap();
    let ca_file = write_pem(dir.path(), "ca.pem", &c.pem);
    let h = get("H", &format!("{}/x", srv.base));
    let s = https("S", "localhost", tls.port);
    let fx = open(
        &ws_of(vec![h.clone(), s.clone()]),
        net_opts(&store(), off()),
    )
    .await;
    set_user(
        &fx,
        UserSettings {
            ca_cert_path: Some(ca_file.clone()),
            network: NetworkSettings {
                ca_cert_paths: vec![ca_file],
                ..manual(&px.url)
            },
            ..Default::default()
        },
    );
    let _ = fx.ok(h.id).await;
    assert_eq!((px.count(), srv.count()), (0, 1));
    assert_eq!(err_code(fx.send(s.id).await), "http.tls");
}

// ---------------------------------------------------------------- AC-18

#[tokio::test]
async fn ac18_a_two_extra_cas_from_user_settings() {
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
    let fx = open(&ws_of(vec![r1.clone(), r2.clone()]), opts(&store())).await;
    set_user(
        &fx,
        user_net(NetworkSettings {
            ca_cert_paths: vec![f1.clone(), f2],
            ..off()
        }),
    );
    let _ = fx.ok(r1.id).await;
    let _ = fx.ok(r2.id).await;

    set_user(
        &fx,
        user_net(NetworkSettings {
            ca_cert_paths: vec![f1],
            ..off()
        }),
    );
    let _ = fx.ok(r1.id).await;
    assert_eq!(err_code(fx.send(r2.id).await), "http.tls");
}

#[tokio::test]
async fn ac18_a_two_extra_cas_from_shared_network() {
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
async fn ac18_b_legacy_ca_cert_path_trusted_with_ca_cert_paths() {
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
    );
    let _ = fx.ok(r1.id).await;
    let _ = fx.ok(r2.id).await;
}

#[tokio::test]
async fn ac18_e_pkcs12_passphrase_from_secret_store() {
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
    let net = || m.net(vec![rule("localhost", &p12.display().to_string(), None)]);

    let st = store();
    put(&st, &key, "pp-right1");
    let fx = open(&ws, opts(&st)).await;
    set_user(&fx, user_net(net()));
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
    // Tree (trusted) beats a host rule and defaults (untrusted).
    set_user(
        &fx,
        user(
            vec![rule("localhost", &bad_c, Some(&bad_k))],
            Some((&bad_c, &bad_k)),
        ),
    );
    let _ = fx.ok(tree.id).await;
    // First matching host rule (trusted) beats later rules and defaults (untrusted).
    set_user(
        &fx,
        user(
            vec![
                rule("localhost", &good_c, Some(&good_k)),
                rule("localhost", &bad_c, Some(&bad_k)),
            ],
            Some((&bad_c, &bad_k)),
        ),
    );
    let _ = fx.ok(plain.id).await;
    // No rule: defaults (trusted) apply.
    set_user(&fx, user(vec![], Some((&good_c, &good_k))));
    let _ = fx.ok(plain.id).await;
    assert_eq!(srv.presented(), [true, true, true]);
    // Tree cert outside the root.
    assert_eq!(
        err_code(fx.send(outside.id).await),
        "workspace.path_outside"
    );
}

// ---------------------------------------------------------------- AR-86 before auth

/// A client-credentials request to `<target>/api` whose token endpoint is `<provider>/token`.
fn oauth2_cc(target: &Server, provider: &Server) -> Request {
    let mut r = get("O", &format!("{}/api", target.base));
    r.auth = Auth::Oauth2(OAuth2Auth {
        grant: OAuth2Grant::ClientCredentials,
        token_url: format!("{}/token", provider.base),
        auth_url: None,
        device_url: None,
        client_id: "cid".into(),
        client_secret: Some("csec".into()),
        scope: None,
        audience: None,
        resource: None,
        username: None,
        password: None,
        pkce: false,
        callback_url: None,
        client_auth: OAuth2ClientAuth::Basic,
        token_prefix: None,
        add_to: AuthPlacement::Header,
        auto_refresh: true,
        extra_params: None,
        extra: Extra::new(),
    });
    r
}

fn token_provider() -> Server {
    serve(|_| {
        Reply::json(
            200,
            r#"{"access_token":"at1","token_type":"Bearer","expires_in":3600}"#,
        )
    })
}

#[tokio::test]
async fn ac18_f_tree_cert_outside_root_never_reaches_the_token_endpoint() {
    let m = mtls();
    let (cert, key) = m.client("out", true);
    let provider = token_provider();
    let target = serve_ok();
    let mut r = oauth2_cc(&target, &provider);
    r.settings.client_cert = Some(ClientCert::new(&cert, &key));
    let fx = open(&ws_of(vec![r.clone()]), opts(&store())).await;

    assert_eq!(err_code(fx.send(r.id).await), "workspace.path_outside");
    let entries = console(&fx.engine);
    assert_eq!(entries.len(), 1, "{entries:?}");
    assert_failed_outside(&entries[0]);
    assert!(!dump(&entries[0]).contains("csec"), "{entries:?}");
    let flow = fx
        .engine
        .oauth2_authorize(r.id, SendContext::default())
        .await;
    assert_eq!(err_code(flow), "workspace.path_outside");
    assert_eq!(provider.count(), 0);
    assert_eq!(target.count(), 0);
}

fn assert_failed_outside(entry: &ConsoleEntry) {
    assert_eq!(entry.outcome, ConsoleOutcome::Failed, "{entry:?}");
    let error = entry.error.as_ref().expect("error");
    assert_eq!(error.code, "workspace.path_outside");
    assert!(entry.sent.is_none() && entry.response.is_none());
}

#[tokio::test]
async fn body_file_outside_root_leaves_one_failed_console_entry() {
    let outside = tempfile::tempdir().unwrap();
    let file = outside.path().join("zz-body.bin");
    std::fs::write(&file, b"top secret").unwrap();
    let target = serve_ok();
    let mut r = get("B", &format!("{}/x", target.base));
    r.method = "POST".into();
    r.body = Body::Binary {
        path: file.to_string_lossy().into_owned(),
        extra: Extra::new(),
    };
    let fx = open(&ws_of(vec![r.clone()]), opts(&store())).await;

    assert_eq!(err_code(fx.send(r.id).await), "workspace.path_outside");
    let entries = console(&fx.engine);
    assert_eq!(entries.len(), 1, "{entries:?}");
    assert_eq!(entries[0].request_id, r.id);
    assert_failed_outside(&entries[0]);
    assert!(!dump(&entries[0]).contains("top secret"), "{entries:?}");
    assert_eq!(target.count(), 0);
}

#[tokio::test]
async fn ar86_jwt_key_path_outside_root_is_reported_as_written() {
    let outside = tempfile::tempdir().unwrap();
    let pem = outside.path().join("zz-secret-key.pem");
    std::fs::write(&pem, "not a key").unwrap();
    let target = serve_ok();
    let mut r = get("J", &format!("{}/x", target.base));
    r.auth = Auth::Jwt(JwtAuth {
        algorithm: JwtAlgorithm::Rs256,
        secret: None,
        secret_base64: false,
        private_key: None,
        key_path: Some("{{token}}".into()),
        header_json: None,
        payload_json: "{}".into(),
        add_to: AuthPlacement::Header,
        prefix: None,
        query_key: None,
        extra: Extra::new(),
    });
    let ws = ws_env(
        vec![collection("C", vec![Item::Request(r.clone())])],
        environment("Dev", vec![secret_var("token")]),
    );
    let st = store();
    let env = ws.environments[0].id.to_string();
    put(
        &st,
        &store_key(ws.id, &env, "token"),
        &pem.to_string_lossy(),
    );
    let fx = open(&ws, opts(&st)).await;

    let err = err_of(fx.send(r.id).await);
    assert_eq!(err.code(), "workspace.path_outside");
    let d = dump_err(&err);
    assert!(
        d.contains("{{token}}") && !d.contains("zz-secret-key"),
        "{d}"
    );
    assert_eq!(target.count(), 0);
}
