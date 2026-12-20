//! AC-09 (OAuth2 client credentials, cache, refresh, auth code + PKCE over loopback,
//! storage, preview, single-flight, proxy) and AC-13.e (password + device code).
//! Providers are local servers; the browser is replaced by an HTTP GET to the
//! redirect URI.

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sendrook_auth::pkce;
use sendrook_engine::SharedOptions;
use sendrook_model::{
    Auth, AuthPlacement, EnvironmentSelection, Extra, HeaderOriginKind, Id, Item, OAuth2Auth,
    OAuth2ClientAuth, OAuth2Flow, OAuth2Grant, RequestEdit, SendContext, SnippetLang, TokenInfo,
};

use crate::m3b::common::*;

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

fn grant(h: &Hit) -> String {
    pick(&form(h), "grant_type").unwrap_or_default().to_string()
}

fn token_json(at: &str, refresh: Option<&str>) -> Reply {
    let r = refresh
        .map(|r| format!(",\"refresh_token\":\"{r}\""))
        .unwrap_or_default();
    Reply::json(
        200,
        &format!("{{\"access_token\":\"{at}\",\"token_type\":\"Bearer\",\"expires_in\":3600{r}}}"),
    )
}

/// Provider issuing `at1`, `at2`, … per token request; refresh_token `rt1`.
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

struct O {
    fx: Fx,
    req: Id,
    clock: Clock,
    store: Arc<sendrook_storage::MemoryStore>,
    ws: sendrook_model::Workspace,
}

async fn setup(auth: OAuth2Auth, target: &Server, envs: usize) -> O {
    let mut r = request("R", "GET", &format!("{}/api", target.base));
    r.auth = Auth::Oauth2(auth);
    let mut ws = workspace(vec![collection("C", vec![Item::Request(r.clone())])]);
    for i in 0..envs {
        ws.environments.push(environment(&format!("E{i}"), vec![]));
    }
    let st = store();
    let clock = Clock::at(T0);
    let options = SharedOptions {
        auth_clock: Some(clock.auth()),
        ..opts(&st)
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

fn targets(srv: &Server) -> Vec<Option<String>> {
    srv.hits()
        .iter()
        .filter(|h| h.path() == "/api")
        .map(|h| h.header("authorization"))
        .collect()
}

/// Runs the auth-code flow: authorize, GET the redirect URI with `code=c1`, wait.
async fn login(
    o: &O,
) -> (
    OAuth2Flow,
    Result<TokenInfo, sendrook_engine::EngineError>,
    String,
) {
    let flow =
        o.fx.engine
            .oauth2_authorize(o.req, SendContext::default())
            .await
            .unwrap();
    let url = flow.authorize_url.clone().expect("authorize_url");
    let q = query_pairs(&url);
    let redirect = pick(&q, "redirect_uri").unwrap().to_string();
    let state = pick(&q, "state").unwrap().to_string();
    let cb = format!("{redirect}?code=c1&state={state}");
    let (info, _) = tokio::join!(
        o.fx.engine.oauth2_wait(flow.flow_id.clone(), never()),
        http_get(&cb)
    );
    (flow, info, state)
}

// ---------------------------------------------------------------- client credentials

#[tokio::test]
async fn ac09_a_client_credentials_basic_and_body_client_auth() {
    for client_auth in [OAuth2ClientAuth::Basic, OAuth2ClientAuth::Body] {
        let p = provider();
        let t = serve_ok();
        let mut c = cfg(OAuth2Grant::ClientCredentials, &p.base);
        c.client_auth = client_auth;
        let o = setup(c, &t, 0).await;
        let (_, sent, _) = o.fx.ok(o.req).await;
        let tok = p.hits().into_iter().find(|h| h.path() == "/token").unwrap();
        assert_eq!(tok.method, "POST");
        let f = form(&tok);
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
async fn ac09_b_token_request_has_own_masked_console_entry() {
    let p = provider();
    let t = serve_ok();
    let mut c = cfg(OAuth2Grant::ClientCredentials, &p.base);
    c.client_auth = OAuth2ClientAuth::Body;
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
    assert!(tok < main, "token entry first");
    let d = dump(&entries);
    assert!(!d.contains("csec"), "{d}");
    assert!(!d.contains("at1"), "{d}");
    assert!(d.contains("***"));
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

#[tokio::test]
async fn ac09_d_refresh_59s_before_expiry() {
    let p = serve(|h| match grant(h).as_str() {
        "refresh_token" => token_json("at2", Some("rt2")),
        _ => token_json("at1", Some("rt1")),
    });
    let t = serve_ok();
    let o = setup(cfg(OAuth2Grant::ClientCredentials, &p.base), &t, 0).await;
    let _ = o.fx.ok(o.req).await;
    o.clock.set(T0 + 3600 - 59);
    let _ = o.fx.ok(o.req).await;
    let refresh = p
        .hits()
        .into_iter()
        .rev()
        .find(|h| h.path() == "/token")
        .unwrap();
    let f = form(&refresh);
    assert_eq!(pick(&f, "grant_type"), Some("refresh_token"));
    assert_eq!(pick(&f, "refresh_token"), Some("rt1"));
    assert_eq!(targets(&t).last().unwrap().as_deref(), Some("Bearer at2"));
}

#[tokio::test]
async fn ac09_e_invalid_grant_refresh_client_credentials_refetches_silently() {
    let n = counter();
    let p = serve(move |h| match grant(h).as_str() {
        "refresh_token" => Reply::json(400, r#"{"error":"invalid_grant"}"#),
        _ => {
            let i = n.fetch_add(1, Ordering::SeqCst) + 1;
            token_json(&format!("at{i}"), Some("rt1"))
        }
    });
    let t = serve_ok();
    let o = setup(cfg(OAuth2Grant::ClientCredentials, &p.base), &t, 0).await;
    let _ = o.fx.ok(o.req).await;
    o.clock.set(T0 + 3600);
    let _ = o.fx.ok(o.req).await;
    assert_eq!(targets(&t).last().unwrap().as_deref(), Some("Bearer at2"));
}

#[tokio::test]
async fn ac09_e_invalid_grant_refresh_auth_code_needs_login() {
    let p = serve(|h| match grant(h).as_str() {
        "refresh_token" => Reply::json(400, r#"{"error":"invalid_grant"}"#),
        _ => token_json("at1", Some("rt1")),
    });
    let t = serve_ok();
    let o = setup(cfg(OAuth2Grant::AuthorizationCode, &p.base), &t, 0).await;
    let (_, info, _) = login(&o).await;
    info.unwrap();
    o.clock.set(T0 + 3600);
    assert_eq!(
        err_code(o.fx.send(o.req).await),
        "auth.oauth2_login_required"
    );
    assert!(targets(&t).is_empty());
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

// ---------------------------------------------------------------- authorization code + PKCE

#[tokio::test]
async fn ac09_g_auth_code_pkce_over_loopback() {
    let p = provider();
    let t = serve_ok();
    let o = setup(cfg(OAuth2Grant::AuthorizationCode, &p.base), &t, 0).await;
    let (flow, info, state) = login(&o).await;
    let url = flow.authorize_url.unwrap();
    assert!(url.starts_with(&format!("{}/authorize?", p.base)), "{url}");
    let q = query_pairs(&url);
    assert_eq!(pick(&q, "response_type"), Some("code"));
    assert_eq!(pick(&q, "client_id"), Some("cid"));
    let redirect = pick(&q, "redirect_uri").unwrap();
    assert!(
        redirect.starts_with("http://127.0.0.1:") && redirect.ends_with("/callback"),
        "{redirect}"
    );
    assert!(state.len() >= 22, "{state}");
    assert!(
        state
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    );
    assert_eq!(pick(&q, "code_challenge_method"), Some("S256"));
    let challenge = pick(&q, "code_challenge").unwrap().to_string();

    let info = info.unwrap();
    assert_eq!(info.token_type, "Bearer");
    let tok = p.hits().into_iter().find(|h| h.path() == "/token").unwrap();
    let f = form(&tok);
    assert_eq!(pick(&f, "grant_type"), Some("authorization_code"));
    assert_eq!(pick(&f, "code"), Some("c1"));
    let verifier = pick(&f, "code_verifier").unwrap();
    assert_eq!(pkce::challenge_s256(verifier), challenge);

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
    let url = flow.authorize_url.clone().unwrap();
    let redirect = pick(&query_pairs(&url), "redirect_uri")
        .unwrap()
        .to_string();
    let wrong = format!("{redirect}?code=c1&state=wrong");
    let (res, _) = tokio::join!(
        o.fx.engine.oauth2_wait(flow.flow_id.clone(), never()),
        http_get(&wrong)
    );
    assert_eq!(err_code(res), "auth.oauth2_state_mismatch");
    let authority = redirect
        .strip_prefix("http://")
        .unwrap()
        .split('/')
        .next()
        .unwrap()
        .to_string();
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(
        tokio::net::TcpStream::connect(&authority).await.is_err(),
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
}

/// A password flow (nothing to open) cancelled while its token request is in flight
/// ends as cancelled and stores no token.
#[tokio::test]
async fn ac09_h_cancel_interrupts_a_slow_password_token_request() {
    let p = serve(|h| {
        if h.path() == "/token" {
            token_json("late", None).delayed(Duration::from_secs(3))
        } else {
            Reply::new(404, "")
        }
    });
    let t = serve_ok();
    let mut c = cfg(OAuth2Grant::Password, &p.base);
    c.username = Some("u".into());
    c.password = Some("p".into());
    let o = setup(c, &t, 0).await;
    let flow =
        o.fx.engine
            .oauth2_authorize(o.req, SendContext::default())
            .await
            .unwrap();
    assert!(flow.authorize_url.is_none() && flow.verification_uri.is_none());
    let id = flow.flow_id.clone();
    let start = std::time::Instant::now();
    let (res, cancelled) = tokio::join!(o.fx.engine.oauth2_wait(id.clone(), never()), async {
        tokio::time::sleep(Duration::from_millis(300)).await;
        o.fx.engine.oauth2_cancel(id.clone()).await
    });
    cancelled.unwrap();
    assert_eq!(err_code(res), "auth.flow_unknown");
    assert!(
        start.elapsed() < Duration::from_secs(2),
        "{:?}",
        start.elapsed()
    );
    assert_eq!(p.count(), 1, "the token request was in flight");
    assert_eq!(o.fx.engine.oauth2_token_info(o.req).await.unwrap(), None);
}

#[tokio::test]
async fn ac09_i_listener_loopback_only_and_non_loopback_callback_rejected() {
    let p = provider();
    let t = serve_ok();
    let o = setup(cfg(OAuth2Grant::AuthorizationCode, &p.base), &t, 0).await;
    let flow =
        o.fx.engine
            .oauth2_authorize(o.req, SendContext::default())
            .await
            .unwrap();
    let url = flow.authorize_url.clone().unwrap();
    let redirect = pick(&query_pairs(&url), "redirect_uri")
        .unwrap()
        .to_string();
    let authority = redirect
        .strip_prefix("http://")
        .unwrap()
        .split('/')
        .next()
        .unwrap()
        .to_string();
    let port: u16 = authority.rsplit(':').next().unwrap().parse().unwrap();
    let tcp = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .unwrap();
    assert_eq!(tcp.peer_addr().unwrap().ip().to_string(), "127.0.0.1");
    drop(tcp);
    let _ = o.fx.engine.oauth2_cancel(flow.flow_id).await;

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
}

// ---------------------------------------------------------------- storage

#[tokio::test]
async fn ac09_j_token_in_secret_store_reused_per_env_and_fingerprint() {
    let p = provider();
    let t = serve_ok();
    let o = setup(cfg(OAuth2Grant::ClientCredentials, &p.base), &t, 2).await;
    let (e0, e1) = (o.ws.environments[0].id, o.ws.environments[1].id);
    let _ = o.fx.ok(o.req).await;
    let key = format!("sendrook/{}/oauth2/{}/{}", o.ws.id, o.req, e0);
    let stored: serde_json::Value =
        serde_json::from_str(&got(&o.store, &key).expect("token stored")).unwrap();
    assert_eq!(stored["access_token"], "at1");
    assert_eq!(stored["refresh_token"], "rt1");
    assert!(stored["fingerprint"].is_string());
    assert!(stored["expires_at"].is_string());
    assert!(grep_tree(o.fx.root(), "at1").is_empty());

    // A new engine on the same store reuses the token.
    let other = engine_opts(SharedOptions {
        auth_clock: Some(o.clock.auth()),
        ..opts(&o.store)
    });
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

    // Another environment → its own token.
    o.fx.select(e1).await;
    let _ = o.fx.ok(o.req).await;
    assert_eq!(p.count_path("/token"), 2);
    assert!(
        got(
            &o.store,
            &format!("sendrook/{}/oauth2/{}/{}", o.ws.id, o.req, e1)
        )
        .is_some()
    );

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
}

#[tokio::test]
async fn ac09_j_no_env_key_uses_none() {
    let p = provider();
    let t = serve_ok();
    let o = setup(cfg(OAuth2Grant::ClientCredentials, &p.base), &t, 0).await;
    let _ = o.fx.ok(o.req).await;
    let key = format!("sendrook/{}/oauth2/{}/none", o.ws.id, o.req);
    assert!(got(&o.store, &key).is_some());
    let info =
        o.fx.engine
            .oauth2_token_info(o.req)
            .await
            .unwrap()
            .expect("token info");
    assert!(info.has_refresh);
    o.fx.engine.oauth2_token_clear(o.req).await.unwrap();
    assert_eq!(o.fx.engine.oauth2_token_info(o.req).await.unwrap(), None);
}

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
    assert!(!curl.contains("at1") && !format!("{auto:?}").contains("at1"));
    assert_eq!(p.count_path("/token"), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_l_concurrent_sends_single_flight() {
    let n = counter();
    let p = serve(move |h| {
        let i = n.fetch_add(1, Ordering::SeqCst) + 1;
        let _ = h;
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
    let f = form(&p.hits().into_iter().find(|h| h.path() == "/token").unwrap());
    assert_eq!(pick(&f, "grant_type"), Some("password"));
    assert_eq!(pick(&f, "username"), Some("u"));
    assert_eq!(pick(&f, "password"), Some("p"));
    assert_eq!(targets(&t), [Some("Bearer at1".to_string())]);
}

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

#[tokio::test(start_paused = true)]
async fn ac13_e_device_code_pending_slow_down_token_intervals() {
    let p = serve_async(device_provider(vec![
        "authorization_pending",
        "slow_down",
        "token",
    ]))
    .await;
    let t = serve_ok();
    let mut r = request("R", "GET", &format!("{}/api", t.base));
    r.auth = Auth::Oauth2(cfg(OAuth2Grant::DeviceCode, &p.base));
    let ws = workspace(vec![collection("C", vec![Item::Request(r.clone())])]);
    let fx = open(&ws, opts(&store())).await;
    let flow = fx
        .engine
        .oauth2_authorize(r.id, SendContext::default())
        .await
        .unwrap();
    assert_eq!(flow.user_code.as_deref(), Some("UC-123"));
    assert_eq!(
        flow.verification_uri.as_deref(),
        Some("https://verify.example/")
    );
    let info = fx.engine.oauth2_wait(flow.flow_id, never()).await.unwrap();
    assert_eq!(info.token_type, "Bearer");
    let polls: Vec<tokio::time::Instant> = p
        .hits()
        .iter()
        .zip(p.stamps())
        .filter(|(h, _)| h.path() == "/token")
        .map(|(_, t)| t)
        .collect();
    assert_eq!(polls.len(), 3);
    let (d1, d2) = (polls[1] - polls[0], polls[2] - polls[1]);
    assert!(
        d1 >= Duration::from_secs(5) && d1 < Duration::from_secs(6),
        "{d1:?}"
    );
    assert!(
        d2 >= Duration::from_secs(10) && d2 < Duration::from_secs(11),
        "{d2:?}"
    );
    let f = query_pairs(&format!("?{}", p.hits().last().unwrap().body_text()));
    assert_eq!(pick(&f, "device_code"), Some("dc1"));
}

#[tokio::test(start_paused = true)]
async fn ac13_e_device_code_denied_and_expired() {
    for (reply, code) in [
        ("access_denied", "auth.oauth2_denied"),
        ("expired_token", "auth.oauth2_expired"),
    ] {
        let p = serve_async(device_provider(vec![reply])).await;
        let t = serve_ok();
        let mut r = request("R", "GET", &format!("{}/api", t.base));
        r.auth = Auth::Oauth2(cfg(OAuth2Grant::DeviceCode, &p.base));
        let ws = workspace(vec![collection("C", vec![Item::Request(r.clone())])]);
        let fx = open(&ws, opts(&store())).await;
        let flow = fx
            .engine
            .oauth2_authorize(r.id, SendContext::default())
            .await
            .unwrap();
        assert_eq!(
            err_code(fx.engine.oauth2_wait(flow.flow_id, never()).await),
            code
        );
    }
}
