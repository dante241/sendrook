//! AC-20 (plaintext-secret scanner through `variable_context`, one sensitive list) and
//! AC-21 (`secret_extract`: store + secret row + draft rewrite, errors).

use sendrook_model::{
    Auth, Id, Item, KvPart, Request, RequestEdit, ResponseRef, SecretScope, SendContext,
    TemplateField, TemplateIssue, Workspace,
};

use crate::m3b::common::*;

const BEARER: &str = "abcdefgh12345678";

fn ws_of(reqs: Vec<Request>) -> Workspace {
    workspace(vec![collection(
        "C",
        reqs.into_iter().map(Item::Request).collect(),
    )])
}

fn leaks(issues: &[TemplateIssue]) -> Vec<&TemplateIssue> {
    issues
        .iter()
        .filter(|i| i.diagnostic.code == "secret.plaintext")
        .collect()
}

fn kind(i: &TemplateIssue) -> &str {
    i.diagnostic
        .args
        .get("kind")
        .map(String::as_str)
        .unwrap_or_default()
}

/// UTF-16 slice of `text`.
fn utf16_slice(text: &str, start: u32, end: u32) -> String {
    let units: Vec<u16> = text.encode_utf16().collect();
    String::from_utf16(&units[start as usize..end as usize]).unwrap()
}

async fn scan(fx: &Fx, id: Id) -> Vec<TemplateIssue> {
    fx.engine.variable_context(id).await.unwrap().issues
}

fn body_req(name: &str, body: &str) -> Request {
    raw_body(request(name, "POST", "http://127.0.0.1:1/x"), body)
}

// ---------------------------------------------------------------- AC-20

#[tokio::test]
async fn ac20_a_detects_each_kind_with_field_and_span() {
    let auth_h = with_headers(
        request("AuthH", "GET", "http://127.0.0.1:1/"),
        &[("Authorization", &format!("Bearer {BEARER}"))],
    );
    let basic_h = with_headers(
        request("BasicH", "GET", "http://127.0.0.1:1/"),
        &[("Authorization", "Basic dXNlcjpwYXNzd29yZA==")],
    );
    let api_h = with_headers(
        request("ApiH", "GET", "http://127.0.0.1:1/"),
        &[("X-Api-Key", "abcd1234efgh")],
    );
    let url = request("Url", "GET", "http://127.0.0.1:1/x?access_token=abcd1234");
    let mut auth_f = request("AuthF", "GET", "http://127.0.0.1:1/");
    auth_f.auth = basic("u", "hunter22");

    let ghp = format!(
        "ghp_{}",
        "a1B2c3D4e5".repeat(4).chars().take(36).collect::<String>()
    );
    let stripe = format!("sk_live_{}", "a1B2c3D4".repeat(3));
    let google = format!(
        "AIza{}",
        "a1B2c3D4e5_-"
            .repeat(3)
            .chars()
            .take(35)
            .collect::<String>()
    );
    let bodies: Vec<(&str, String)> = vec![
        ("aws_access_key", "AKIAIOSFODNN7EXAMPLE".into()),
        (
            "jwt",
            "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0In0.abcdefghijk".into(),
        ),
        ("github_token", ghp),
        ("slack_token", "xoxb-1234567890-abcdef".into()),
        ("stripe_key", stripe),
        ("google_api_key", google),
        ("private_key", "-----BEGIN RSA PRIVATE KEY-----".into()),
    ];
    let body_reqs: Vec<Request> = bodies
        .iter()
        .map(|(k, b)| body_req(k, &format!("x {b} y")))
        .collect();

    let mut all = vec![
        auth_h.clone(),
        basic_h.clone(),
        api_h.clone(),
        url.clone(),
        auth_f.clone(),
    ];
    all.extend(body_reqs.clone());
    let fx = open(&ws_of(all), opts(&store())).await;

    let check = |issues: &[TemplateIssue],
                 want_kind: &str,
                 field: TemplateField,
                 text: &str,
                 secret: &str| {
        let found = leaks(issues);
        let i = found
            .iter()
            .find(|i| kind(i) == want_kind)
            .unwrap_or_else(|| panic!("no {want_kind} in {issues:?}"));
        assert_eq!(i.field, field, "{want_kind}");
        let covered = utf16_slice(text, i.start, i.end);
        assert!(
            covered.contains(secret),
            "{want_kind}: span {covered:?} must cover {secret:?}"
        );
    };
    let header0 = TemplateField::Header {
        index: 0,
        part: KvPart::Value,
    };
    check(
        &scan(&fx, auth_h.id).await,
        "bearer",
        header0.clone(),
        &format!("Bearer {BEARER}"),
        BEARER,
    );
    check(
        &scan(&fx, basic_h.id).await,
        "bearer",
        header0.clone(),
        "Basic dXNlcjpwYXNzd29yZA==",
        "dXNlcjpwYXNzd29yZA==",
    );
    check(
        &scan(&fx, api_h.id).await,
        "sensitive_header",
        header0,
        "abcd1234efgh",
        "abcd1234efgh",
    );
    check(
        &scan(&fx, url.id).await,
        "sensitive_query",
        TemplateField::Url,
        &url.url,
        "abcd1234",
    );
    check(
        &scan(&fx, auth_f.id).await,
        "auth_field",
        TemplateField::Auth {
            key: "password".into(),
        },
        "hunter22",
        "hunter22",
    );
    for ((k, b), r) in bodies.iter().zip(&body_reqs) {
        let secret = b.as_str();
        check(
            &scan(&fx, r.id).await,
            k,
            TemplateField::Body,
            &format!("x {b} y"),
            secret,
        );
    }
}

#[tokio::test]
async fn ac20_b_no_issue_for_templates_short_tokens_disabled_rows_and_names() {
    let tmpl = with_headers(
        request("Tmpl", "GET", "http://127.0.0.1:1/"),
        &[("Authorization", "Bearer {{token}}")],
    );
    let short = with_headers(
        request("Short", "GET", "http://127.0.0.1:1/"),
        &[("Authorization", "Bearer abc")],
    );
    let inside = with_headers(
        raw_body(
            request("Inside", "POST", "http://127.0.0.1:1/"),
            "{{AKIAIOSFODNN7EXAMPLE}}",
        ),
        &[("X-Api-Key", "{{abcd1234efgh}}")],
    );
    let mut disabled = request("Disabled", "GET", "http://127.0.0.1:1/");
    disabled.headers = vec![kv_off("Authorization", &format!("Bearer {BEARER}"))];
    disabled.params = vec![kv_off("access_token", "abcd1234")];
    let mut named = request("AKIAIOSFODNN7EXAMPLE", "GET", "http://127.0.0.1:1/");
    named.description = format!("Bearer {BEARER} AKIAIOSFODNN7EXAMPLE");
    let reqs = vec![tmpl, short, inside, disabled, named];
    let fx = open(&ws_of(reqs.clone()), opts(&store())).await;
    for r in reqs {
        let issues = scan(&fx, r.id).await;
        assert!(leaks(&issues).is_empty(), "{}: {issues:?}", r.name);
    }
}

#[tokio::test]
async fn ac20_c_span_is_utf16() {
    let text = "é AKIAIOSFODNN7EXAMPLE";
    let r = body_req("U", text);
    let fx = open(&ws_of(vec![r.clone()]), opts(&store())).await;
    let issues = scan(&fx, r.id).await;
    let found = leaks(&issues);
    let i = found
        .iter()
        .find(|i| kind(i) == "aws_access_key")
        .expect("aws key");
    assert_eq!((i.start, i.end), (2, 22));
}

#[tokio::test]
async fn ac20_d_send_has_no_plaintext_warning_and_still_sends() {
    let srv = serve_ok();
    let r = with_headers(
        request("R", "GET", &format!("{}/x", srv.base)),
        &[("Authorization", &format!("Bearer {BEARER}"))],
    );
    let fx = open(&ws_of(vec![r.clone()]), opts(&store())).await;
    let (_, _, warnings) = fx.ok(r.id).await;
    assert!(
        !codes(&warnings).iter().any(|c| c == "secret.plaintext"),
        "{warnings:?}"
    );
    assert_eq!(srv.count(), 1);
}

#[tokio::test]
async fn ac20_e_one_sensitive_list_for_console_examples_and_scanner() {
    let srv = serve(|_| {
        Reply::ok()
            .header("api-key", "respval123")
            .header("proxy-authorization", "respval456")
    });
    let r = with_headers(
        request("R", "GET", &format!("{}/x", srv.base)),
        &[
            ("api-key", "reqval1234ab"),
            ("proxy-authorization", "reqval5678cd"),
        ],
    );
    let fx = open(&ws_of(vec![r.clone()]), opts(&store())).await;

    // Scanner.
    let issues = scan(&fx, r.id).await;
    let found = leaks(&issues);
    for index in [0u32, 1] {
        assert!(
            found.iter().any(|i| kind(i) == "sensitive_header"
                && i.field
                    == TemplateField::Header {
                        index,
                        part: KvPart::Value
                    }),
            "header {index}: {issues:?}"
        );
    }

    // Console.
    let view = fx
        .engine
        .send_for_tab("t", r.id, SendContext::default(), never())
        .await
        .unwrap()
        .unwrap();
    let e = console_of(&fx.engine, r.id);
    assert_eq!(console_header(&e, "api-key"), "***");
    assert_eq!(console_header(&e, "proxy-authorization"), "***");
    let d = dump(&e);
    for v in ["reqval1234ab", "reqval5678cd", "respval123", "respval456"] {
        assert!(!d.contains(v), "{v}: {d}");
    }

    // Example save drops them from the saved response headers.
    fx.engine
        .example_save(
            r.id,
            ResponseRef::Snapshot {
                id: view.snapshot_id,
            },
            "ex".into(),
            false,
        )
        .await
        .unwrap();
    for v in ["respval123", "respval456"] {
        assert!(
            grep_tree(fx.root(), v).is_empty(),
            "{v}: {:?}",
            grep_tree(fx.root(), v)
        );
    }
}

#[tokio::test]
async fn ac20_f_only_first_mib_of_body_is_scanned() {
    let mut late = "a".repeat(1024 * 1024 + 512 * 1024);
    late.push_str(" AKIAIOSFODNN7EXAMPLE");
    let early = format!("AKIAIOSFODNN7EXAMPLE {}", "a".repeat(1024 * 1024));
    let (l, e) = (body_req("Late", &late), body_req("Early", &early));
    let fx = open(&ws_of(vec![l.clone(), e.clone()]), opts(&store())).await;
    assert!(leaks(&scan(&fx, l.id).await).is_empty());
    assert!(
        !leaks(&scan(&fx, e.id).await).is_empty(),
        "control: key in the first MiB"
    );
}

// ---------------------------------------------------------------- AC-21

struct World {
    fx: Fx,
    st: std::sync::Arc<sendrook_storage::MemoryStore>,
    ws: Workspace,
    dev: Id,
    req: Request,
}

/// Saved request without the token; the token only lives in the dirty draft.
async fn world(dev_vars: Vec<sendrook_model::Variable>) -> World {
    let req = request("Login", "GET", "http://127.0.0.1:1/");
    let env = environment("Dev", dev_vars);
    let dev = env.id;
    let ws = ws_env(vec![collection("C", vec![Item::Request(req.clone())])], env);
    let st = store();
    let fx = open(&ws, opts(&st)).await;
    fx.engine
        .edit_request(
            req.id,
            RequestEdit::Headers(vec![kv("Authorization", &format!("Bearer {BEARER}"))]),
        )
        .await
        .unwrap();
    World {
        fx,
        st,
        ws,
        dev,
        req,
    }
}

fn header0() -> TemplateField {
    TemplateField::Header {
        index: 0,
        part: KvPart::Value,
    }
}

#[tokio::test]
async fn ac21_a_extract_to_environment() {
    let w = world(vec![]).await;
    let rev = w.fx.revision().await;
    let draft =
        w.fx.engine
            .secret_extract(
                w.req.id,
                header0(),
                7,
                23,
                "api_token".into(),
                SecretScope::Environment { id: w.dev },
                rev,
            )
            .await
            .unwrap();
    assert_eq!(
        got(&w.st, &store_key(w.ws.id, &w.dev.to_string(), "api_token")).as_deref(),
        Some(BEARER)
    );
    let env_file = text(&find_file(w.fx.root(), "dev.env.yaml"));
    assert!(env_file.contains("key: api_token"), "{env_file}");
    assert!(env_file.contains("secret: true"), "{env_file}");
    assert!(env_file.contains("value: \"\""), "{env_file}");
    assert_eq!(draft.request.headers[0].value, "Bearer {{api_token}}");
    assert!(draft.dirty);
    assert!(!text(&find_file(w.fx.root(), "login.req.yaml")).contains("api_token"));
    assert!(grep_tree(w.fx.root(), BEARER).is_empty());
}

#[tokio::test]
async fn ac21_b_extract_to_globals() {
    let w = world(vec![]).await;
    let rev = w.fx.revision().await;
    w.fx.engine
        .secret_extract(
            w.req.id,
            header0(),
            7,
            23,
            "api_token".into(),
            SecretScope::Globals,
            rev,
        )
        .await
        .unwrap();
    let manifest = text(&w.fx.path("sendrook.yaml"));
    let vars_at = manifest.find("variables:").expect("variables:");
    assert!(manifest[vars_at..].contains("key: api_token"), "{manifest}");
    assert!(manifest[vars_at..].contains("secret: true"), "{manifest}");
    assert!(!manifest.contains(BEARER));
}

#[tokio::test]
async fn ac21_c_stale_revision_name_taken_and_bad_span() {
    let w = world(vec![var("api_token", "plain")]).await;
    let before = w.fx.engine.request(w.req.id).await.unwrap();
    let rev = w.fx.revision().await;
    let scope = SecretScope::Environment { id: w.dev };
    let ex = |name: &str, start: u32, end: u32, rev: u64| {
        w.fx.engine.secret_extract(
            w.req.id,
            header0(),
            start,
            end,
            name.into(),
            scope.clone(),
            rev,
        )
    };

    assert_eq!(
        err_code(ex("fresh_name", 7, 23, rev + 7).await),
        "vars.stale_revision"
    );
    assert_eq!(
        got(&w.st, &store_key(w.ws.id, &w.dev.to_string(), "fresh_name")),
        None
    );
    assert_eq!(w.fx.engine.request(w.req.id).await.unwrap(), before);

    let err = err_of(ex("api_token", 7, 23, rev).await);
    assert_eq!(err.code(), "secret.name_taken");
    assert_eq!(
        err.args().get("name").map(String::as_str),
        Some("api_token")
    );

    assert_eq!(
        err_code(ex("other_name", 7, 999, rev).await),
        "secret.span_invalid"
    );
    assert_eq!(w.fx.engine.request(w.req.id).await.unwrap(), before);
}

/// A stale revision must not touch the store even when the target secret row
/// already exists (nothing would undo an overwrite of its stored value).
#[tokio::test]
async fn ac21_c_stale_revision_keeps_value_of_existing_secret_row() {
    let w = world(vec![secret_var("api_token")]).await;
    let key = store_key(w.ws.id, &w.dev.to_string(), "api_token");
    put(&w.st, &key, "previous-value");
    let before = w.fx.engine.request(w.req.id).await.unwrap();
    let rev = w.fx.revision().await;

    let res =
        w.fx.engine
            .secret_extract(
                w.req.id,
                header0(),
                7,
                23,
                "api_token".into(),
                SecretScope::Environment { id: w.dev },
                rev + 7,
            )
            .await;

    assert_eq!(err_code(res), "vars.stale_revision");
    assert_eq!(got(&w.st, &key).as_deref(), Some("previous-value"));
    assert_eq!(w.fx.engine.request(w.req.id).await.unwrap(), before);
}

#[tokio::test]
async fn ac21_d_extract_auth_password_field() {
    let mut req = request("Login", "GET", "http://127.0.0.1:1/");
    req.auth = basic("u", "hunter22");
    let env = environment("Dev", vec![]);
    let dev = env.id;
    let ws = ws_env(vec![collection("C", vec![Item::Request(req.clone())])], env);
    let fx = open(&ws, opts(&store())).await;
    let rev = fx.revision().await;
    let draft = fx
        .engine
        .secret_extract(
            req.id,
            TemplateField::Auth {
                key: "password".into(),
            },
            0,
            8,
            "password".into(),
            SecretScope::Environment { id: dev },
            rev,
        )
        .await
        .unwrap();
    let Auth::Basic(b) = &draft.request.auth else {
        panic!("basic expected: {:?}", draft.request.auth)
    };
    assert_eq!(b.password, "{{password}}");
    assert_eq!(b.username, "u");
}
