//! T12: request auth through the engine (D3) — inheritance, every header/query
//! scheme on the wire with an `auth` origin, user headers winning, console
//! masking, `inherited_auth`, Digest/SigV4/JWT/OAuth1 dispatch via `execute`.
//!
//! Clauses: AC-07.a, AC-07.b, AC-07.c, AC-07.d, AC-07.e, AC-07.f, AC-07.g,
//! AC-07.h, AC-08.a, AC-08.f, AC-13.a, AC-13.c, AC-13.d, AC-13.f.

#[path = "acceptance_m3/common.rs"]
mod common;

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use sendrook_auth::digest::{self, DigestCredentials};
use sendrook_auth::jwt::{self, JwtInput};
use sendrook_auth::oauth1::{self, OAuth1Input};
use sendrook_auth::sigv4::{self, SigV4Input};
use sendrook_engine::{
    AuthClock, AuthEntropy, CancellationToken, Engine, EngineShared, SharedOptions,
};
use sendrook_model::{
    ApiKeyAuth, Auth, AuthPlacement, AwsSigV4Auth, BasicAuth, BearerAuth, Body, ConsoleEntry,
    ConsoleFilter, DigestAuth, Extra, HeaderOrigin, HeaderOriginKind, Id, InheritedAuth, Item,
    JwtAlgorithm, JwtAuth, OAuth1Auth, OAuth1Method, OAuth1Placement, Request, SendContext,
    SentRequest,
};

use common::{
    Fx, Hit, Reply, Server, collection, environment, err_code, folder, kv, request, sent_header,
    sent_values, serve, serve_ok, var, with_code, workspace,
};

// ---------------------------------------------------------------- fixtures

/// Injected auth clock: 2023-11-14T22:13:20Z.
const NOW_SECS: u64 = 1_700_000_000;
const AMZ_DATE: &str = "20231114T221320Z";
const CREDENTIAL: &str = "AKID/20231114/us-east-1/execute-api/aws4_request";
/// Hex SHA-256 of the empty body.
const EMPTY_SHA256: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
/// PKCS#8 RSA key (RFC 7515 A.2).
const RSA_PEM: &str = include_str!("../../auth/tests/fixtures/jwt/rsa_rfc7515_a2.pem");

fn now() -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(NOW_SECS)
}

/// Engine with the injected auth clock and entropy (every byte `0xab`).
fn auth_engine() -> Engine {
    Engine::with_shared(
        EngineShared::new(SharedOptions {
            auth_clock: Some(Arc::new(now) as AuthClock),
            auth_entropy: Some(Arc::new(|n: usize| vec![0xab_u8; n]) as AuthEntropy),
            ..SharedOptions::new(sendrook_test_support::memory_stores())
        })
        .unwrap(),
    )
}

fn basic(username: &str, password: &str) -> Auth {
    Auth::Basic(BasicAuth {
        username: username.into(),
        password: password.into(),
        extra: Extra::new(),
    })
}

fn bearer(token: &str) -> Auth {
    Auth::Bearer(BearerAuth {
        token: token.into(),
        prefix: None,
        extra: Extra::new(),
    })
}

fn api_key(key: &str, value: &str, add_to: AuthPlacement) -> Auth {
    Auth::ApiKey(ApiKeyAuth {
        key: key.into(),
        value: value.into(),
        add_to,
        extra: Extra::new(),
    })
}

fn sigv4_auth(add_to: AuthPlacement, session_token: Option<&str>) -> Auth {
    Auth::AwsSigv4(AwsSigV4Auth {
        access_key: "AKID".into(),
        secret_key: "SECRET".into(),
        session_token: session_token.map(str::to_owned),
        region: "us-east-1".into(),
        service: "execute-api".into(),
        add_to,
        extra: Extra::new(),
    })
}

fn jwt_hs256(add_to: AuthPlacement, prefix: Option<&str>, query_key: Option<&str>) -> JwtAuth {
    JwtAuth {
        algorithm: JwtAlgorithm::Hs256,
        secret: Some("sekret".into()),
        secret_base64: false,
        private_key: None,
        key_path: None,
        header_json: None,
        payload_json: r#"{"sub":"u1"}"#.into(),
        add_to,
        prefix: prefix.map(str::to_owned),
        query_key: query_key.map(str::to_owned),
        extra: Extra::new(),
    }
}

fn oauth1_auth(add_to: OAuth1Placement) -> Auth {
    Auth::Oauth1(OAuth1Auth {
        signature_method: OAuth1Method::HmacSha1,
        consumer_key: "ck".into(),
        consumer_secret: Some("cs".into()),
        token: Some("tok1".into()),
        token_secret: Some("ts".into()),
        callback: None,
        verifier: None,
        realm: None,
        add_to,
        include_body_hash: false,
        extra: Extra::new(),
    })
}

/// Collection "Users" ⊃ folder "Outer" ⊃ folder "Inner" ⊃ request "R".
struct Tree {
    fx: Fx,
    col: Id,
    outer: Id,
    inner: Id,
    req: Id,
}

struct Levels {
    col: Auth,
    outer: Auth,
    inner: Auth,
    /// Variables of folder "Inner".
    inner_vars: Vec<(&'static str, &'static str)>,
    /// Rows of the selected environment (none selected when empty).
    env: Vec<(&'static str, &'static str)>,
}

impl Default for Levels {
    fn default() -> Self {
        Levels {
            col: Auth::Inherit,
            outer: Auth::Inherit,
            inner: Auth::Inherit,
            inner_vars: vec![],
            env: vec![],
        }
    }
}

async fn tree(levels: Levels, req: Request) -> Tree {
    let req_id = req.id;
    let mut inner = folder("Inner", vec![Item::Request(req)]);
    inner.auth = levels.inner;
    inner.variables = levels.inner_vars.iter().map(|(k, v)| var(k, v)).collect();
    let mut outer = folder("Outer", vec![Item::Folder(inner.clone())]);
    outer.auth = levels.outer;
    let mut col = collection("Users", vec![Item::Folder(outer.clone())]);
    col.auth = levels.col;
    let (col_id, outer_id, inner_id) = (col.id, outer.id, inner.id);
    let mut ws = workspace(vec![col]);
    let env = (!levels.env.is_empty()).then(|| {
        let rows = levels.env.iter().map(|(k, v)| var(k, v)).collect();
        environment("Dev", rows)
    });
    if let Some(env) = &env {
        ws.environments.push(env.clone());
    }
    let fx = Fx::open_on(&ws, auth_engine()).await;
    if let Some(env) = env {
        fx.select(env.id).await;
    }
    Tree {
        fx,
        col: col_id,
        outer: outer_id,
        inner: inner_id,
        req: req_id,
    }
}

fn req(server: &Server, auth: Auth) -> Request {
    let mut r = request("R", "GET", &format!("{}/p", server.base));
    r.auth = auth;
    r
}

fn auth_origin(id: Id, name: &str) -> HeaderOrigin {
    HeaderOrigin {
        kind: HeaderOriginKind::Auth,
        id: Some(id),
        name: Some(name.into()),
    }
}

fn has_header(sent: &SentRequest, name: &str) -> bool {
    sent.headers
        .iter()
        .any(|h| h.name.eq_ignore_ascii_case(name))
}

/// The newest console entry, in full.
fn newest_entry(engine: &Engine) -> ConsoleEntry {
    let snap = engine.console_list(ConsoleFilter::default());
    let newest = snap.entries.first().expect("a console entry");
    engine.console_get(newest.id).unwrap()
}

fn entry_header(entry: &ConsoleEntry, name: &str) -> String {
    let sent = entry.sent.as_ref().expect("entry has the sent request");
    sent_header(sent, name).value.clone()
}

/// `k="v", k2=v2` → lower-cased name → unquoted value.
fn auth_params(s: &str) -> BTreeMap<String, String> {
    s.split(',')
        .filter_map(|p| p.trim().split_once('='))
        .map(|(k, v)| {
            (
                k.trim().to_ascii_lowercase(),
                v.trim().trim_matches('"').to_owned(),
            )
        })
        .collect()
}

/// Percent- and `+`-decoding.
fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let hex = |i: usize| b.get(i).and_then(|c| char::from(*c).to_digit(16));
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        match (b[i], hex(i + 1), hex(i + 2)) {
            (b'+', ..) => out.push(b' '),
            (b'%', Some(h), Some(l)) => {
                out.push((h * 16 + l) as u8);
                i += 2;
            }
            (c, ..) => out.push(c),
        }
        i += 1;
    }
    String::from_utf8(out).unwrap()
}

/// `a=1&b=2` → decoded pairs.
fn pairs(query: &str) -> Vec<(String, String)> {
    query
        .split('&')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let (k, v) = p.split_once('=').unwrap_or((p, ""));
            (decode(k), decode(v))
        })
        .collect()
}

fn base64url_decode(s: &str) -> Vec<u8> {
    let val = |c: u8| -> u32 {
        match c {
            b'A'..=b'Z' => (c - b'A') as u32,
            b'a'..=b'z' => (c - b'a' + 26) as u32,
            b'0'..=b'9' => (c - b'0' + 52) as u32,
            b'-' => 62,
            b'_' => 63,
            _ => panic!("not base64url: {c}"),
        }
    };
    let mut out = Vec::new();
    let (mut acc, mut bits) = (0u32, 0);
    for c in s.bytes() {
        acc = (acc << 6) | val(c);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    out
}

// ---------------------------------------------------------------- AC-07.a/b inheritance

#[tokio::test]
async fn ac07_a_collection_basic_sent_with_collection_auth_origin() {
    let server = serve_ok();
    let t = tree(
        Levels {
            col: basic("u", "p"),
            ..Levels::default()
        },
        req(&server, Auth::Inherit),
    )
    .await;
    let (_, sent, _) = t.fx.ok(t.req).await;
    assert_eq!(sent_values(&sent, "Authorization"), ["Basic dTpw"]);
    assert_eq!(
        sent_header(&sent, "Authorization").origin,
        auth_origin(t.col, "Users")
    );
    assert_eq!(server.last().header_all("authorization"), ["Basic dTpw"]);
}

#[tokio::test]
async fn ac07_b_folder_bearer_overrides_collection() {
    let server = serve_ok();
    let t = tree(
        Levels {
            col: basic("u", "p"),
            inner: bearer("{{token}}"),
            env: vec![("token", "t1")],
            ..Levels::default()
        },
        req(&server, Auth::Inherit),
    )
    .await;
    let (_, sent, _) = t.fx.ok(t.req).await;
    assert_eq!(sent_values(&sent, "Authorization"), ["Bearer t1"]);
    assert_eq!(
        sent_header(&sent, "Authorization").origin,
        auth_origin(t.inner, "Inner")
    );
    assert_eq!(server.last().header_all("authorization"), ["Bearer t1"]);
}

#[tokio::test]
async fn ac07_b_inner_inherit_takes_outer_folder() {
    let server = serve_ok();
    let t = tree(
        Levels {
            col: basic("u", "p"),
            outer: bearer("o1"),
            ..Levels::default()
        },
        req(&server, Auth::Inherit),
    )
    .await;
    let (_, sent, _) = t.fx.ok(t.req).await;
    assert_eq!(sent_values(&sent, "Authorization"), ["Bearer o1"]);
    assert_eq!(
        sent_header(&sent, "Authorization").origin,
        auth_origin(t.outer, "Outer")
    );
}

#[tokio::test]
async fn ac07_b_request_none_sends_no_authorization() {
    let server = serve_ok();
    let t = tree(
        Levels {
            col: basic("u", "p"),
            inner: bearer("t1"),
            ..Levels::default()
        },
        req(&server, Auth::None),
    )
    .await;
    let (_, sent, _) = t.fx.ok(t.req).await;
    assert!(!has_header(&sent, "Authorization"), "{:?}", sent.headers);
    assert!(server.last().header("authorization").is_none());
}

#[tokio::test]
async fn ac07_b_every_level_inherit_sends_no_auth() {
    let server = serve_ok();
    let t = tree(Levels::default(), req(&server, Auth::Inherit)).await;
    let (_, sent, _) = t.fx.ok(t.req).await;
    assert!(!has_header(&sent, "Authorization"), "{:?}", sent.headers);
    assert!(
        sent.headers
            .iter()
            .all(|h| h.origin.kind != HeaderOriginKind::Auth),
        "{:?}",
        sent.headers
    );
    assert!(server.last().header("authorization").is_none());
}

// ---------------------------------------------------------------- AC-07.c API key

#[tokio::test]
async fn ac07_c_api_key_header_with_auth_origin() {
    let server = serve_ok();
    let t = tree(
        Levels::default(),
        req(&server, api_key("X-Token", "k1", AuthPlacement::Header)),
    )
    .await;
    let (_, sent, _) = t.fx.ok(t.req).await;
    assert_eq!(sent_values(&sent, "X-Token"), ["k1"]);
    assert_eq!(
        sent_header(&sent, "X-Token").origin,
        auth_origin(t.req, "R")
    );
    assert_eq!(server.last().header_all("x-token"), ["k1"]);
}

#[tokio::test]
async fn ac07_c_api_key_query_after_request_params() {
    let server = serve_ok();
    let mut r = req(&server, api_key("api_key", "k1", AuthPlacement::Query));
    r.params = vec![kv("a", "1")];
    let t = tree(Levels::default(), r).await;
    let (_, sent, _) = t.fx.ok(t.req).await;
    let hit = server.last();
    assert_eq!(hit.path(), "/p");
    assert_eq!(hit.query(), "a=1&api_key=k1");
    assert!(sent.url.ends_with("/p?a=1&api_key=k1"), "{}", sent.url);
}

// ---------------------------------------------------------------- AC-07.d interpolation

#[tokio::test]
async fn ac07_d_collection_auth_uses_variables_of_the_sending_request() {
    let server = serve_ok();
    let t = tree(
        Levels {
            col: bearer("{{token}}"),
            inner_vars: vec![("token", "fv")],
            ..Levels::default()
        },
        req(&server, Auth::Inherit),
    )
    .await;
    let (_, sent, _) = t.fx.ok(t.req).await;
    assert_eq!(sent_values(&sent, "Authorization"), ["Bearer fv"]);
    assert_eq!(
        sent_header(&sent, "Authorization").origin,
        auth_origin(t.col, "Users")
    );
}

#[tokio::test]
async fn ac07_d_undefined_in_token_is_sent_literally_with_warning() {
    let server = serve_ok();
    let t = tree(
        Levels {
            col: bearer("{{nope}}"),
            ..Levels::default()
        },
        req(&server, Auth::Inherit),
    )
    .await;
    let (_, sent, warnings) = t.fx.ok(t.req).await;
    assert_eq!(sent_values(&sent, "Authorization"), ["Bearer {{nope}}"]);
    assert_eq!(
        server.last().header_all("authorization"),
        ["Bearer {{nope}}"]
    );
    assert!(
        with_code(&warnings, "template.undefined").iter().any(|d| {
            d.args.get("name").map(String::as_str) == Some("nope")
                && d.args.get("field").map(String::as_str) == Some("auth.token")
        }),
        "{warnings:?}"
    );
}

// ---------------------------------------------------------------- AC-07.e user header wins

#[tokio::test]
async fn ac07_e_user_authorization_header_wins_with_warning() {
    let server = serve_ok();
    let mut r = req(&server, bearer("t1"));
    r.headers = vec![kv("authorization", "mine")];
    let t = tree(Levels::default(), r).await;
    let (_, sent, warnings) = t.fx.ok(t.req).await;
    assert_eq!(sent_values(&sent, "Authorization"), ["mine"]);
    assert_eq!(
        sent_header(&sent, "Authorization").origin.kind,
        HeaderOriginKind::Request
    );
    assert_eq!(server.last().header_all("authorization"), ["mine"]);
    assert!(overridden(&warnings, "authorization"), "{warnings:?}");
}

#[tokio::test]
async fn ac07_e_user_header_named_like_api_key_wins_case_insensitively() {
    let server = serve_ok();
    let mut r = req(&server, api_key("X-Token", "k1", AuthPlacement::Header));
    r.headers = vec![kv("x-token", "mine")];
    let t = tree(Levels::default(), r).await;
    let (_, sent, warnings) = t.fx.ok(t.req).await;
    assert_eq!(sent_values(&sent, "X-Token"), ["mine"]);
    assert_eq!(
        sent_header(&sent, "X-Token").origin.kind,
        HeaderOriginKind::Request
    );
    assert_eq!(server.last().header_all("x-token"), ["mine"]);
    assert!(overridden(&warnings, "x-token"), "{warnings:?}");
}

/// An `auth.header_overridden` warning names header `name` (any case).
fn overridden(warnings: &[sendrook_model::Diagnostic], name: &str) -> bool {
    with_code(warnings, "auth.header_overridden")
        .iter()
        .any(|d| {
            d.args
                .get("name")
                .is_some_and(|n| n.eq_ignore_ascii_case(name))
        })
}

// ---------------------------------------------------------------- AC-07.f console masking

/// Sends `auth` from request "R" and returns the console entry + what the server got.
async fn console_of(auth: Auth, env: Vec<(&'static str, &'static str)>) -> (ConsoleEntry, Hit) {
    let server = serve_ok();
    let t = tree(
        Levels {
            env,
            ..Levels::default()
        },
        req(&server, auth),
    )
    .await;
    t.fx.ok(t.req).await;
    (newest_entry(&t.fx.engine), server.last())
}

fn json(entry: &ConsoleEntry) -> String {
    serde_json::to_string(entry).unwrap()
}

#[tokio::test]
async fn ac07_f_console_masks_basic_bearer_and_api_key() {
    let (entry, _) = console_of(basic("u", "p"), vec![]).await;
    assert_eq!(entry_header(&entry, "Authorization"), "***");
    assert!(!json(&entry).contains("dTpw"));

    let (entry, _) = console_of(bearer("{{token}}"), vec![("token", "t1")]).await;
    assert_eq!(entry_header(&entry, "Authorization"), "***");

    let (entry, hit) = console_of(api_key("X-Token", "k1", AuthPlacement::Header), vec![]).await;
    assert_eq!(hit.header("x-token").as_deref(), Some("k1"));
    assert_eq!(entry_header(&entry, "X-Token"), "***");

    let (entry, hit) = console_of(api_key("api_key", "k1", AuthPlacement::Query), vec![]).await;
    assert_eq!(hit.query(), "api_key=k1");
    assert!(entry.url.ends_with("api_key=***"), "{}", entry.url);
    let sent = entry.sent.as_ref().unwrap();
    assert!(sent.url.ends_with("api_key=***"), "{}", sent.url);
}

#[tokio::test]
async fn ac07_f_console_masks_sigv4_signature_and_session_token() {
    let (entry, hit) = console_of(sigv4_auth(AuthPlacement::Header, Some("st1")), vec![]).await;
    assert_eq!(hit.header("x-amz-security-token").as_deref(), Some("st1"));
    let signature = auth_params(&hit.header("authorization").unwrap())
        .remove("signature")
        .unwrap();
    assert_eq!(entry_header(&entry, "Authorization"), "***");
    assert_eq!(entry_header(&entry, "X-Amz-Security-Token"), "***");
    let text = json(&entry);
    assert!(!text.contains(&signature));
    assert!(!text.contains("st1"));
}

#[tokio::test]
async fn ac07_f_console_masks_user_set_amz_security_token() {
    let server = serve_ok();
    let mut r = req(&server, Auth::None);
    r.headers = vec![kv("X-Amz-Security-Token", "tok123")];
    let t = tree(Levels::default(), r).await;
    t.fx.ok(t.req).await;
    assert_eq!(
        server.last().header("x-amz-security-token").as_deref(),
        Some("tok123")
    );
    let entry = newest_entry(&t.fx.engine);
    assert_eq!(entry_header(&entry, "X-Amz-Security-Token"), "***");
    assert!(!json(&entry).contains("tok123"));
}

/// The console entry shows neither `value` nor any percent-encoding of it.
fn hides_everywhere(entry: &ConsoleEntry, value: &str) {
    let text = json(entry);
    let upper: String = value
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                char::from(b).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect();
    for form in [value.to_owned(), upper.clone(), upper.to_lowercase()] {
        assert!(!text.contains(&form), "{form} in {text}");
    }
}

#[tokio::test]
async fn ac07_f_console_masks_sigv4_query_session_token_and_signature() {
    let token = "sess/tok+en=";
    let (entry, hit) = console_of(sigv4_auth(AuthPlacement::Query, Some(token)), vec![]).await;
    let got: BTreeMap<String, String> = pairs(hit.query()).into_iter().collect();
    assert_eq!(
        got.get("X-Amz-Security-Token").map(String::as_str),
        Some(token)
    );
    let signature = got.get("X-Amz-Signature").expect("signature in the query");
    let sent = &entry.sent.as_ref().unwrap().url;
    for name in [
        "X-Amz-Security-Token",
        "X-Amz-Signature",
        "X-Amz-Credential",
    ] {
        assert!(sent.contains(&format!("{name}=***")), "{sent}");
    }
    hides_everywhere(&entry, token);
    hides_everywhere(&entry, signature);
}

#[tokio::test]
async fn ac07_f_console_masks_encoded_api_key_under_a_custom_query_name() {
    let value = "k/e+y=1";
    let (entry, hit) = console_of(api_key("key", value, AuthPlacement::Query), vec![]).await;
    let got: BTreeMap<String, String> = pairs(hit.query()).into_iter().collect();
    assert_eq!(got.get("key").map(String::as_str), Some(value));
    let sent = &entry.sent.as_ref().unwrap().url;
    assert!(sent.contains("key=***"), "{sent}");
    hides_everywhere(&entry, value);
}

#[tokio::test]
async fn ac07_f_console_masks_jwt_in_query() {
    let auth = Auth::Jwt(jwt_hs256(AuthPlacement::Query, None, Some("jt")));
    let (entry, hit) = console_of(auth, vec![]).await;
    let token = pairs(hit.query())
        .into_iter()
        .find(|(k, _)| k == "jt")
        .map(|(_, v)| v)
        .expect("jt in the query");
    assert!(entry.url.contains("jt=***"), "{}", entry.url);
    assert!(!json(&entry).contains(&token));
}

#[tokio::test]
async fn ac07_f_console_masks_oauth1_token_and_signature() {
    let (entry, hit) = console_of(oauth1_auth(OAuth1Placement::Query), vec![]).await;
    let got: BTreeMap<String, String> = pairs(hit.query()).into_iter().collect();
    let signature = got.get("oauth_signature").expect("signature in the query");
    assert_eq!(got.get("oauth_token").map(String::as_str), Some("tok1"));
    assert!(entry.url.contains("oauth_token=***"), "{}", entry.url);
    assert!(entry.url.contains("oauth_signature=***"), "{}", entry.url);
    let text = json(&entry);
    assert!(!text.contains("tok1"));
    assert!(!text.contains(signature.as_str()));

    let (entry, hit) = console_of(oauth1_auth(OAuth1Placement::Header), vec![]).await;
    let header = hit.header("authorization").unwrap();
    assert!(header.starts_with("OAuth "), "{header}");
    assert_eq!(entry_header(&entry, "Authorization"), "***");
    let signature = auth_params(header.trim_start_matches("OAuth "))
        .remove("oauth_signature")
        .unwrap();
    let text = json(&entry);
    assert!(!text.contains("tok1"));
    assert!(!text.contains(&signature));
}

// ---------------------------------------------------------------- AC-07.g inherited_auth

#[tokio::test]
async fn ac07_g_inherited_auth_names_the_owner() {
    let server = serve_ok();
    let t = tree(
        Levels {
            col: basic("u", "p"),
            ..Levels::default()
        },
        req(&server, Auth::Inherit),
    )
    .await;
    assert_eq!(
        t.fx.engine.inherited_auth(t.req).await.unwrap(),
        InheritedAuth {
            auth: basic("u", "p"),
            owner: Some(HeaderOrigin {
                kind: HeaderOriginKind::Collection,
                id: Some(t.col),
                name: Some("Users".into()),
            }),
        }
    );

    let t = tree(
        Levels {
            col: basic("u", "p"),
            outer: bearer("{{token}}"),
            ..Levels::default()
        },
        req(&server, Auth::Inherit),
    )
    .await;
    assert_eq!(
        t.fx.engine.inherited_auth(t.req).await.unwrap(),
        InheritedAuth {
            auth: bearer("{{token}}"),
            owner: Some(HeaderOrigin {
                kind: HeaderOriginKind::Folder,
                id: Some(t.outer),
                name: Some("Outer".into()),
            }),
        }
    );
}

#[tokio::test]
async fn ac07_g_request_with_own_auth_has_no_owner() {
    let server = serve_ok();
    let t = tree(
        Levels {
            col: basic("u", "p"),
            ..Levels::default()
        },
        req(&server, bearer("mine")),
    )
    .await;
    assert_eq!(
        t.fx.engine.inherited_auth(t.req).await.unwrap(),
        InheritedAuth {
            auth: bearer("mine"),
            owner: None,
        }
    );
}

// ---------------------------------------------------------------- AC-07.h / AC-13.f same wire

async fn execute_and_tab(t: &Tree) -> (SentRequest, SentRequest) {
    let (_, executed, _) = t.fx.ok(t.req).await;
    let view =
        t.fx.engine
            .send_for_tab(
                "tab-1",
                t.req,
                SendContext::default(),
                CancellationToken::new(),
            )
            .await
            .unwrap()
            .expect("a response view");
    (executed, view.sent.expect("view has the sent request"))
}

#[tokio::test]
async fn ac07_h_execute_and_send_for_tab_send_the_same_basic_request() {
    let server = serve_ok();
    let t = tree(
        Levels {
            col: basic("u", "p"),
            ..Levels::default()
        },
        req(&server, Auth::Inherit),
    )
    .await;
    let (executed, tab) = execute_and_tab(&t).await;
    assert_eq!(executed.method, tab.method);
    assert_eq!(executed.url, tab.url);
    assert_eq!(executed.headers, tab.headers);
    assert_eq!(sent_values(&tab, "Authorization"), ["Basic dTpw"]);
}

#[tokio::test]
async fn ac13_f_execute_and_send_for_tab_send_the_same_jwt() {
    let server = serve_ok();
    let auth = Auth::Jwt(jwt_hs256(AuthPlacement::Header, None, None));
    let t = tree(Levels::default(), req(&server, auth)).await;
    let (executed, tab) = execute_and_tab(&t).await;
    assert_eq!(executed.method, tab.method);
    assert_eq!(executed.url, tab.url);
    assert_eq!(executed.headers, tab.headers);
    assert!(sent_values(&tab, "Authorization")[0].starts_with("Bearer "));
}

// ---------------------------------------------------------------- AC-08.a Digest

const CHALLENGE: &str = r#"Digest realm="r", nonce="n1", qop="auth", algorithm=MD5"#;

/// 401 + challenge without `Authorization`; 200 when the response verifies.
fn digest_route(hit: &Hit) -> Reply {
    let Some(value) = hit.header("authorization") else {
        return Reply::new(401, "").header("WWW-Authenticate", CHALLENGE);
    };
    let p = auth_params(value.trim_start_matches("Digest "));
    let cnonce = p.get("cnonce").cloned().unwrap_or_default();
    let ch = &digest::parse_challenges(CHALLENGE).unwrap()[0];
    let cred = DigestCredentials {
        username: "u".into(),
        password: "p".into(),
    };
    let want = digest::respond(ch, &cred, &hit.method, hit.path(), &hit.body, &cnonce, 1).unwrap();
    let want_response = auth_params(want.trim_start_matches("Digest ")).remove("response");
    if p.get("response") == want_response.as_ref() && p.get("uri").map(String::as_str) == Some("/p")
    {
        Reply::ok()
    } else {
        Reply::new(403, "bad digest")
    }
}

#[tokio::test]
async fn ac08_a_digest_answers_the_challenge_once_through_execute() {
    let server = serve(digest_route);
    let auth = Auth::Digest(DigestAuth {
        username: "u".into(),
        password: "p".into(),
        algorithm: None,
        qop: None,
        extra: Extra::new(),
    });
    let t = tree(Levels::default(), req(&server, auth)).await;
    let (response, sent, _) = t.fx.ok(t.req).await;
    assert_eq!(response.status, 200);
    assert_eq!(server.count(), 2);
    let value = sent_values(&sent, "Authorization")
        .pop()
        .expect("SentRequest is the second request");
    assert!(value.starts_with("Digest "), "{value}");
    let p = auth_params(value.trim_start_matches("Digest "));
    assert_eq!(p.get("username").map(String::as_str), Some("u"));
    assert_eq!(p.get("nonce").map(String::as_str), Some("n1"));
    assert_eq!(p.get("nc").map(String::as_str), Some("00000001"));
    assert!(p.get("cnonce").is_some_and(|c| !c.is_empty()), "{value}");
}

// ---------------------------------------------------------------- AC-08.f cross-origin redirect

#[tokio::test]
async fn ac08_f_cross_origin_redirect_drops_auth_headers() {
    for auth in [
        basic("u", "p"),
        api_key("X-Token", "k1", AuthPlacement::Header),
        sigv4_auth(AuthPlacement::Header, Some("st1")),
    ] {
        let other = serve_ok();
        let location = format!("http://localhost:{}/b", other.port);
        let first = serve(move |_| Reply::new(302, "").header("Location", &location));
        let mut r = req(&first, auth.clone());
        r.headers = vec![kv("Cookie", "c=1"), kv("Proxy-Authorization", "Basic eDp5")];
        let t = tree(Levels::default(), r).await;
        let (response, _, _) = t.fx.ok(t.req).await;
        assert_eq!(response.status, 200, "{auth:?}");
        assert_eq!(first.count(), 1);
        assert_eq!(other.count(), 1, "{auth:?}");
        let hop = other.last();
        for name in [
            "authorization",
            "x-token",
            "x-amz-security-token",
            "cookie",
            "proxy-authorization",
        ] {
            assert!(hop.header(name).is_none(), "{auth:?}: {name} sent: {hop:?}");
        }
        let hit = first.last();
        assert!(
            hit.header("authorization").is_some() || hit.header("x-token").is_some(),
            "first hop carries the auth: {hit:?}"
        );
    }
}

#[tokio::test]
async fn ac08_f_cross_origin_hop_does_not_answer_digest_challenge() {
    let other = serve(|_| Reply::new(401, "").header("WWW-Authenticate", CHALLENGE));
    let location = format!("http://localhost:{}/b", other.port);
    // Origin A: Digest challenge, then a redirect to origin B once answered.
    let first = serve(move |hit| match digest_route(hit).status {
        200 => Reply::new(302, "").header("Location", &location),
        _ => digest_route(hit),
    });
    let auth = Auth::Digest(DigestAuth {
        username: "u".into(),
        password: "p".into(),
        algorithm: None,
        qop: None,
        extra: Extra::new(),
    });
    let t = tree(Levels::default(), req(&first, auth)).await;
    t.fx.ok(t.req).await;
    assert_eq!(first.count(), 2, "challenge + answered request on origin A");
    assert_eq!(other.count(), 1, "origin B is not retried with Digest");
    let hop = other.last();
    assert!(hop.header("authorization").is_none(), "{hop:?}");
}

// ---------------------------------------------------------------- AC-13.a SigV4

/// Recomputes the SigV4 signature of `hit` with `sigv4::sign`.
fn sigv4_check(hit: &Hit, add_to: AuthPlacement, token: Option<&str>) -> Result<(), String> {
    let host = hit.header("host").ok_or("no Host")?;
    let (signed, signature, rest_query) = match add_to {
        AuthPlacement::Header => {
            let value = hit.header("authorization").ok_or("no Authorization")?;
            let rest = value
                .strip_prefix("AWS4-HMAC-SHA256 ")
                .ok_or("not AWS4-HMAC-SHA256")?;
            let p = auth_params(rest);
            if p.get("credential").map(String::as_str) != Some(CREDENTIAL) {
                return Err(format!("credential {:?}", p.get("credential")));
            }
            if hit.header("x-amz-date").as_deref() != Some(AMZ_DATE) {
                return Err(format!("X-Amz-Date {:?}", hit.header("x-amz-date")));
            }
            let signed = p.get("signedheaders").cloned().unwrap_or_default();
            let signature = p.get("signature").cloned().unwrap_or_default();
            (signed, signature, hit.query().to_owned())
        }
        AuthPlacement::Query => {
            let mut amz = BTreeMap::new();
            let mut rest = Vec::new();
            for part in hit.query().split('&').filter(|p| !p.is_empty()) {
                let (n, v) = part.split_once('=').unwrap_or((part, ""));
                if n.starts_with("X-Amz-") {
                    amz.insert(n.to_owned(), decode(v));
                } else {
                    rest.push(part);
                }
            }
            if amz.get("X-Amz-Credential").map(String::as_str) != Some(CREDENTIAL) {
                return Err(format!("credential {:?}", amz.get("X-Amz-Credential")));
            }
            let signed = amz.get("X-Amz-SignedHeaders").cloned().unwrap_or_default();
            let signature = amz.get("X-Amz-Signature").cloned().unwrap_or_default();
            (signed, signature, rest.join("&"))
        }
    };
    let names: Vec<&str> = signed.split(';').collect();
    if !names.contains(&"host") {
        return Err(format!("host not signed: {signed}"));
    }
    if add_to == AuthPlacement::Header {
        if !names.contains(&"x-amz-date") {
            return Err(format!("x-amz-date not signed: {signed}"));
        }
        if let Some(token) = token {
            if !names.contains(&"x-amz-security-token") {
                return Err(format!("token not signed: {signed}"));
            }
            if hit.header("x-amz-security-token").as_deref() != Some(token) {
                return Err("X-Amz-Security-Token missing".into());
            }
        }
    }
    let added = ["host", "x-amz-date", "x-amz-security-token"];
    let headers = hit
        .headers
        .iter()
        .filter(|(n, _)| {
            let n = n.to_ascii_lowercase();
            names.contains(&n.as_str()) && !added.contains(&n.as_str())
        })
        .cloned()
        .collect();
    let mut url = format!("http://{host}{}", hit.path());
    if !rest_query.is_empty() {
        url.push('?');
        url.push_str(&rest_query);
    }
    let input = SigV4Input {
        method: hit.method.clone(),
        url: url.parse().map_err(|e| format!("{e:?}"))?,
        headers,
        body_sha256: EMPTY_SHA256.into(),
        access_key: "AKID".into(),
        secret_key: "SECRET".into(),
        session_token: token.map(str::to_owned),
        region: "us-east-1".into(),
        service: "execute-api".into(),
        add_to,
    };
    let expected = sigv4::sign(&input, now()).map_err(|e| e.to_string())?;
    if signature.len() != 64 || !signature.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!("signature not 64 hex: {signature}"));
    }
    if expected.signature != signature {
        return Err(format!("signature {signature} != {}", expected.signature));
    }
    Ok(())
}

async fn sigv4_send(add_to: AuthPlacement, token: Option<&'static str>) -> Server {
    let server = serve(move |hit| match sigv4_check(hit, add_to, token) {
        Ok(()) => Reply::ok(),
        Err(why) => Reply::new(403, why),
    });
    let t = tree(Levels::default(), req(&server, sigv4_auth(add_to, token))).await;
    let (response, _, _) = t.fx.ok(t.req).await;
    let hit = server.last();
    assert_eq!(
        response.status,
        200,
        "{}",
        String::from_utf8_lossy(&common::body_bytes(&response))
    );
    assert_eq!(server.count(), 1, "{hit:?}");
    server
}

#[tokio::test]
async fn ac13_a_sigv4_header_verifies_through_execute() {
    let server = sigv4_send(AuthPlacement::Header, None).await;
    let value = server.last().header("authorization").unwrap();
    assert!(
        value.starts_with(&format!(
            "AWS4-HMAC-SHA256 Credential={CREDENTIAL}, SignedHeaders="
        )),
        "{value}"
    );
}

#[tokio::test]
async fn ac13_a_sigv4_session_token_is_signed_through_execute() {
    sigv4_send(AuthPlacement::Header, Some("st1")).await;
}

#[tokio::test]
async fn ac13_a_sigv4_query_verifies_through_execute() {
    let server = sigv4_send(AuthPlacement::Query, None).await;
    assert!(server.last().query().contains("X-Amz-Signature="));
}

// ---------------------------------------------------------------- AC-13.c JWT

fn claims(token: &str) -> serde_json::Value {
    let payload = token.split('.').nth(1).expect("compact JWT");
    serde_json::from_slice(&base64url_decode(payload)).unwrap()
}

#[tokio::test]
async fn ac13_c_jwt_hs256_header_verifies_with_the_secret() {
    let server = serve_ok();
    let auth = Auth::Jwt(jwt_hs256(AuthPlacement::Header, None, None));
    let t = tree(Levels::default(), req(&server, auth)).await;
    let (_, sent, _) = t.fx.ok(t.req).await;
    let value = server.last().header("authorization").unwrap();
    let token = value.strip_prefix("Bearer ").expect("Bearer <jwt>");
    let want = jwt::sign(
        &JwtInput {
            algorithm: JwtAlgorithm::Hs256,
            secret: Some(b"sekret".to_vec()),
            private_key_pem: None,
            header_json: None,
            payload_json: r#"{"sub":"u1"}"#.into(),
        },
        now(),
    )
    .unwrap();
    assert_eq!(token, want);
    assert_eq!(
        claims(token),
        serde_json::json!({"sub": "u1", "iat": NOW_SECS})
    );
    assert_eq!(
        sent_header(&sent, "Authorization").origin,
        auth_origin(t.req, "R")
    );
}

#[tokio::test]
async fn ac13_c_jwt_prefix_and_query_placement() {
    let server = serve_ok();
    let auth = Auth::Jwt(jwt_hs256(AuthPlacement::Header, Some("JWT"), None));
    let t = tree(Levels::default(), req(&server, auth)).await;
    t.fx.ok(t.req).await;
    let value = server.last().header("authorization").unwrap();
    let token = value.strip_prefix("JWT ").expect("JWT <jwt>");
    assert_eq!(claims(token)["sub"], "u1");

    let server = serve_ok();
    let auth = Auth::Jwt(jwt_hs256(AuthPlacement::Query, None, None));
    let t = tree(Levels::default(), req(&server, auth)).await;
    t.fx.ok(t.req).await;
    let hit = server.last();
    assert!(hit.header("authorization").is_none());
    let got = pairs(hit.query());
    let token = got
        .iter()
        .find(|(k, _)| k == "token")
        .map(|(_, v)| v)
        .unwrap_or_else(|| panic!("no token in {got:?}"));
    assert_eq!(claims(token)["iat"], NOW_SECS);
}

fn rs256(key_path: &str) -> Auth {
    Auth::Jwt(JwtAuth {
        algorithm: JwtAlgorithm::Rs256,
        secret: None,
        key_path: Some(key_path.into()),
        ..jwt_hs256(AuthPlacement::Header, None, None)
    })
}

#[tokio::test]
async fn ac13_c_jwt_rs256_key_path_inside_workspace() {
    let server = serve_ok();
    let t = tree(Levels::default(), req(&server, rs256("keys/rs.pem"))).await;
    common::write_file(&t.fx.path("keys/rs.pem"), RSA_PEM.as_bytes());
    t.fx.ok(t.req).await;
    let value = server.last().header("authorization").unwrap();
    let token = value.strip_prefix("Bearer ").expect("Bearer <jwt>");
    // RSASSA-PKCS1-v1_5 is deterministic: the same key signs the same bytes.
    let want = jwt::sign(
        &JwtInput {
            algorithm: JwtAlgorithm::Rs256,
            secret: None,
            private_key_pem: Some(RSA_PEM.into()),
            header_json: None,
            payload_json: r#"{"sub":"u1"}"#.into(),
        },
        now(),
    )
    .unwrap();
    assert_eq!(token, want);
}

#[tokio::test]
async fn ac13_c_jwt_key_path_outside_root_is_refused_before_network() {
    let outside = tempfile::tempdir().unwrap();
    let pem = outside.path().join("rs.pem");
    std::fs::write(&pem, RSA_PEM).unwrap();
    let server = serve_ok();
    let t = tree(
        Levels::default(),
        req(&server, rs256(&pem.to_string_lossy())),
    )
    .await;
    assert_eq!(err_code(t.fx.send(t.req).await), "workspace.path_outside");
    assert_eq!(server.count(), 0);
}

// ---------------------------------------------------------------- AC-13.d OAuth1

/// `oauth1::sign` over what `hit` carries: method, URL with its non-`oauth_` query,
/// form fields, the received timestamp and nonce.
fn oauth1_expected(
    hit: &Hit,
    add_to: OAuth1Placement,
    oauth: &BTreeMap<String, String>,
) -> oauth1::OAuth1Output {
    let host = hit.header("host").unwrap();
    let rest: Vec<&str> = hit
        .query()
        .split('&')
        .filter(|p| !p.is_empty() && !p.starts_with("oauth_"))
        .collect();
    let mut url = format!("http://{host}{}", hit.path());
    if !rest.is_empty() {
        url.push('?');
        url.push_str(&rest.join("&"));
    }
    let form_type = hit
        .header("content-type")
        .is_some_and(|c| c.starts_with("application/x-www-form-urlencoded"));
    let form = if form_type {
        pairs(&hit.body_text())
    } else {
        vec![]
    };
    let ts: u64 = oauth["oauth_timestamp"].parse().unwrap();
    let input = OAuth1Input {
        method: hit.method.clone(),
        url: url.parse().unwrap(),
        form,
        consumer_key: "ck".into(),
        consumer_secret: "cs".into(),
        token: Some("tok1".into()),
        token_secret: Some("ts".into()),
        method_sig: OAuth1Method::HmacSha1,
        callback: None,
        verifier: None,
        realm: None,
        add_to,
    };
    oauth1::sign(
        &input,
        UNIX_EPOCH + Duration::from_secs(ts),
        &oauth["oauth_nonce"],
    )
    .unwrap()
}

#[tokio::test]
async fn ac13_d_oauth1_header_signs_query_and_form() {
    let server = serve_ok();
    let mut r = req(&server, oauth1_auth(OAuth1Placement::Header));
    r.method = "POST".into();
    r.params = vec![kv("a", "1")];
    r.body = Body::form_urlencoded(vec![kv("f", "x y")]);
    let t = tree(Levels::default(), r).await;
    t.fx.ok(t.req).await;
    let hit = server.last();
    let header = hit.header("authorization").unwrap();
    let rest = header.strip_prefix("OAuth ").expect("OAuth header");
    let oauth: BTreeMap<String, String> = auth_params(rest)
        .into_iter()
        .map(|(k, v)| (k, decode(&v)))
        .collect();
    assert_eq!(oauth["oauth_consumer_key"], "ck");
    assert_eq!(oauth["oauth_signature_method"], "HMAC-SHA1");
    let want = oauth1_expected(&hit, OAuth1Placement::Header, &oauth);
    assert_eq!(Some(header), want.header);
}

#[tokio::test]
async fn ac13_d_oauth1_query_params_verify() {
    let server = serve_ok();
    let mut r = req(&server, oauth1_auth(OAuth1Placement::Query));
    r.params = vec![kv("a", "1")];
    let t = tree(Levels::default(), r).await;
    t.fx.ok(t.req).await;
    let hit = server.last();
    assert!(hit.header("authorization").is_none());
    let got: Vec<(String, String)> = pairs(hit.query())
        .into_iter()
        .filter(|(k, _)| k.starts_with("oauth_"))
        .collect();
    let oauth: BTreeMap<String, String> = got.iter().cloned().collect();
    let mut want = oauth1_expected(&hit, OAuth1Placement::Query, &oauth).query;
    let mut got = got;
    want.sort();
    got.sort();
    assert_eq!(got, want);
    assert!(
        pairs(hit.query()).contains(&("a".to_owned(), "1".to_owned())),
        "{}",
        hit.query()
    );
}
