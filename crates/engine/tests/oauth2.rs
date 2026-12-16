//! T13: OAuth2 through the engine — client credentials / password / refresh with the
//! in-memory + SecretStore cache, auth code + PKCE over a loopback listener, device
//! code polling, flow wait/cancel, token info/clear, preview masking, single-flight
//! and the request proxy. Providers are local servers; the test plays the browser
//! (GET of the redirect URI). Real browser sign-in is `[manual]` AC-09.n.
//!
//! Clauses: AC-09.a, AC-09.b, AC-09.c, AC-09.d, AC-09.e, AC-09.f, AC-09.g, AC-09.h,
//! AC-09.i, AC-09.j, AC-09.k, AC-09.l, AC-09.m, AC-13.e.

#[path = "acceptance_m3b/common.rs"]
mod common;

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use sendrook_auth::pkce;
use sendrook_engine::{EngineError, EngineEvent, SharedOptions};
use sendrook_model::{
    Auth, AuthPlacement, EnvironmentSelection, Extra, HeaderOriginKind, Id, Item, OAuth2Auth,
    OAuth2ClientAuth, OAuth2Flow, OAuth2Grant, RequestEdit, SendContext, SnippetLang, TokenInfo,
    Workspace,
};

use common::*;

// ---------------------------------------------------------------- fixtures

fn cfg(grant: OAuth2Grant, provider: &str) -> OAuth2Auth {
    OAuth2Auth {
        grant,
        token_url: format!("{provider}/token"),
        auth_url: Some(format!("{provider}/authorize")),
        device_url: Some(format!("{provider}/device")),
        client_id: "cid".into(),
        client_secret: Some("csec".into()),
        scope: Some("s".into()),
        audience: None,
        resource: None,
        username: None,
        password: None,
        pkce: true,
        callback_url: None,
        client_auth: OAuth2ClientAuth::Basic,
        token_prefix: None,
        add_to: AuthPlacement::Header,
        auto_refresh: true,
        extra_params: None,
        extra: Extra::new(),
    }
}

fn form(h: &Hit) -> Vec<(String, String)> {
    query_pairs(&format!("?{}", h.body_text()))
}

fn grant_of(h: &Hit) -> String {
    pick(&form(h), "grant_type").unwrap_or_default().to_string()
}

fn token_json(at: &str, refresh: Option<&str>) -> Reply {
    let r = refresh
        .map(|r| format!(",\"refresh_token\":\"{r}\""))
        .unwrap_or_default();
    Reply::json(
        200,
        &format!(
            "{{\"access_token\":\"{at}\",\"token_type\":\"Bearer\",\"expires_in\":3600,\"scope\":\"s\"{r}}}"
        ),
    )
}

/// Provider issuing `at1`, `at2`, … per token request, refresh token `rt1`.
fn provider() -> Server {
    let n = counter();
    serve(move |h| {
        if h.path() == "/token" {
            let i = n.fetch_add(1, Ordering::SeqCst) + 1;
            token_json(&format!("at{i}"), Some("rt1"))
        } else {
            Reply::new(404, "")
        }
    })
}

/// Provider answering a refresh with 400 `invalid_grant`, any other grant with
/// `at1`, `at2`, … and refresh token `rt1`.
fn refresh_rejecting_provider() -> Server {
    let n = counter();
    serve(move |h| match grant_of(h).as_str() {
        "refresh_token" => Reply::json(400, r#"{"error":"invalid_grant"}"#),
        _ => {
            let i = n.fetch_add(1, Ordering::SeqCst) + 1;
            token_json(&format!("at{i}"), Some("rt1"))
        }
    })
}

struct O {
    fx: Fx,
    req: Id,
    clock: Clock,
    store: Arc<sendrook_storage::MemoryStore>,
    ws: Workspace,
}

fn options(store: &Arc<sendrook_storage::MemoryStore>, clock: &Clock) -> SharedOptions {
    SharedOptions {
        auth_clock: Some(clock.auth()),
        ..opts(store)
    }
}

/// Request `R` (GET `<target>/api`) carrying `auth`, plus `envs` environments.
async fn setup(auth: OAuth2Auth, target: &Server, envs: usize) -> O {
    let mut r = request("R", "GET", &format!("{}/api", target.base));
    r.auth = Auth::Oauth2(auth);
    let mut ws = workspace(vec![collection("C", vec![Item::Request(r.clone())])]);
    for i in 0..envs {
        ws.environments.push(environment(&format!("E{i}"), vec![]));
    }
    let st = store();
    let clock = Clock::at(T0);
    let fx = open(&ws, options(&st, &clock)).await;
    O {
        fx,
        req: r.id,
        clock,
        store: st,
        ws,
    }
}

/// `Authorization` of every request the target got on `/api`.
fn targets(srv: &Server) -> Vec<Option<String>> {
    srv.hits()
        .iter()
        .filter(|h| h.path() == "/api")
        .map(|h| h.header("authorization"))
        .collect()
}

fn token_hits(srv: &Server) -> Vec<Hit> {
    srv.hits()
        .into_iter()
        .filter(|h| h.path() == "/token")
        .collect()
}

fn redirect_of(flow: &OAuth2Flow) -> String {
    let url = flow.authorize_url.clone().expect("authorize_url");
    pick(&query_pairs(&url), "redirect_uri")
        .expect("redirect_uri")
        .to_string()
}

fn authority_of(redirect: &str) -> String {
    redirect
        .strip_prefix("http://")
        .and_then(|r| r.split('/').next())
        .expect("http redirect")
        .to_string()
}

/// Auth-code sign-in of `owner`: authorize, GET the redirect URI with `code`, wait.
async fn login(
    o: &O,
    owner: Id,
    code: &str,
) -> (OAuth2Flow, Result<TokenInfo, EngineError>, String) {
    let flow =
        o.fx.engine
            .oauth2_authorize(owner, SendContext::default())
            .await
            .unwrap();
    let url = flow.authorize_url.clone().expect("authorize_url");
    let q = query_pairs(&url);
    let redirect = pick(&q, "redirect_uri").unwrap().to_string();
    let state = pick(&q, "state").unwrap().to_string();
    let cb = format!("{redirect}?code={code}&state={state}");
    let (info, _) = tokio::join!(
        o.fx.engine.oauth2_wait(flow.flow_id.clone(), never()),
        http_get(&cb)
    );
    (flow, info, state)
}

fn oauth2_key(ws: Id, owner: Id, env: Option<Id>) -> String {
    let env = env.map_or_else(|| "none".to_string(), |e| e.to_string());
    format!("sendrook/{ws}/oauth2/{owner}/{env}")
}

/// A local non-loopback address of this machine (no packet is sent), if any.
fn non_loopback_ip() -> Option<std::net::IpAddr> {
    let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.0.2.1:9").ok()?;
    let ip = s.local_addr().ok()?.ip();
    (!ip.is_loopback() && !ip.is_unspecified()).then_some(ip)
}

// ---------------------------------------------------------------- AC-09.a/b/c

#[tokio::test]
async fn ac09_a_client_credentials_basic_and_body_client_auth() {
    for client_auth in [OAuth2ClientAuth::Basic, OAuth2ClientAuth::Body] {
        let p = provider();
        let t = serve_ok();
        let mut c = cfg(OAuth2Grant::ClientCredentials, &p.base);
        c.client_auth = client_auth;
        let o = setup(c, &t, 0).await;
        let (_, sent, _) = o.fx.ok(o.req).await;
        let toks = token_hits(&p);
        assert_eq!(toks.len(), 1);
        let tok = &toks[0];
        assert_eq!(tok.method, "POST");
        let f = form(tok);
        assert_eq!(pick(&f, "grant_type"), Some("client_credentials"));
        assert_eq!(pick(&f, "scope"), Some("s"));
        match client_auth {
            OAuth2ClientAuth::Basic => {
                assert_eq!(
                    tok.header("authorization"),
                    Some(format!("Basic {}", b64(b"cid:csec")))
                );
                assert_eq!(pick(&f, "client_secret"), None);
            }
            OAuth2ClientAuth::Body => {
                assert_eq!(pick(&f, "client_id"), Some("cid"));
                assert_eq!(pick(&f, "client_secret"), Some("csec"));
                assert_eq!(tok.header("authorization"), None);
            }
        }
        assert_eq!(targets(&t), [Some("Bearer at1".to_string())]);
        assert_eq!(origin_kind(&sent, "authorization"), HeaderOriginKind::Auth);
    }
}

#[tokio::test]
async fn ac09_b_token_request_entry_before_main_and_masked() {
    let p = serve(|h| match grant_of(h).as_str() {
        "refresh_token" => token_json("tokSECRET2", Some("refSECRET2")),
        _ => token_json("tokSECRET1", Some("refSECRET1")),
    });
    let t = serve_ok();
    let mut c = cfg(OAuth2Grant::ClientCredentials, &p.base);
    c.client_auth = OAuth2ClientAuth::Body;
    c.client_secret = Some("csecSECRET".into());
    let o = setup(c, &t, 0).await;
    let _ = o.fx.ok(o.req).await;
    let entries = console(&o.fx.engine);
    let tok = entries
        .iter()
        .position(|e| e.url.contains("/token"))
        .expect("token request entry");
    let main = entries
        .iter()
        .position(|e| e.url.contains("/api"))
        .expect("main entry");
    assert!(tok < main, "token entry before the main entry");

    // The refresh request (refresh_token in its form) is masked too.
    o.clock.set(T0 + 3600 - 30);
    let _ = o.fx.ok(o.req).await;
    assert_eq!(p.count_path("/token"), 2);
    let d = dump(&console(&o.fx.engine));
    for secret in [
        "csecSECRET",
        "tokSECRET1",
        "tokSECRET2",
        "refSECRET1",
        "refSECRET2",
    ] {
        assert!(!d.contains(secret), "{secret} in console: {d}");
    }
    assert!(d.contains("***"));
}

#[tokio::test]
async fn ac09_b_password_and_auth_code_values_masked_in_console() {
    // password grant: `password` masked.
    let p = provider();
    let t = serve_ok();
    let mut c = cfg(OAuth2Grant::Password, &p.base);
    c.username = Some("u".into());
    c.password = Some("pwSECRET".into());
    let o = setup(c, &t, 0).await;
    let _ = o.fx.ok(o.req).await;
    let d = dump(&console(&o.fx.engine));
    assert!(!d.contains("pwSECRET"), "{d}");

    // auth code: `code` and `code_verifier` masked.
    let p = provider();
    let o = setup(cfg(OAuth2Grant::AuthorizationCode, &p.base), &t, 0).await;
    let (_, info, _) = login(&o, o.req, "codeSECRET").await;
    info.unwrap();
    let tok = token_hits(&p).pop().expect("token request");
    let verifier = pick(&form(&tok), "code_verifier").unwrap().to_string();
    let d = dump(&console(&o.fx.engine));
    assert!(!d.contains("codeSECRET"), "{d}");
    assert!(!d.contains(&verifier), "{d}");
}

#[tokio::test]
async fn ac09_c_second_send_uses_cached_token() {
    let p = provider();
    let t = serve_ok();
    let o = setup(cfg(OAuth2Grant::ClientCredentials, &p.base), &t, 0).await;
    let _ = o.fx.ok(o.req).await;
    let _ = o.fx.ok(o.req).await;
    assert_eq!(p.count_path("/token"), 1);
    assert_eq!(targets(&t), vec![Some("Bearer at1".to_string()); 2]);
}

// ---------------------------------------------------------------- AC-09.d/e/f

#[tokio::test]
async fn ac09_d_refresh_within_60s_of_expiry() {
    let p = serve(|h| match grant_of(h).as_str() {
        "refresh_token" => token_json("at2", Some("rt2")),
        _ => token_json("at1", Some("rt1")),
    });
    let t = serve_ok();
    let o = setup(cfg(OAuth2Grant::ClientCredentials, &p.base), &t, 0).await;
    let _ = o.fx.ok(o.req).await;

    // 61 s left: still the cached token.
    o.clock.set(T0 + 3600 - 61);
    let _ = o.fx.ok(o.req).await;
    assert_eq!(p.count_path("/token"), 1);
    assert_eq!(targets(&t).last().unwrap().as_deref(), Some("Bearer at1"));

    // 59 s left: refreshed with rt1.
    o.clock.set(T0 + 3600 - 59);
    let _ = o.fx.ok(o.req).await;
    let toks = token_hits(&p);
    assert_eq!(toks.len(), 2);
    let f = form(&toks[1]);
    assert_eq!(pick(&f, "grant_type"), Some("refresh_token"));
    assert_eq!(pick(&f, "refresh_token"), Some("rt1"));
    assert_eq!(targets(&t).last().unwrap().as_deref(), Some("Bearer at2"));
}

#[tokio::test]
async fn ac09_e_invalid_grant_client_credentials_and_password_refetch_silently() {
    for grant in [OAuth2Grant::ClientCredentials, OAuth2Grant::Password] {
        let p = refresh_rejecting_provider();
        let t = serve_ok();
        let mut c = cfg(grant, &p.base);
        c.username = Some("u".into());
        c.password = Some("p".into());
        let o = setup(c, &t, 0).await;
        let _ = o.fx.ok(o.req).await;
        o.clock.set(T0 + 3600);
        let _ = o.fx.ok(o.req).await;
        assert!(
            token_hits(&p)
                .iter()
                .any(|h| grant_of(h) == "refresh_token"),
            "{grant:?}: refresh tried first"
        );
        assert_eq!(
            targets(&t),
            [
                Some("Bearer at1".to_string()),
                Some("Bearer at2".to_string())
            ],
            "{grant:?}"
        );
    }
}

#[tokio::test]
async fn ac09_e_invalid_grant_auth_code_needs_login() {
    let p = refresh_rejecting_provider();
    let t = serve_ok();
    let o = setup(cfg(OAuth2Grant::AuthorizationCode, &p.base), &t, 0).await;
    let (_, info, _) = login(&o, o.req, "c1").await;
    info.unwrap();
    o.clock.set(T0 + 3600);
    assert_eq!(
        err_code(o.fx.send(o.req).await),
        "auth.oauth2_login_required"
    );
    assert_eq!(t.count(), 0);
}

#[tokio::test(start_paused = true)]
async fn ac09_e_invalid_grant_device_code_needs_login() {
    let p = serve_async(|h: &Hit| match h.path() {
        "/device" => Reply::json(
            200,
            r#"{"device_code":"dc1","user_code":"UC-1","verification_uri":"https://verify.example/","interval":5,"expires_in":600}"#,
        ),
        "/token" => match grant_of(h).as_str() {
            "refresh_token" => Reply::json(400, r#"{"error":"invalid_grant"}"#),
            _ => token_json("dt1", Some("rt1")),
        },
        _ => Reply::new(404, ""),
    })
    .await;
    let t = serve_ok();
    let mut r = request("R", "GET", &format!("{}/api", t.base));
    r.auth = Auth::Oauth2(cfg(OAuth2Grant::DeviceCode, &p.base));
    let ws = workspace(vec![collection("C", vec![Item::Request(r.clone())])]);
    let clock = Clock::at(T0);
    let fx = open(&ws, options(&store(), &clock)).await;
    let flow = fx
        .engine
        .oauth2_authorize(r.id, SendContext::default())
        .await
        .unwrap();
    fx.engine.oauth2_wait(flow.flow_id, never()).await.unwrap();
    clock.set(T0 + 3600);
    assert_eq!(err_code(fx.send(r.id).await), "auth.oauth2_login_required");
    assert_eq!(t.count(), 0);
}

#[tokio::test]
async fn ac09_f_token_endpoint_error_fails_before_target() {
    let p = serve(|_| Reply::json(400, r#"{"error":"invalid_client"}"#));
    let t = serve_ok();
    let o = setup(cfg(OAuth2Grant::ClientCredentials, &p.base), &t, 0).await;
    let err = err_of(o.fx.send(o.req).await);
    assert_eq!(err.code(), "auth.oauth2_token_failed");
    assert_eq!(err.args().get("status").map(String::as_str), Some("400"));
    assert_eq!(
        err.args().get("error").map(String::as_str),
        Some("invalid_client")
    );
    assert_eq!(t.count(), 0);
}

// ---------------------------------------------------------------- AC-09.g/h/i

#[tokio::test]
async fn ac09_g_auth_code_pkce_over_loopback() {
    let p = provider();
    let t = serve_ok();
    let o = setup(cfg(OAuth2Grant::AuthorizationCode, &p.base), &t, 0).await;
    let (flow, info, state) = login(&o, o.req, "c1").await;
    let url = flow.authorize_url.clone().unwrap();
    assert!(url.starts_with(&format!("{}/authorize?", p.base)), "{url}");
    let q = query_pairs(&url);
    assert_eq!(pick(&q, "response_type"), Some("code"));
    assert_eq!(pick(&q, "client_id"), Some("cid"));
    let redirect = redirect_of(&flow);
    assert!(
        redirect.starts_with("http://127.0.0.1:") && redirect.ends_with("/callback"),
        "{redirect}"
    );
    // state = base64url(16 bytes of injected entropy).
    assert!(state.len() >= 22, "{state}");
    assert_eq!(
        state.trim_end_matches('='),
        URL_SAFE_NO_PAD.encode(fixed_entropy()(16))
    );
    assert_eq!(pick(&q, "code_challenge_method"), Some("S256"));
    let challenge = pick(&q, "code_challenge").unwrap().to_string();

    let info = info.unwrap();
    assert_eq!(info.token_type, "Bearer");
    let toks = token_hits(&p);
    assert_eq!(toks.len(), 1);
    let f = form(&toks[0]);
    assert_eq!(pick(&f, "grant_type"), Some("authorization_code"));
    assert_eq!(pick(&f, "code"), Some("c1"));
    let verifier = pick(&f, "code_verifier").unwrap();
    assert_eq!(pkce::challenge_s256(verifier), challenge);
    // verifier = pkce::verifier(32 bytes of injected entropy).
    assert_eq!(verifier, pkce::verifier(&fixed_entropy()(32)));

    // The next send uses that token without a new token request.
    let _ = o.fx.ok(o.req).await;
    assert_eq!(targets(&t), [Some("Bearer at1".to_string())]);
    assert_eq!(p.count_path("/token"), 1);
}

#[tokio::test]
async fn ac09_h_state_mismatch_closes_listener() {
    let p = provider();
    let t = serve_ok();
    let o = setup(cfg(OAuth2Grant::AuthorizationCode, &p.base), &t, 0).await;
    let flow =
        o.fx.engine
            .oauth2_authorize(o.req, SendContext::default())
            .await
            .unwrap();
    let redirect = redirect_of(&flow);
    let wrong = format!("{redirect}?code=c1&state=wrong");
    let (res, _) = tokio::join!(
        o.fx.engine.oauth2_wait(flow.flow_id.clone(), never()),
        http_get(&wrong)
    );
    assert_eq!(err_code(res), "auth.oauth2_state_mismatch");
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(
        tokio::net::TcpStream::connect(authority_of(&redirect))
            .await
            .is_err(),
        "listener closed"
    );
    assert_eq!(p.count_path("/token"), 0);
}

#[tokio::test(start_paused = true)]
async fn ac09_h_no_callback_times_out_after_five_minutes() {
    let p = provider();
    let t = serve_ok();
    let o = setup(cfg(OAuth2Grant::AuthorizationCode, &p.base), &t, 0).await;
    let flow =
        o.fx.engine
            .oauth2_authorize(o.req, SendContext::default())
            .await
            .unwrap();
    let start = tokio::time::Instant::now();
    let res = o.fx.engine.oauth2_wait(flow.flow_id, never()).await;
    assert_eq!(err_code(res), "auth.oauth2_timeout");
    let waited = start.elapsed();
    assert!(
        waited >= Duration::from_secs(300) && waited < Duration::from_secs(310),
        "{waited:?}"
    );
}

#[tokio::test]
async fn ac09_h_cancel_and_unknown_flow() {
    let p = provider();
    let t = serve_ok();
    let o = setup(cfg(OAuth2Grant::AuthorizationCode, &p.base), &t, 0).await;
    let flow =
        o.fx.engine
            .oauth2_authorize(o.req, SendContext::default())
            .await
            .unwrap();
    let id = flow.flow_id.clone();
    let (res, cancelled) = tokio::join!(o.fx.engine.oauth2_wait(id.clone(), never()), async {
        tokio::time::sleep(Duration::from_millis(100)).await;
        o.fx.engine.oauth2_cancel(id.clone()).await
    });
    cancelled.unwrap();
    assert!(res.is_err(), "wait ends when cancelled");
    assert_eq!(
        err_code(o.fx.engine.oauth2_wait(id, never()).await),
        "auth.flow_unknown"
    );
    assert_eq!(
        err_code(
            o.fx.engine
                .oauth2_wait("no-such-flow".into(), never())
                .await
        ),
        "auth.flow_unknown"
    );
    assert_eq!(p.count_path("/token"), 0);
}

#[tokio::test]
async fn ac09_i_listener_binds_loopback_only() {
    let p = provider();
    let t = serve_ok();
    let o = setup(cfg(OAuth2Grant::AuthorizationCode, &p.base), &t, 0).await;
    let flow =
        o.fx.engine
            .oauth2_authorize(o.req, SendContext::default())
            .await
            .unwrap();
    let authority = authority_of(&redirect_of(&flow));
    let (host, port) = authority.rsplit_once(':').unwrap();
    assert_eq!(host, "127.0.0.1");
    let port: u16 = port.parse().unwrap();
    let tcp = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .unwrap();
    assert!(tcp.peer_addr().unwrap().ip().is_loopback());
    drop(tcp);
    // Not reachable through a non-loopback address of this machine.
    if let Some(ip) = non_loopback_ip() {
        let reach = tokio::time::timeout(
            Duration::from_secs(2),
            tokio::net::TcpStream::connect((ip, port)),
        )
        .await;
        assert!(!matches!(reach, Ok(Ok(_))), "listener reachable on {ip}");
    }
    o.fx.engine.oauth2_cancel(flow.flow_id).await.unwrap();
}

#[tokio::test]
async fn ac09_i_non_loopback_callback_unsupported() {
    let p = provider();
    let t = serve_ok();
    let mut c = cfg(OAuth2Grant::AuthorizationCode, &p.base);
    c.callback_url = Some("https://app.example/cb".into());
    let o = setup(c, &t, 0).await;
    assert_eq!(
        err_code(
            o.fx.engine
                .oauth2_authorize(o.req, SendContext::default())
                .await
        ),
        "auth.oauth2_callback_unsupported"
    );
    assert_eq!(p.count(), 0);
}

// ---------------------------------------------------------------- AC-09.j

#[tokio::test]
async fn ac09_j_token_in_secret_store_reused_per_env_and_fingerprint() {
    let p = provider();
    let t = serve_ok();
    let o = setup(cfg(OAuth2Grant::ClientCredentials, &p.base), &t, 2).await;
    let (e0, e1) = (o.ws.environments[0].id, o.ws.environments[1].id);
    let _ = o.fx.ok(o.req).await;
    let key = oauth2_key(o.ws.id, o.req, Some(e0));
    let stored: serde_json::Value =
        serde_json::from_str(&got(&o.store, &key).expect("token stored")).unwrap();
    assert_eq!(stored["access_token"], "at1");
    assert_eq!(stored["refresh_token"], "rt1");
    assert_eq!(stored["token_type"], "Bearer");
    assert_eq!(stored["scope"], "s");
    assert!(stored["fingerprint"].is_string());
    // expires_at = T0 + 3600 s in RFC 3339.
    let exp = stored["expires_at"].as_str().expect("expires_at");
    assert!(exp.starts_with("2023-11-14T23:13:20"), "{exp}");
    assert!(grep_tree(o.fx.root(), "at1").is_empty());
    assert!(grep_tree(o.fx.root(), "rt1").is_empty());

    // A new engine on the same store reuses the token.
    let other = engine_opts(options(&o.store, &o.clock));
    other.open_workspace(o.fx.root()).await.unwrap();
    other.select_environment(Some(e0)).await.unwrap();
    let _ = completed(
        other
            .execute(o.req, SendContext::default(), never())
            .await
            .unwrap(),
    );
    assert_eq!(p.count_path("/token"), 1);
    assert_eq!(targets(&t).last().unwrap().as_deref(), Some("Bearer at1"));

    // Another environment → its own token under its own key.
    o.fx.select(e1).await;
    let _ = o.fx.ok(o.req).await;
    assert_eq!(p.count_path("/token"), 2);
    assert_eq!(targets(&t).last().unwrap().as_deref(), Some("Bearer at2"));
    assert!(got(&o.store, &oauth2_key(o.ws.id, o.req, Some(e1))).is_some());

    // Changed client_id → fingerprint mismatch → new token.
    o.fx.select(e0).await;
    let mut c = cfg(OAuth2Grant::ClientCredentials, &p.base);
    c.client_id = "cid2".into();
    o.fx.engine
        .edit_request(o.req, RequestEdit::Auth(Auth::Oauth2(c)))
        .await
        .unwrap();
    o.fx.engine.save_request(o.req).await.unwrap();
    let _ = o.fx.ok(o.req).await;
    assert_eq!(p.count_path("/token"), 3);
    assert_eq!(targets(&t).last().unwrap().as_deref(), Some("Bearer at3"));
}

#[tokio::test]
async fn ac09_j_no_env_key_info_and_clear() {
    let p = provider();
    let t = serve_ok();
    let o = setup(cfg(OAuth2Grant::ClientCredentials, &p.base), &t, 0).await;
    assert_eq!(o.fx.engine.oauth2_token_info(o.req).await.unwrap(), None);
    let _ = o.fx.ok(o.req).await;
    let key = oauth2_key(o.ws.id, o.req, None);
    assert!(got(&o.store, &key).is_some());
    let info =
        o.fx.engine
            .oauth2_token_info(o.req)
            .await
            .unwrap()
            .expect("token info");
    assert_eq!(info.token_type, "Bearer");
    assert!(info.has_refresh);
    assert!(info.expires_at.is_some());
    assert!(!dump(&info).contains("at1"));

    o.fx.engine.oauth2_token_clear(o.req).await.unwrap();
    assert_eq!(o.fx.engine.oauth2_token_info(o.req).await.unwrap(), None);
    assert_eq!(got(&o.store, &key), None);
    let _ = o.fx.ok(o.req).await;
    assert_eq!(p.count_path("/token"), 2);
    assert_eq!(targets(&t).last().unwrap().as_deref(), Some("Bearer at2"));
}

#[tokio::test]
async fn ac09_j_inherited_auth_token_owned_by_collection() {
    let p = provider();
    let t = serve_ok();
    let r = request("R", "GET", &format!("{}/api", t.base));
    let mut col = collection("C", vec![Item::Request(r.clone())]);
    col.auth = Auth::Oauth2(cfg(OAuth2Grant::ClientCredentials, &p.base));
    let col_id = col.id;
    let ws = workspace(vec![col]);
    let st = store();
    let fx = open(&ws, opts(&st)).await;
    let _ = fx.ok(r.id).await;
    assert_eq!(targets(&t), [Some("Bearer at1".to_string())]);
    assert!(got(&st, &oauth2_key(ws.id, col_id, None)).is_some());
    assert!(got(&st, &oauth2_key(ws.id, r.id, None)).is_none());
    assert!(fx.engine.oauth2_token_info(col_id).await.unwrap().is_some());
}

// ---------------------------------------------------------------- AC-09.k/l/m

#[tokio::test]
async fn ac09_k_preview_never_calls_provider_and_masks_cached_token() {
    let p = provider();
    let t = serve_ok();
    let o = setup(cfg(OAuth2Grant::ClientCredentials, &p.base), &t, 0).await;
    let curl =
        o.fx.engine
            .export_snippet(o.req, SnippetLang::Curl, EnvironmentSelection::Active)
            .await
            .unwrap()
            .text;
    let _ = o.fx.engine.auto_headers(o.req).await.unwrap();
    assert!(
        !curl.to_ascii_lowercase().contains("authorization"),
        "{curl}"
    );
    assert_eq!(p.count(), 0);

    let _ = o.fx.ok(o.req).await;
    let curl =
        o.fx.engine
            .export_snippet(o.req, SnippetLang::Curl, EnvironmentSelection::Active)
            .await
            .unwrap()
            .text;
    let auto = o.fx.engine.auto_headers(o.req).await.unwrap();
    assert!(curl.contains("Authorization: Bearer ***"), "{curl}");
    assert!(!curl.contains("at1"), "{curl}");
    assert!(!dump(&auto).contains("at1"));
    assert_eq!(p.count_path("/token"), 1);

    // An expired cached token is still only previewed: no refresh call.
    o.clock.set(T0 + 7200);
    let _ =
        o.fx.engine
            .export_snippet(o.req, SnippetLang::Curl, EnvironmentSelection::Active)
            .await
            .unwrap()
            .text;
    let _ = o.fx.engine.auto_headers(o.req).await.unwrap();
    assert_eq!(p.count_path("/token"), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_l_concurrent_sends_single_flight() {
    let n = counter();
    let p = serve(move |_| {
        let i = n.fetch_add(1, Ordering::SeqCst) + 1;
        token_json(&format!("at{i}"), None).delayed(Duration::from_millis(300))
    });
    let t = serve_ok();
    let o = setup(cfg(OAuth2Grant::ClientCredentials, &p.base), &t, 0).await;
    let (a, b) = tokio::join!(o.fx.send(o.req), o.fx.send(o.req));
    a.unwrap();
    b.unwrap();
    assert_eq!(p.count_path("/token"), 1);
    assert_eq!(targets(&t), vec![Some("Bearer at1".to_string()); 2]);
}

#[tokio::test]
async fn ac09_m_token_request_uses_request_proxy() {
    let p = provider();
    let t = serve_ok();
    let px = proxy(None);
    let mut r = request("R", "GET", &format!("{}/api", t.base));
    r.auth = Auth::Oauth2(cfg(OAuth2Grant::ClientCredentials, &p.base));
    r.settings.proxy = Some(px.url.clone());
    let ws = workspace(vec![collection("C", vec![Item::Request(r.clone())])]);
    let fx = open(&ws, opts(&store())).await;
    let _ = fx.ok(r.id).await;
    assert!(
        px.log().iter().any(|h| h.target.contains("/token")),
        "{:?}",
        px.log()
    );
    assert_eq!(p.count_path("/token"), 1);
}

// ---------------------------------------------------------------- AC-13.e

#[tokio::test]
async fn ac13_e_password_grant_form() {
    let p = provider();
    let t = serve_ok();
    let mut c = cfg(OAuth2Grant::Password, &p.base);
    c.username = Some("u".into());
    c.password = Some("p".into());
    let o = setup(c, &t, 0).await;
    let _ = o.fx.ok(o.req).await;
    let toks = token_hits(&p);
    assert_eq!(toks.len(), 1);
    let f = form(&toks[0]);
    assert_eq!(pick(&f, "grant_type"), Some("password"));
    assert_eq!(pick(&f, "username"), Some("u"));
    assert_eq!(pick(&f, "password"), Some("p"));
    assert_eq!(targets(&t), [Some("Bearer at1".to_string())]);
}

/// Device provider: `/device` gives `dc1`/`UC-123` with interval 5 s; each `/token`
/// poll answers the next scripted step (`token` = a token, else that error).
fn device_provider(polls: Vec<&'static str>) -> impl Fn(&Hit) -> Reply + Send + Sync + 'static {
    let script = Arc::new(Mutex::new(polls.into_iter()));
    move |h: &Hit| match h.path() {
        "/device" => Reply::json(
            200,
            r#"{"device_code":"dc1","user_code":"UC-123","verification_uri":"https://verify.example/","interval":5,"expires_in":600}"#,
        ),
        "/token" => match script.lock().unwrap().next() {
            Some("token") => token_json("dt1", None),
            Some(err) => Reply::json(400, &format!("{{\"error\":\"{err}\"}}")),
            None => Reply::json(400, r#"{"error":"expired_token"}"#),
        },
        _ => Reply::new(404, ""),
    }
}

async fn device_fx(p: &AsyncServer, t: &Server) -> (Fx, Id) {
    let mut r = request("R", "GET", &format!("{}/api", t.base));
    r.auth = Auth::Oauth2(cfg(OAuth2Grant::DeviceCode, &p.base));
    let ws = workspace(vec![collection("C", vec![Item::Request(r.clone())])]);
    (open(&ws, opts(&store())).await, r.id)
}

fn progress_of(rx: &mut tokio::sync::broadcast::Receiver<EngineEvent>, flow: &str) -> Vec<String> {
    let mut out = Vec::new();
    while let Ok(ev) = rx.try_recv() {
        if let EngineEvent::OAuth2Progress { flow_id, status } = ev
            && flow_id == flow
        {
            out.push(status);
        }
    }
    out
}

#[tokio::test(start_paused = true)]
async fn ac13_e_device_code_pending_slow_down_token_intervals() {
    let p = serve_async(device_provider(vec![
        "authorization_pending",
        "slow_down",
        "token",
    ]))
    .await;
    let t = serve_ok();
    let (fx, req) = device_fx(&p, &t).await;
    let mut events = fx.engine.subscribe_events();
    let flow = fx
        .engine
        .oauth2_authorize(req, SendContext::default())
        .await
        .unwrap();
    assert_eq!(flow.user_code.as_deref(), Some("UC-123"));
    assert_eq!(
        flow.verification_uri.as_deref(),
        Some("https://verify.example/")
    );
    let device = p.hits().into_iter().find(|h| h.path() == "/device");
    assert_eq!(device.map(|h| h.method), Some("POST".to_string()));

    let info = fx
        .engine
        .oauth2_wait(flow.flow_id.clone(), never())
        .await
        .unwrap();
    assert_eq!(info.token_type, "Bearer");
    let polls: Vec<(Hit, tokio::time::Instant)> = p
        .hits()
        .into_iter()
        .zip(p.stamps())
        .filter(|(h, _)| h.path() == "/token")
        .collect();
    assert_eq!(polls.len(), 3);
    let (d1, d2) = (polls[1].1 - polls[0].1, polls[2].1 - polls[1].1);
    assert!(
        d1 >= Duration::from_secs(5) && d1 < Duration::from_secs(6),
        "{d1:?}"
    );
    assert!(
        d2 >= Duration::from_secs(10) && d2 < Duration::from_secs(11),
        "{d2:?}"
    );
    for (h, _) in &polls {
        assert_eq!(pick(&form(h), "device_code"), Some("dc1"));
    }
    let statuses = progress_of(&mut events, &flow.flow_id);
    assert!(!statuses.is_empty(), "OAuth2Progress emitted for the flow");
}

#[tokio::test(start_paused = true)]
async fn ac13_e_device_code_denied_and_expired() {
    for (reply, code) in [
        ("access_denied", "auth.oauth2_denied"),
        ("expired_token", "auth.oauth2_expired"),
    ] {
        let p = serve_async(device_provider(vec![reply])).await;
        let t = serve_ok();
        let (fx, req) = device_fx(&p, &t).await;
        let flow = fx
            .engine
            .oauth2_authorize(req, SendContext::default())
            .await
            .unwrap();
        assert_eq!(
            err_code(fx.engine.oauth2_wait(flow.flow_id, never()).await),
            code
        );
        assert_eq!(fx.engine.oauth2_token_info(req).await.unwrap(), None);
    }
}

// ---------------------------------------------------------------- hardening

/// Like [`setup`], with the engine's own auth entropy (none injected).
async fn setup_system_entropy(auth: OAuth2Auth, target: &Server) -> O {
    let mut r = request("R", "GET", &format!("{}/api", target.base));
    r.auth = Auth::Oauth2(auth);
    let ws = workspace(vec![collection("C", vec![Item::Request(r.clone())])]);
    let st = store();
    let clock = Clock::at(T0);
    let options = SharedOptions {
        auth_entropy: None,
        ..options(&st, &clock)
    };
    let fx = open(&ws, options).await;
    O {
        fx,
        req: r.id,
        clock,
        store: st,
        ws,
    }
}

#[tokio::test]
async fn ac09_g_system_entropy_state_and_verifier_unpredictable() {
    let p = provider();
    let t = serve_ok();
    let o = setup_system_entropy(cfg(OAuth2Grant::AuthorizationCode, &p.base), &t).await;
    let (_, a, state_a) = login(&o, o.req, "c1").await;
    let (_, b, state_b) = login(&o, o.req, "c2").await;
    a.unwrap();
    b.unwrap();
    assert_ne!(state_a, state_b);
    let fixed_state = URL_SAFE_NO_PAD.encode(fixed_entropy()(16));
    for s in [&state_a, &state_b] {
        assert!(s.len() >= 22, "{s}");
        assert_ne!(s, &fixed_state);
    }
    let toks = token_hits(&p);
    assert_eq!(toks.len(), 2);
    let verifiers: Vec<String> = toks
        .iter()
        .map(|h| pick(&form(h), "code_verifier").unwrap().to_string())
        .collect();
    assert_ne!(verifiers[0], verifiers[1]);
    for v in &verifiers {
        assert!(v.len() >= 43, "{v}");
        assert_ne!(v, &pkce::verifier(&fixed_entropy()(32)));
    }
}

#[tokio::test]
async fn ac09_e_invalid_grant_auth_code_drops_stored_token() {
    let p = refresh_rejecting_provider();
    let t = serve_ok();
    let o = setup(cfg(OAuth2Grant::AuthorizationCode, &p.base), &t, 0).await;
    let (_, info, _) = login(&o, o.req, "c1").await;
    info.unwrap();
    let key = oauth2_key(o.ws.id, o.req, None);
    assert!(got(&o.store, &key).is_some());
    o.clock.set(T0 + 3600);
    assert_eq!(
        err_code(o.fx.send(o.req).await),
        "auth.oauth2_login_required"
    );
    assert_eq!(got(&o.store, &key), None);
    assert_eq!(o.fx.engine.oauth2_token_info(o.req).await.unwrap(), None);
    // No stale refresh token is tried again.
    let before = p.count_path("/token");
    assert_eq!(
        err_code(o.fx.send(o.req).await),
        "auth.oauth2_login_required"
    );
    assert_eq!(p.count_path("/token"), before);
}

#[tokio::test]
async fn ac09_k_preview_masks_stored_token_of_the_active_environment_only() {
    let p = provider();
    let t = serve_ok();
    let o = setup(cfg(OAuth2Grant::ClientCredentials, &p.base), &t, 2).await;
    let (e0, e1) = (o.ws.environments[0].id, o.ws.environments[1].id);
    let _ = o.fx.ok(o.req).await;

    // Another environment holds no token: no Authorization row.
    o.fx.select(e1).await;
    let curl =
        o.fx.engine
            .export_snippet(o.req, SnippetLang::Curl, EnvironmentSelection::Active)
            .await
            .unwrap()
            .text;
    assert!(
        !curl.to_ascii_lowercase().contains("authorization"),
        "{curl}"
    );

    // A new engine with the token only in the secret store.
    let other = engine_opts(options(&o.store, &o.clock));
    other.open_workspace(o.fx.root()).await.unwrap();
    other.select_environment(Some(e0)).await.unwrap();
    let curl = other
        .export_snippet(o.req, SnippetLang::Curl, EnvironmentSelection::Active)
        .await
        .unwrap()
        .text;
    assert!(curl.contains("Authorization: Bearer ***"), "{curl}");
    assert!(!curl.contains("at1"), "{curl}");
    other.select_environment(Some(e1)).await.unwrap();
    let curl = other
        .export_snippet(o.req, SnippetLang::Curl, EnvironmentSelection::Active)
        .await
        .unwrap()
        .text;
    assert!(
        !curl.to_ascii_lowercase().contains("authorization"),
        "{curl}"
    );
    assert_eq!(p.count_path("/token"), 1);
}

/// The whole HTTP response to a GET of `url`.
async fn http_get_text(url: &str) -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let rest = url.strip_prefix("http://").expect("http url");
    let (authority, path) = rest.split_once('/').unwrap();
    let mut tcp = tokio::net::TcpStream::connect(authority).await.unwrap();
    let head = format!("GET /{path} HTTP/1.1\r\nHost: {authority}\r\nConnection: close\r\n\r\n");
    tcp.write_all(head.as_bytes()).await.unwrap();
    let mut out = Vec::new();
    let _ = tcp.read_to_end(&mut out).await;
    String::from_utf8_lossy(&out).into_owned()
}

#[tokio::test]
async fn ac09_g_callback_page_in_user_language() {
    let p = provider();
    let t = serve_ok();
    let o = setup(cfg(OAuth2Grant::AuthorizationCode, &p.base), &t, 0).await;
    let snap = o.fx.engine.user_settings_snapshot();
    let mut settings = snap.settings;
    settings.language = Some("vi".into());
    o.fx.engine
        .set_user_settings_checked(settings, snap.revision)
        .unwrap();
    let flow =
        o.fx.engine
            .oauth2_authorize(o.req, SendContext::default())
            .await
            .unwrap();
    let wrong = format!("{}?code=c1&state=wrong", redirect_of(&flow));
    let (res, page) = tokio::join!(
        o.fx.engine.oauth2_wait(flow.flow_id.clone(), never()),
        http_get_text(&wrong)
    );
    assert_eq!(err_code(res), "auth.oauth2_state_mismatch");
    assert!(page.contains("<html lang=\"vi\">"), "{page}");
    assert!(page.contains("Đăng nhập thất bại"), "{page}");
}
