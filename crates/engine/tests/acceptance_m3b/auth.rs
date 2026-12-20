//! AC-07 (effective auth, interpolation, origin, override, masking), AC-08 (Digest on
//! the wire, redirects), AC-13 (SigV4 / JWT / OAuth1 on the wire, verified server-side
//! with the pure `sendrook_auth` functions).

use std::fs;
use std::sync::atomic::Ordering;

use sendrook_auth::digest::{self, DigestCredentials};
use sendrook_auth::{jwt, oauth1, sigv4};
use sendrook_model::{
    Auth, AuthPlacement, AwsSigV4Auth, Body, DigestAlgorithm, DigestAuth, Extra, HeaderOrigin,
    HeaderOriginKind, Item, JwtAlgorithm, JwtAuth, MultipartPart, OAuth1Auth, OAuth1Method,
    OAuth1Placement, PartValue, Request, SendContext,
};

use crate::m3b::common::*;

const SECRETS_DATE: &str = "20231114";
const AMZ_DATE: &str = "20231114T221320Z";

// ---------------------------------------------------------------- builders

fn digest_auth(alg: Option<DigestAlgorithm>) -> Auth {
    Auth::Digest(DigestAuth {
        username: "u".into(),
        password: "p".into(),
        algorithm: alg,
        qop: None,
        extra: Extra::new(),
    })
}

fn sigv4_auth(token: Option<&str>, add_to: AuthPlacement) -> Auth {
    Auth::AwsSigv4(AwsSigV4Auth {
        access_key: "AKID".into(),
        secret_key: "SECRETKEY".into(),
        session_token: token.map(str::to_string),
        region: "us-east-1".into(),
        service: "execute-api".into(),
        add_to,
        extra: Extra::new(),
    })
}

pub fn jwt_auth(alg: JwtAlgorithm, add_to: AuthPlacement) -> JwtAuth {
    JwtAuth {
        algorithm: alg,
        secret: None,
        secret_base64: false,
        private_key: None,
        key_path: None,
        header_json: None,
        payload_json: r#"{"sub":"u1"}"#.into(),
        add_to,
        prefix: None,
        query_key: None,
        extra: Extra::new(),
    }
}

pub fn oauth1_auth(add_to: OAuth1Placement) -> Auth {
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

fn with_auth(mut r: Request, a: Auth) -> Request {
    r.auth = a;
    r
}

fn only_auth_ws(r: Request) -> sendrook_model::Workspace {
    workspace(vec![collection("C", vec![Item::Request(r)])])
}

/// Collection "Users" (auth `col`) › folder "F" (auth `fol`) › request (auth `req`).
struct Tree {
    ws: sendrook_model::Workspace,
    req: Request,
}

fn tree(col: Auth, fol: Auth, req: Request) -> Tree {
    let mut f = folder("F", vec![Item::Request(req.clone())]);
    f.auth = fol;
    let mut c = collection("Users", vec![Item::Folder(f)]);
    c.auth = col;
    let mut ws = workspace(vec![c]);
    ws.environments
        .push(environment("Dev", vec![var("token", "t1")]));
    Tree { ws, req }
}

fn col_id(t: &Tree) -> sendrook_model::Id {
    t.ws.collections[0].id
}

fn fol_id(t: &Tree) -> sendrook_model::Id {
    match &t.ws.collections[0].items[0] {
        Item::Folder(f) => f.id,
        Item::Request(_) => unreachable!(),
    }
}

async fn send_tree(t: &Tree) -> (Fx, SentRequest, Vec<sendrook_model::Diagnostic>) {
    let fx = open(&t.ws, opts(&store())).await;
    let (_, sent, warnings) = fx.ok(t.req.id).await;
    (fx, sent, warnings)
}

use sendrook_model::SentRequest;

// ---------------------------------------------------------------- AC-07

#[tokio::test]
async fn ac07_a_collection_basic_inherited_with_auth_origin() {
    let srv = serve_ok();
    let t = tree(
        basic("u", "p"),
        Auth::Inherit,
        request("R", "GET", &format!("{}/x", srv.base)),
    );
    let (_, sent, _) = send_tree(&t).await;
    assert_eq!(
        srv.last().header("authorization").as_deref(),
        Some("Basic dTpw")
    );
    let h = sent_header(&sent, "authorization");
    assert_eq!(h.value, "Basic dTpw");
    assert_eq!(
        h.origin,
        HeaderOrigin {
            kind: HeaderOriginKind::Auth,
            id: Some(col_id(&t)),
            name: Some("Users".into()),
        }
    );
}

#[tokio::test]
async fn ac07_b_nearest_non_inherit_wins() {
    let srv = serve_ok();
    let url = format!("{}/x", srv.base);

    let t = tree(
        basic("u", "p"),
        bearer("{{token}}"),
        request("R", "GET", &url),
    );
    let (_, sent, _) = send_tree(&t).await;
    assert_eq!(
        srv.last().header("authorization").as_deref(),
        Some("Bearer t1")
    );
    let h = sent_header(&sent, "authorization");
    assert_eq!(h.origin.kind, HeaderOriginKind::Auth);
    assert_eq!(h.origin.id, Some(fol_id(&t)));

    // Inner folder Inherit, outer folder Bearer.
    let r = request("R", "GET", &url);
    let inner = folder("Inner", vec![Item::Request(r.clone())]);
    let mut outer = folder("Outer", vec![Item::Folder(inner)]);
    outer.auth = bearer("{{token}}");
    let outer_id = outer.id;
    let mut c = collection("Users", vec![Item::Folder(outer)]);
    c.auth = basic("u", "p");
    let mut ws = workspace(vec![c]);
    ws.environments
        .push(environment("Dev", vec![var("token", "t1")]));
    let fx = open(&ws, opts(&store())).await;
    let (_, sent, _) = fx.ok(r.id).await;
    assert_eq!(sent_values(&sent, "authorization"), ["Bearer t1"]);
    assert_eq!(
        sent_header(&sent, "authorization").origin.id,
        Some(outer_id)
    );

    // Request None → nothing.
    let t = tree(
        basic("u", "p"),
        bearer("x"),
        with_auth(request("R", "GET", &url), Auth::None),
    );
    let (_, sent, _) = send_tree(&t).await;
    assert!(sent_values(&sent, "authorization").is_empty());
    assert_eq!(srv.last().header("authorization"), None);

    // Everything Inherit → no auth.
    let t = tree(Auth::Inherit, Auth::Inherit, request("R", "GET", &url));
    let (_, sent, _) = send_tree(&t).await;
    assert!(sent_values(&sent, "authorization").is_empty());
}

#[tokio::test]
async fn ac07_c_api_key_header_and_query_after_request_params() {
    let srv = serve_ok();
    let url = format!("{}/x", srv.base);
    let t = tree(
        api_key("X-Token", "k1", AuthPlacement::Header),
        Auth::Inherit,
        request("R", "GET", &url),
    );
    let (_, sent, _) = send_tree(&t).await;
    assert_eq!(srv.last().header("x-token").as_deref(), Some("k1"));
    assert_eq!(origin_kind(&sent, "x-token"), HeaderOriginKind::Auth);

    let mut r = request("R", "GET", &url);
    r.params = vec![kv("a", "1")];
    let t = tree(
        api_key("api_key", "k1", AuthPlacement::Query),
        Auth::Inherit,
        r,
    );
    let (_, _, _) = send_tree(&t).await;
    assert_eq!(srv.last().query(), "a=1&api_key=k1");
}

#[tokio::test]
async fn ac07_d_auth_fields_use_request_scopes_and_report_undefined() {
    let srv = serve_ok();
    let url = format!("{}/x", srv.base);
    let mut t = tree(bearer("{{fv}}"), Auth::Inherit, request("R", "GET", &url));
    match &mut t.ws.collections[0].items[0] {
        Item::Folder(f) => f.variables.push(var("fv", "from-folder")),
        Item::Request(_) => unreachable!(),
    }
    let (_, sent, _) = send_tree(&t).await;
    assert_eq!(sent_values(&sent, "authorization"), ["Bearer from-folder"]);

    let t = tree(bearer("{{nope}}"), Auth::Inherit, request("R", "GET", &url));
    let (_, _, warnings) = send_tree(&t).await;
    assert_eq!(
        srv.last().header("authorization").as_deref(),
        Some("Bearer {{nope}}")
    );
    let w = with_code(&warnings, "template.undefined");
    assert!(
        w.iter()
            .any(|d| d.args.get("name").map(String::as_str) == Some("nope")
                && d.args.get("field").map(String::as_str) == Some("auth.token")),
        "{warnings:?}"
    );
}

#[tokio::test]
async fn ac07_e_user_header_wins_with_warning() {
    let srv = serve_ok();
    let url = format!("{}/x", srv.base);
    let r = with_auth(
        with_headers(request("R", "GET", &url), &[("authorization", "mine")]),
        bearer("t"),
    );
    let fx = open(&only_auth_ws(r.clone()), opts(&store())).await;
    let (_, sent, warnings) = fx.ok(r.id).await;
    assert_eq!(srv.last().header_all("authorization"), ["mine"]);
    assert_eq!(sent_values(&sent, "authorization"), ["mine"]);
    assert_eq!(
        origin_kind(&sent, "authorization"),
        HeaderOriginKind::Request
    );
    let w = with_code(&warnings, "auth.header_overridden");
    assert_eq!(w.len(), 1, "{warnings:?}");
    assert!(
        w[0].args
            .get("name")
            .is_some_and(|n| n.eq_ignore_ascii_case("authorization"))
    );

    let r = with_auth(
        with_headers(request("R", "GET", &url), &[("x-token", "mine")]),
        api_key("X-Token", "k1", AuthPlacement::Header),
    );
    let fx = open(&only_auth_ws(r.clone()), opts(&store())).await;
    let (_, _, warnings) = fx.ok(r.id).await;
    assert_eq!(srv.last().header_all("x-token"), ["mine"]);
    assert_eq!(with_code(&warnings, "auth.header_overridden").len(), 1);
}

async fn console_after(r: Request) -> sendrook_model::ConsoleEntry {
    let fx = open(&only_auth_ws(r.clone()), opts(&store())).await;
    let _ = fx.ok(r.id).await;
    console_of(&fx.engine, r.id)
}

#[tokio::test]
async fn ac07_f_console_masks_every_auth_generated_value() {
    let srv = serve_ok();
    let url = format!("{}/x", srv.base);

    let e = console_after(with_auth(request("R", "GET", &url), basic("u", "p"))).await;
    assert_eq!(console_header(&e, "authorization"), "***");
    assert!(!dump(&e).contains("dTpw"));

    let e = console_after(with_auth(request("R", "GET", &url), bearer("t1"))).await;
    assert_eq!(console_header(&e, "authorization"), "***");
    assert!(!dump(&e).contains("Bearer t1"));

    let e = console_after(with_auth(
        request("R", "GET", &url),
        api_key("X-Token", "k1", AuthPlacement::Header),
    ))
    .await;
    assert_eq!(console_header(&e, "x-token"), "***");

    let e = console_after(with_auth(
        request("R", "GET", &url),
        api_key("api_key", "k1", AuthPlacement::Query),
    ))
    .await;
    assert!(e.url.contains("api_key=***"), "{}", e.url);
    assert!(!dump(&e).contains("k1"));

    let e = console_after(with_auth(
        request("R", "GET", &url),
        sigv4_auth(Some("st1"), AuthPlacement::Header),
    ))
    .await;
    assert_eq!(console_header(&e, "authorization"), "***");
    assert_eq!(console_header(&e, "x-amz-security-token"), "***");
    assert!(!dump(&e).contains("st1"));

    let mut j = jwt_auth(JwtAlgorithm::Hs256, AuthPlacement::Query);
    j.secret = Some("jwt-secret".into());
    j.query_key = Some("jt".into());
    let e = console_after(with_auth(request("R", "GET", &url), Auth::Jwt(j))).await;
    assert!(e.url.contains("jt=***"), "{}", e.url);
    assert!(!dump(&e).contains("eyJ"));

    let e = console_after(with_auth(
        request("R", "GET", &url),
        oauth1_auth(OAuth1Placement::Header),
    ))
    .await;
    assert_eq!(console_header(&e, "authorization"), "***");
    assert!(!dump(&e).contains("tok1"));
    let e = console_after(with_auth(
        request("R", "GET", &url),
        oauth1_auth(OAuth1Placement::Query),
    ))
    .await;
    assert!(e.url.contains("oauth_token=***"), "{}", e.url);
    assert!(e.url.contains("oauth_signature=***"), "{}", e.url);

    // `sensitive::HEADERS` includes x-amz-security-token: a user-set one is masked too.
    let e = console_after(with_headers(
        request("R", "GET", &url),
        &[("X-Amz-Security-Token", "user-st")],
    ))
    .await;
    assert_eq!(console_header(&e, "x-amz-security-token"), "***");
}

#[tokio::test]
async fn ac07_i_secret_in_auth_field_loaded_lazily_and_masked() {
    let srv = serve_ok();
    let r = request("R", "GET", &format!("{}/x", srv.base));
    let mut c = collection("Users", vec![Item::Request(r.clone())]);
    c.auth = basic("u", "{{pw}}");
    let mut ws = workspace(vec![c]);
    ws.environments.push(environment(
        "Dev",
        vec![secret_var("pw"), secret_var("unused")],
    ));
    let st = store();
    let dev = ws.environments[0].id.to_string();
    put(&st, &store_key(ws.id, &dev, "pw"), "hunter22");
    put(&st, &store_key(ws.id, &dev, "unused"), "other");
    let fx = open(&ws, opts(&st)).await;
    let _ = fx.ok(r.id).await;
    let b = b64(b"u:hunter22");
    assert_eq!(
        srv.last().header("authorization"),
        Some(format!("Basic {b}"))
    );
    assert_eq!(st.get_calls(), 1);
    let entry = console_of(&fx.engine, r.id);
    let d = dump(&entry);
    assert!(d.contains("***"));
    assert!(!d.contains("hunter22") && !d.contains(&b), "{d}");
    let inh = fx.engine.inherited_auth(r.id).await.unwrap();
    assert_eq!(inh.auth, basic("u", "{{pw}}"));
    let ctx = fx.engine.variable_context(r.id).await.unwrap();
    assert!(!dump(&ctx).contains("hunter22"));
}

#[tokio::test]
async fn ac07_g_inherited_auth_reports_owner() {
    let t = tree(
        basic("u", "p"),
        Auth::Inherit,
        request("R", "GET", "http://127.0.0.1:9/"),
    );
    let own = with_auth(request("Own", "GET", "http://127.0.0.1:9/"), bearer("b"));
    let mut ws = t.ws.clone();
    ws.collections[0].items.push(Item::Request(own.clone()));
    let fx = open(&ws, opts(&store())).await;
    let inh = fx.engine.inherited_auth(t.req.id).await.unwrap();
    assert_eq!(inh.auth, basic("u", "p"));
    assert_eq!(
        inh.owner,
        Some(HeaderOrigin {
            kind: HeaderOriginKind::Collection,
            id: Some(col_id(&t)),
            name: Some("Users".into()),
        })
    );
    let inh = fx.engine.inherited_auth(own.id).await.unwrap();
    assert_eq!(inh.owner, None);
    assert_eq!(inh.auth, bearer("b"));
}

async fn execute_vs_tab(ws: &sendrook_model::Workspace, id: sendrook_model::Id) {
    let fx = open(ws, opts(&store())).await;
    let (_, a, _) = fx.ok(id).await;
    let view = fx
        .engine
        .send_for_tab("t", id, SendContext::default(), never())
        .await
        .unwrap()
        .unwrap();
    let b = view.sent.unwrap();
    assert_eq!(
        (&a.method, &a.url, &a.headers),
        (&b.method, &b.url, &b.headers)
    );
}

#[tokio::test]
async fn ac07_h_execute_and_send_for_tab_send_the_same_basic() {
    let srv = serve_ok();
    let t = tree(
        basic("u", "p"),
        Auth::Inherit,
        request("R", "GET", &format!("{}/x", srv.base)),
    );
    execute_vs_tab(&t.ws, t.req.id).await;
}

// ---------------------------------------------------------------- AC-08 Digest

const CHALLENGE: &str = "Digest realm=\"r\", nonce=\"n1\", qop=\"auth\", algorithm=MD5";

/// Server-side check of a Digest `Authorization` against `challenge`, recomputed with
/// the pure function (cnonce/nc taken from the header).
fn digest_ok(hit: &Hit, challenge: &str) -> bool {
    let Some(auth) = hit.header("authorization") else {
        return false;
    };
    if !auth.starts_with("Digest ") {
        return false;
    }
    let p = auth_params(&auth);
    let ch = digest::parse_challenges(challenge).unwrap().remove(0);
    let (Some(cnonce), Some(nc), Some(uri), Some(resp)) = (
        pick(&p, "cnonce"),
        pick(&p, "nc"),
        pick(&p, "uri"),
        pick(&p, "response"),
    ) else {
        return false;
    };
    let nc = u32::from_str_radix(nc, 16).unwrap();
    let want = digest::respond(
        &ch,
        &DigestCredentials {
            username: "u".into(),
            password: "p".into(),
        },
        &hit.method,
        uri,
        &hit.body,
        cnonce,
        nc,
    )
    .unwrap();
    pick(&auth_params(&want), "response") == Some(resp) && uri == hit.target
}

#[tokio::test]
async fn ac08_a_digest_md5_two_requests_with_injected_cnonce() {
    let srv = serve(|h| {
        if digest_ok(h, CHALLENGE) {
            Reply::ok()
        } else {
            Reply::new(401, "").header("WWW-Authenticate", CHALLENGE)
        }
    });
    let r = with_auth(
        request("R", "GET", &format!("{}/p", srv.base)),
        digest_auth(None),
    );
    let fx = open(&only_auth_ws(r.clone()), opts(&store())).await;
    let (resp, sent, _) = fx.ok(r.id).await;
    assert_eq!(resp.status, 200);
    assert_eq!(srv.count(), 2);
    let auth = srv.last().header("authorization").unwrap();
    let cnonce = fixed_cnonce();
    let ch = digest::parse_challenges(CHALLENGE).unwrap().remove(0);
    let expected = digest::respond(
        &ch,
        &DigestCredentials {
            username: "u".into(),
            password: "p".into(),
        },
        "GET",
        "/p",
        b"",
        &cnonce,
        1,
    )
    .unwrap();
    let response = pick(&auth_params(&expected), "response")
        .unwrap()
        .to_string();
    assert_eq!(
        auth,
        format!(
            "Digest username=\"u\", realm=\"r\", nonce=\"n1\", uri=\"/p\", algorithm=MD5, response=\"{response}\", qop=auth, nc=00000001, cnonce=\"{cnonce}\""
        )
    );
    assert!(
        sent_values(&sent, "authorization")[0].starts_with("Digest "),
        "SentRequest is request 2"
    );
    assert!(
        resp.redirects.iter().any(|r| r.status == 401),
        "{:?}",
        resp.redirects
    );
}

#[tokio::test]
async fn ac08_b_digest_sha256_auth_int_hashes_encoded_body() {
    let ch = "Digest realm=\"r\", nonce=\"n1\", qop=\"auth-int\", algorithm=SHA-256";
    let srv = serve(move |h| {
        if digest_ok(h, ch) {
            Reply::ok()
        } else {
            Reply::new(401, "").header("WWW-Authenticate", ch)
        }
    });
    let r = raw_body(
        with_auth(
            request("R", "POST", &format!("{}/p", srv.base)),
            digest_auth(Some(DigestAlgorithm::Sha256)),
        ),
        "{\"a\":1}",
    );
    let fx = open(&only_auth_ws(r.clone()), opts(&store())).await;
    let (resp, _, _) = fx.ok(r.id).await;
    assert_eq!(resp.status, 200);
    let auth = srv.last().header("authorization").unwrap();
    assert_eq!(pick(&auth_params(&auth), "qop"), Some("auth-int"));
    assert_eq!(srv.last().body_text(), "{\"a\":1}");
}

#[tokio::test]
async fn ac08_c_second_401_no_loop() {
    let srv = serve(|_| Reply::new(401, "").header("WWW-Authenticate", CHALLENGE));
    let r = with_auth(
        request("R", "GET", &format!("{}/p", srv.base)),
        digest_auth(None),
    );
    let fx = open(&only_auth_ws(r.clone()), opts(&store())).await;
    let (resp, _, _) = fx.ok(r.id).await;
    assert_eq!(resp.status, 401);
    assert_eq!(srv.count(), 2);
}

#[tokio::test]
async fn ac08_c_challenge_without_nonce_is_invalid() {
    let srv = serve(|_| Reply::new(401, "").header("WWW-Authenticate", "Digest realm=\"r\""));
    let r = with_auth(
        request("R", "GET", &format!("{}/p", srv.base)),
        digest_auth(None),
    );
    let fx = open(&only_auth_ws(r.clone()), opts(&store())).await;
    assert_eq!(
        err_code(fx.send(r.id).await),
        "auth.digest_challenge_invalid"
    );
}

#[tokio::test]
async fn ac08_d_stale_nonce_retries_exactly_once_more() {
    let n = counter();
    let c = n.clone();
    let srv = serve(move |_| {
        let i = c.fetch_add(1, Ordering::SeqCst);
        let ch = if i == 0 {
            CHALLENGE.to_string()
        } else {
            format!(
                "Digest realm=\"r\", nonce=\"n{}\", qop=\"auth\", stale=true",
                i + 1
            )
        };
        Reply::new(401, "").header("WWW-Authenticate", &ch)
    });
    let r = with_auth(
        request("R", "GET", &format!("{}/p", srv.base)),
        digest_auth(None),
    );
    let fx = open(&only_auth_ws(r.clone()), opts(&store())).await;
    let (resp, _, _) = fx.ok(r.id).await;
    assert_eq!(resp.status, 401);
    assert_eq!(srv.count(), 3);
    let last = srv.last().header("authorization").unwrap();
    assert_eq!(pick(&auth_params(&last), "nonce"), Some("n2"));
}

#[tokio::test]
async fn ac08_e_same_origin_redirect_recomputes_for_new_uri() {
    let srv = serve(|h| {
        if !digest_ok(h, CHALLENGE) {
            return Reply::new(401, "").header("WWW-Authenticate", CHALLENGE);
        }
        match h.path() {
            "/a" => Reply::new(302, "").header("Location", "/b"),
            _ => Reply::ok(),
        }
    });
    let r = with_auth(
        request("R", "GET", &format!("{}/a", srv.base)),
        digest_auth(None),
    );
    let fx = open(&only_auth_ws(r.clone()), opts(&store())).await;
    let (resp, _, _) = fx.ok(r.id).await;
    assert_eq!(resp.status, 200);
    let b = srv
        .hits()
        .into_iter()
        .rev()
        .find(|h| h.path() == "/b")
        .unwrap();
    assert!(digest_ok(&b, CHALLENGE));
    assert_eq!(
        pick(&auth_params(&b.header("authorization").unwrap()), "uri"),
        Some("/b")
    );
}

#[tokio::test]
async fn ac08_f_cross_origin_hop_drops_auth_and_user_credentials() {
    let other = serve(|_| Reply::new(401, "").header("WWW-Authenticate", CHALLENGE));
    let target = format!("http://localhost:{}/z", other.port);
    let to = target.clone();
    let first = serve(move |_| Reply::new(302, "").header("Location", &to));
    let url = format!("{}/a", first.base);

    let r = with_auth(
        with_headers(
            request("R", "GET", &url),
            &[("Cookie", "c=1"), ("Proxy-Authorization", "Basic eDp5")],
        ),
        basic("u", "p"),
    );
    let fx = open(&only_auth_ws(r.clone()), opts(&store())).await;
    let _ = fx.ok(r.id).await;
    let hop = other.last();
    for h in ["authorization", "cookie", "proxy-authorization"] {
        assert_eq!(hop.header(h), None, "{h} leaked: {:?}", hop.headers);
    }

    let r = with_auth(
        request("R", "GET", &url),
        api_key("X-Token", "k1", AuthPlacement::Header),
    );
    let fx = open(&only_auth_ws(r.clone()), opts(&store())).await;
    let (_, sent, _) = fx.ok(r.id).await;
    assert_eq!(other.last().header("x-token"), None);
    assert!(
        sent.headers
            .iter()
            .all(|h| h.origin.kind != HeaderOriginKind::Auth)
    );

    for a in [digest_auth(None), sigv4_auth(None, AuthPlacement::Header)] {
        let before = other.count();
        let r = with_auth(request("R", "GET", &url), a);
        let fx = open(&only_auth_ws(r.clone()), opts(&store())).await;
        let _ = fx.send(r.id).await;
        assert_eq!(
            other.count(),
            before + 1,
            "no Digest retry on the foreign hop"
        );
        assert_eq!(other.last().header("authorization"), None);
    }
}

// ---------------------------------------------------------------- AC-13 SigV4

/// Re-signs the received request with `sendrook_auth::sigv4` (clock [`T0`]) and returns
/// `(expected, received)` signatures.
fn sigv4_check(
    hit: &Hit,
    port: u16,
    token: Option<&str>,
    add_to: AuthPlacement,
) -> (String, String) {
    let (received, signed, target) = match add_to {
        AuthPlacement::Header => {
            let auth = hit.header("authorization").expect("Authorization");
            assert!(
                auth.starts_with(&format!(
                    "AWS4-HMAC-SHA256 Credential=AKID/{SECRETS_DATE}/us-east-1/execute-api/aws4_request, SignedHeaders="
                )),
                "{auth}"
            );
            let signed = auth
                .split("SignedHeaders=")
                .nth(1)
                .unwrap()
                .split(',')
                .next()
                .unwrap()
                .to_string();
            let sig = auth.split("Signature=").nth(1).unwrap().to_string();
            assert_eq!(sig.len(), 64);
            assert!(sig.chars().all(|c| c.is_ascii_hexdigit()));
            assert_eq!(hit.header("x-amz-date").as_deref(), Some(AMZ_DATE));
            (sig, signed, hit.target.clone())
        }
        AuthPlacement::Query => {
            let q = query_pairs(&hit.target);
            let sig = pick(&q, "X-Amz-Signature")
                .expect("X-Amz-Signature")
                .to_string();
            let signed = pick(&q, "X-Amz-SignedHeaders")
                .unwrap_or("host")
                .to_string();
            let rest: Vec<String> = hit
                .query()
                .split('&')
                .filter(|p| !p.starts_with("X-Amz-") && !p.is_empty())
                .map(str::to_string)
                .collect();
            let target = if rest.is_empty() {
                hit.path().to_string()
            } else {
                format!("{}?{}", hit.path(), rest.join("&"))
            };
            (sig, signed, target)
        }
    };
    let auto = [
        "host",
        "x-amz-date",
        "x-amz-security-token",
        "x-amz-content-sha256",
    ];
    let headers: Vec<(String, String)> = signed
        .split(';')
        .filter(|n| !auto.contains(n))
        .map(|n| (n.to_string(), hit.header(n).unwrap_or_default()))
        .collect();
    let out = sigv4::sign(
        &sigv4::SigV4Input {
            method: hit.method.clone(),
            url: format!("http://127.0.0.1:{port}{target}").parse().unwrap(),
            headers,
            body_sha256: sha256_hex(&hit.body),
            access_key: "AKID".into(),
            secret_key: "SECRETKEY".into(),
            session_token: token.map(str::to_string),
            region: "us-east-1".into(),
            service: "execute-api".into(),
            add_to,
        },
        Clock::at(T0).now(),
    )
    .unwrap();
    (out.signature, received)
}

#[tokio::test]
async fn ac13_a_sigv4_header_query_and_session_token_verify() {
    let srv = serve_ok();
    let url = format!("{}/items?b=2&a=1", srv.base);
    for (token, add_to) in [
        (None, AuthPlacement::Header),
        (Some("st1"), AuthPlacement::Header),
        (None, AuthPlacement::Query),
    ] {
        let r = with_auth(request("R", "GET", &url), sigv4_auth(token, add_to));
        let fx = open(&only_auth_ws(r.clone()), opts(&store())).await;
        let _ = fx.ok(r.id).await;
        let hit = srv.last();
        let (want, got) = sigv4_check(&hit, srv.port, token, add_to);
        assert_eq!(want, got, "{token:?} {add_to:?}");
        if let Some(t) = token {
            assert_eq!(hit.header("x-amz-security-token").as_deref(), Some(t));
            let auth = hit.header("authorization").unwrap();
            assert!(auth.contains("x-amz-security-token"), "{auth}");
        }
        if add_to == AuthPlacement::Header {
            let auth = hit.header("authorization").unwrap();
            assert!(
                auth.contains("host") && auth.contains("x-amz-date"),
                "{auth}"
            );
        }
    }
}

#[tokio::test]
async fn ac13_b_sigv4_signs_encoded_multipart_and_binary_bodies() {
    let srv = serve_ok();
    let url = format!("{}/up", srv.base);
    let mut m = with_auth(
        request("M", "POST", &url),
        sigv4_auth(None, AuthPlacement::Header),
    );
    m.body = Body::Multipart {
        parts: vec![
            MultipartPart::new(
                "t",
                PartValue::Text {
                    value: "hello".into(),
                    extra: Extra::new(),
                },
            ),
            MultipartPart::new(
                "f",
                PartValue::File {
                    path: "data/blob.bin".into(),
                    content_type: None,
                    extra: Extra::new(),
                },
            ),
        ],
        extra: Extra::new(),
    };
    let mut b = with_auth(
        request("B", "PUT", &url),
        sigv4_auth(None, AuthPlacement::Header),
    );
    b.body = Body::Binary {
        path: "data/blob.bin".into(),
        extra: Extra::new(),
    };
    let ws = workspace(vec![collection(
        "C",
        vec![Item::Request(m.clone()), Item::Request(b.clone())],
    )]);
    let fx = open(&ws, opts(&store())).await;
    write_file(&fx.path("data/blob.bin"), &[0u8, 255, 1, 254, 7, 13, 10]);
    for id in [m.id, b.id] {
        let _ = fx.ok(id).await;
        let hit = srv.last();
        assert!(!hit.body.is_empty());
        let (want, got) = sigv4_check(&hit, srv.port, None, AuthPlacement::Header);
        assert_eq!(want, got);
    }
}

// ---------------------------------------------------------------- AC-13 JWT

fn jwt_parts(token: &str) -> (serde_json::Value, serde_json::Value) {
    let p: Vec<&str> = token.split('.').collect();
    assert_eq!(p.len(), 3, "{token}");
    (
        serde_json::from_slice(&b64_decode(p[0])).unwrap(),
        serde_json::from_slice(&b64_decode(p[1])).unwrap(),
    )
}

fn rsa_pem() -> String {
    fs::read_to_string(repo_root().join("crates/auth/tests/fixtures/jwt/rsa_rfc7515_a2.pem"))
        .unwrap()
}

#[tokio::test]
async fn ac13_c_jwt_hs256_header_and_rs256_key_path() {
    let srv = serve_ok();
    let url = format!("{}/x", srv.base);
    let mut j = jwt_auth(JwtAlgorithm::Hs256, AuthPlacement::Header);
    j.secret = Some("jwt-secret".into());
    let r = with_auth(request("R", "GET", &url), Auth::Jwt(j));
    let fx = open(&only_auth_ws(r.clone()), opts(&store())).await;
    let _ = fx.ok(r.id).await;
    let auth = srv.last().header("authorization").unwrap();
    let token = auth.strip_prefix("Bearer ").expect("Bearer <jwt>");
    let want = jwt::sign(
        &jwt::JwtInput {
            algorithm: JwtAlgorithm::Hs256,
            secret: Some(b"jwt-secret".to_vec()),
            private_key_pem: None,
            header_json: None,
            payload_json: r#"{"sub":"u1"}"#.into(),
        },
        Clock::at(T0).now(),
    )
    .unwrap();
    assert_eq!(token, want, "HS256 verifies with the secret");
    let (header, claims) = jwt_parts(token);
    assert_eq!(header["alg"], "HS256");
    assert_eq!(claims["sub"], "u1");
    assert_eq!(claims["iat"], T0);

    let mut k = jwt_auth(JwtAlgorithm::Rs256, AuthPlacement::Header);
    k.key_path = Some("keys/k.pem".into());
    let r = with_auth(request("R", "GET", &url), Auth::Jwt(k.clone()));
    let fx = open(&only_auth_ws(r.clone()), opts(&store())).await;
    write_file(&fx.path("keys/k.pem"), rsa_pem().as_bytes());
    let _ = fx.ok(r.id).await;
    let auth = srv.last().header("authorization").unwrap();
    let want = jwt::sign(
        &jwt::JwtInput {
            algorithm: JwtAlgorithm::Rs256,
            secret: None,
            private_key_pem: Some(rsa_pem()),
            header_json: None,
            payload_json: r#"{"sub":"u1"}"#.into(),
        },
        Clock::at(T0).now(),
    )
    .unwrap();
    assert_eq!(
        auth.strip_prefix("Bearer ").unwrap(),
        want,
        "RS256 (deterministic PKCS#1 v1.5)"
    );

    let before = srv.count();
    k.key_path = Some("../outside.pem".into());
    let r = with_auth(request("R", "GET", &url), Auth::Jwt(k));
    let fx = open(&only_auth_ws(r.clone()), opts(&store())).await;
    write_file(
        &fx.root().parent().unwrap().join("outside.pem"),
        rsa_pem().as_bytes(),
    );
    assert_eq!(err_code(fx.send(r.id).await), "workspace.path_outside");
    assert_eq!(srv.count(), before);
}

#[tokio::test]
async fn ac13_f_jwt_execute_and_send_for_tab_match() {
    let srv = serve_ok();
    let mut j = jwt_auth(JwtAlgorithm::Hs256, AuthPlacement::Header);
    j.secret = Some("s".into());
    let r = with_auth(
        request("R", "GET", &format!("{}/x", srv.base)),
        Auth::Jwt(j),
    );
    execute_vs_tab(&only_auth_ws(r.clone()), r.id).await;
}

// ---------------------------------------------------------------- AC-13 OAuth1

fn oauth1_verify(hit: &Hit, port: u16, add_to: OAuth1Placement) {
    let (params, url) = match add_to {
        OAuth1Placement::Header => {
            let auth = hit.header("authorization").expect("Authorization");
            assert!(auth.starts_with("OAuth "), "{auth}");
            let p: Vec<(String, String)> = auth_params(&auth)
                .into_iter()
                .map(|(k, v)| (k, pct_decode(&v)))
                .collect();
            (p, format!("http://127.0.0.1:{port}{}", hit.target))
        }
        _ => {
            let q = query_pairs(&hit.target);
            let rest: Vec<&str> = hit
                .query()
                .split('&')
                .filter(|p| !p.starts_with("oauth_") && !p.is_empty())
                .collect();
            let url = if rest.is_empty() {
                format!("http://127.0.0.1:{port}{}", hit.path())
            } else {
                format!("http://127.0.0.1:{port}{}?{}", hit.path(), rest.join("&"))
            };
            (q, url)
        }
    };
    assert_eq!(pick(&params, "oauth_consumer_key"), Some("ck"));
    assert_eq!(pick(&params, "oauth_signature_method"), Some("HMAC-SHA1"));
    // AC-13.d (M3B-CONTEXT, amended 2026-11-18): oauth_version optional per RFC 5849 §3.1;
    // AC-12.f RFC vector has none. If present, must be 1.0.
    if let Some(version) = pick(&params, "oauth_version") {
        assert_eq!(version, "1.0");
    }
    let ts: u64 = pick(&params, "oauth_timestamp").unwrap().parse().unwrap();
    let nonce = pick(&params, "oauth_nonce").unwrap();
    let form: Vec<(String, String)> = if hit
        .header("content-type")
        .is_some_and(|c| c.starts_with("application/x-www-form-urlencoded"))
    {
        query_pairs(&format!("?{}", hit.body_text()))
    } else {
        vec![]
    };
    let out = oauth1::sign(
        &oauth1::OAuth1Input {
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
        },
        std::time::UNIX_EPOCH + std::time::Duration::from_secs(ts),
        nonce,
    )
    .unwrap();
    let want: Vec<(String, String)> = match &out.header {
        Some(h) => auth_params(h)
            .into_iter()
            .map(|(k, v)| (k, pct_decode(&v)))
            .collect(),
        None => out.query.clone(),
    };
    assert_eq!(
        pick(&want, "oauth_signature"),
        pick(&params, "oauth_signature"),
        "server recomputation"
    );
}

#[tokio::test]
async fn ac13_d_oauth1_header_and_query_verify() {
    let srv = serve_ok();
    let url = format!("{}/photos?size=original", srv.base);
    for add_to in [OAuth1Placement::Header, OAuth1Placement::Query] {
        let mut r = with_auth(request("R", "POST", &url), oauth1_auth(add_to));
        r.body = Body::FormUrlencoded {
            fields: vec![kv("a", "1 2")],
            extra: Extra::new(),
        };
        let fx = open(&only_auth_ws(r.clone()), opts(&store())).await;
        let _ = fx.ok(r.id).await;
        oauth1_verify(&srv.last(), srv.port, add_to);
    }
}
