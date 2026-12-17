//! T15: plaintext secret detection (`secret.plaintext` issues in
//! `variable_context`, AC-20), `Engine::secret_extract` (AC-21) and `leaks::mask_text`.
//!
//! Every engine runs on an injected `MemoryStore`; servers are local (127.0.0.1:0).

#[path = "acceptance_m3/common.rs"]
mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use common::{
    Fx, Reply, collection, completed, environment, err_code, err_of, kv, kv_off, raw_body, request,
    serve, serve_ok, var, with_headers, workspace, yaml,
};
use sendrook_engine::leaks::mask_text;
use sendrook_engine::{CancellationToken, Engine, EngineShared, SharedOptions};
use sendrook_model::{
    Auth, BasicAuth, ConsoleFilter, Extra, Id, Item, KvPart, Request, RequestEdit, ResponseRef,
    SecretScope, TemplateField, TemplateIssue, Variable, Workspace,
};
use sendrook_storage::{MemoryStore, SecretStore, secret_key};

const CODE: &str = "secret.plaintext";
const TOKEN: &str = "abcdefgh12345678";
const AWS: &str = "AKIAIOSFODNN7EXAMPLE";

fn engine_on(store: Arc<dyn SecretStore>) -> Engine {
    Engine::with_shared(
        EngineShared::new(SharedOptions {
            secret_store: std::sync::Arc::new(sendrook_storage::OneStore(store)),
            ..SharedOptions::new(sendrook_test_support::memory_stores())
        })
        .unwrap(),
    )
}

fn secret_row(key: &str) -> Variable {
    Variable {
        secret: true,
        ..var(key, "")
    }
}

/// A workspace whose collection holds `reqs`, with environment "Dev" (`dev_vars`).
fn ws_of(reqs: Vec<Request>, dev_vars: Vec<Variable>) -> (Workspace, Id) {
    let c = collection("C", reqs.into_iter().map(Item::Request).collect());
    let mut ws = workspace(vec![c]);
    let dev = environment("Dev", dev_vars);
    let dev_id = dev.id;
    ws.environments = vec![dev];
    (ws, dev_id)
}

async fn open(ws: &Workspace) -> (Fx, Arc<MemoryStore>) {
    let store = Arc::new(MemoryStore::default());
    let fx = Fx::open_on(ws, engine_on(store.clone())).await;
    (fx, store)
}

/// The `secret.plaintext` issues of request `id`.
async fn leaks(fx: &Fx, id: Id) -> Vec<TemplateIssue> {
    let ctx = fx.engine.variable_context(id).await.unwrap();
    ctx.issues
        .into_iter()
        .filter(|i| i.diagnostic.code == CODE)
        .collect()
}

fn kind(i: &TemplateIssue) -> &str {
    i.diagnostic
        .args
        .get("kind")
        .map(String::as_str)
        .unwrap_or("")
}

/// UTF-16 span of the first `needle` in `text`.
fn span_of(text: &str, needle: &str) -> (u32, u32) {
    let byte = text.find(needle).unwrap();
    let start = text[..byte].encode_utf16().count() as u32;
    (start, start + needle.encode_utf16().count() as u32)
}

/// Asserts an issue of `kind` on `field` whose span covers `start..end`.
fn assert_leak(issues: &[TemplateIssue], want: &str, field: &TemplateField, start: u32, end: u32) {
    assert!(
        issues
            .iter()
            .any(|i| kind(i) == want && &i.field == field && i.start <= start && i.end >= end),
        "no {want} issue on {field:?} covering {start}..{end}: {issues:?}"
    );
}

fn header0() -> TemplateField {
    TemplateField::Header {
        index: 0,
        part: KvPart::Value,
    }
}

fn basic(password: &str) -> Auth {
    Auth::Basic(BasicAuth {
        username: "user".into(),
        password: password.into(),
        extra: Extra::new(),
    })
}

/// Every file under `dir` whose bytes contain `needle`.
fn files_containing(dir: &Path, needle: &str) -> Vec<PathBuf> {
    fn walk(dir: &Path, needle: &[u8], out: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, needle, out);
            } else if fs::read(&path)
                .unwrap()
                .windows(needle.len())
                .any(|w| w == needle)
            {
                out.push(path);
            }
        }
    }
    let mut out = vec![];
    walk(dir, needle.as_bytes(), &mut out);
    out
}

// ---------------------------------------------------------------- AC-20

#[tokio::test]
async fn ac20_a_headers_url_and_auth_literals_are_reported() {
    let bearer = with_headers(
        request("Bearer", "GET", "https://api.example.com/"),
        &[("Authorization", &format!("Bearer {TOKEN}"))],
    );
    let basic_hdr = with_headers(
        request("Basic", "GET", "https://api.example.com/"),
        &[("Authorization", "Basic dXNlcjpwYXNzd29yZA==")],
    );
    let api_key = with_headers(
        request("ApiKey", "GET", "https://api.example.com/"),
        &[("X-Api-Key", "abcd1234efgh")],
    );
    let url = "https://api.example.com/v1?access_token=abcd1234";
    let query = request("Query", "GET", url);
    let mut auth = request("Auth", "GET", "https://api.example.com/");
    auth.auth = basic("hunter22");
    let ids = [bearer.id, basic_hdr.id, api_key.id, query.id, auth.id];
    let (ws, _) = ws_of(vec![bearer, basic_hdr, api_key, query, auth], vec![]);
    let (fx, _) = open(&ws).await;

    let value = format!("Bearer {TOKEN}");
    let (s, e) = span_of(&value, TOKEN);
    assert_leak(&leaks(&fx, ids[0]).await, "bearer", &header0(), s, e);

    let value = "Basic dXNlcjpwYXNzd29yZA==";
    let (s, e) = span_of(value, "dXNlcjpwYXNzd29yZA==");
    assert_leak(&leaks(&fx, ids[1]).await, "bearer", &header0(), s, e);

    let (s, e) = span_of("abcd1234efgh", "abcd1234efgh");
    assert_leak(
        &leaks(&fx, ids[2]).await,
        "sensitive_header",
        &header0(),
        s,
        e,
    );

    let (s, e) = span_of(url, "abcd1234");
    assert_leak(
        &leaks(&fx, ids[3]).await,
        "sensitive_query",
        &TemplateField::Url,
        s,
        e,
    );

    let field = TemplateField::Auth {
        key: "password".into(),
    };
    assert_leak(&leaks(&fx, ids[4]).await, "auth_field", &field, 0, 8);
}

#[tokio::test]
async fn ac20_a_body_patterns_are_reported_by_kind() {
    let google = format!("AIza{}", &"A1b2C3d4E5".repeat(4)[..35]);
    let samples: Vec<(&str, String)> = vec![
        ("aws_access_key", AWS.to_owned()),
        (
            "jwt",
            "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0In0.abcdefghijk".to_owned(),
        ),
        ("github_token", format!("ghp_{}", "a1B2c3D4e5F6".repeat(3))),
        ("slack_token", "xoxb-1234567890-abcdef".to_owned()),
        ("stripe_key", format!("sk_live_{}", "a1B2c3D4".repeat(3))),
        ("google_api_key", google),
        ("private_key", "-----BEGIN RSA PRIVATE KEY-----".to_owned()),
    ];
    let reqs: Vec<Request> = samples
        .iter()
        .map(|(k, body)| raw_body(request(k, "POST", "https://api.example.com/"), body))
        .collect();
    let ids: Vec<Id> = reqs.iter().map(|r| r.id).collect();
    let (ws, _) = ws_of(reqs, vec![]);
    let (fx, _) = open(&ws).await;
    for ((want, body), id) in samples.iter().zip(ids) {
        let (s, e) = span_of(body, body);
        assert_leak(&leaks(&fx, id).await, want, &TemplateField::Body, s, e);
    }
}

#[tokio::test]
async fn ac20_b_templates_short_values_disabled_rows_and_names_are_not_reported() {
    let templated = with_headers(
        request("Templated", "GET", "https://api.example.com/"),
        &[("Authorization", "Bearer {{token}}")],
    );
    let short = with_headers(
        request("Short", "GET", "https://api.example.com/"),
        &[("Authorization", "Bearer abc")],
    );
    let in_braces = raw_body(
        request("Braces", "POST", "https://api.example.com/"),
        &format!("x {{{{{AWS}}}}} y"),
    );
    let mut disabled = request("Disabled", "GET", "https://api.example.com/");
    disabled.headers = vec![kv_off("X-Api-Key", "abcd1234efgh")];
    disabled.params = vec![kv_off("access_token", "abcd1234efgh")];
    let mut named = request(AWS, "GET", "https://api.example.com/");
    named.description = format!("ghp_{}", "a1B2c3D4e5F6".repeat(3));
    let reqs = vec![templated, short, in_braces, disabled, named];
    let ids: Vec<Id> = reqs.iter().map(|r| r.id).collect();
    let (ws, _) = ws_of(reqs, vec![]);
    let (fx, _) = open(&ws).await;
    for id in ids {
        let found = leaks(&fx, id).await;
        assert!(found.is_empty(), "{found:?}");
    }
}

#[tokio::test]
async fn ac20_c_body_spans_are_utf16() {
    let r = raw_body(
        request("Utf16", "POST", "https://api.example.com/"),
        &format!("é {AWS}"),
    );
    let id = r.id;
    let (ws, _) = ws_of(vec![r], vec![]);
    let (fx, _) = open(&ws).await;
    let found = leaks(&fx, id).await;
    assert!(
        found.iter().any(|i| kind(i) == "aws_access_key"
            && i.field == TemplateField::Body
            && i.start == 2
            && i.end == 22),
        "{found:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac20_d_sending_a_leaking_request_adds_no_warning_and_still_sends() {
    let server = serve_ok();
    let r = with_headers(
        request("Send", "GET", &format!("{}/x", server.base)),
        &[("Authorization", &format!("Bearer {TOKEN}"))],
    );
    let id = r.id;
    let (ws, _) = ws_of(vec![r], vec![]);
    let (fx, _) = open(&ws).await;
    let (_, _, warnings) = completed(fx.send(id).await.unwrap());
    assert!(warnings.iter().all(|w| w.code != CODE), "{warnings:?}");
    assert_eq!(server.count(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac20_e_one_sensitive_list_for_console_examples_and_scanner() {
    let server = serve(|_| {
        Reply::ok()
            .header("api-key", "resp-key-123456789")
            .header("proxy-authorization", "resp-proxy-123456789")
    });
    let r = with_headers(
        request("Sensitive", "GET", &format!("{}/x", server.base)),
        &[
            ("api-key", "abcd1234efgh"),
            ("proxy-authorization", "wxyz5678ijkl"),
        ],
    );
    let id = r.id;
    let (ws, _) = ws_of(vec![r], vec![]);
    let (fx, _) = open(&ws).await;

    // Scanner.
    let found = leaks(&fx, id).await;
    for (index, value) in [(0, "abcd1234efgh"), (1, "wxyz5678ijkl")] {
        let field = TemplateField::Header {
            index,
            part: KvPart::Value,
        };
        let (s, e) = span_of(value, value);
        assert_leak(&found, "sensitive_header", &field, s, e);
    }

    // Console.
    let tab = Id::new().to_string();
    let view = fx
        .engine
        .send_for_tab(&tab, id, Default::default(), CancellationToken::new())
        .await
        .unwrap()
        .expect("completed");
    let snap = fx.engine.console_list(ConsoleFilter::default());
    let entry = fx
        .engine
        .console_get(snap.entries.first().expect("an entry").id)
        .unwrap();
    let sent = entry.sent.expect("sent");
    for (name, value) in [
        ("api-key", "abcd1234efgh"),
        ("proxy-authorization", "wxyz5678ijkl"),
    ] {
        let values: Vec<&str> = sent
            .headers
            .iter()
            .filter(|h| h.name.eq_ignore_ascii_case(name))
            .map(|h| h.value.as_str())
            .collect();
        assert!(!values.is_empty(), "{name} missing");
        assert!(
            values.iter().all(|v| !v.contains(value)),
            "{name}: {values:?}"
        );
    }

    // Saved example.
    fx.engine
        .example_save(
            id,
            ResponseRef::Snapshot {
                id: view.snapshot_id,
            },
            "Ex".into(),
            false,
        )
        .await
        .unwrap();
    for value in ["resp-key-123456789", "resp-proxy-123456789"] {
        assert!(
            files_containing(fx.root(), value).is_empty(),
            "{value} saved"
        );
    }
}

#[tokio::test]
async fn ac20_f_only_the_first_mib_of_the_body_is_scanned() {
    let early = raw_body(
        request("Early", "POST", "https://api.example.com/"),
        &format!("{AWS}{}", " ".repeat(1_572_864)),
    );
    let late = raw_body(
        request("Late", "POST", "https://api.example.com/"),
        &format!("{}{AWS}", " ".repeat(1_572_864)),
    );
    let (early_id, late_id) = (early.id, late.id);
    let (ws, _) = ws_of(vec![early, late], vec![]);
    let (fx, _) = open(&ws).await;
    let found = leaks(&fx, early_id).await;
    assert!(
        found.iter().any(|i| kind(i) == "aws_access_key"),
        "{found:?}"
    );
    let found = leaks(&fx, late_id).await;
    assert!(found.is_empty(), "{found:?}");
}

// ---------------------------------------------------------------- AC-21

/// A saved request "R" (no headers) whose draft carries `Authorization: Bearer TOKEN`.
async fn extract_world(dev_vars: Vec<Variable>) -> (Fx, Arc<MemoryStore>, Workspace, Id, Id) {
    let r = request("R", "GET", "https://api.example.com/");
    let id = r.id;
    let (ws, dev) = ws_of(vec![r], dev_vars);
    let (fx, store) = open(&ws).await;
    fx.engine
        .edit_request(
            id,
            RequestEdit::Headers(vec![kv("Authorization", &format!("Bearer {TOKEN}"))]),
        )
        .await
        .unwrap();
    (fx, store, ws, id, dev)
}

async fn revision(fx: &Fx, id: Id) -> u64 {
    fx.engine.variable_context(id).await.unwrap().revision
}

fn token_span() -> (u32, u32) {
    span_of(&format!("Bearer {TOKEN}"), TOKEN)
}

#[tokio::test]
async fn ac21_a_extract_to_environment_stores_value_adds_secret_row_and_templates_draft() {
    let (fx, store, ws, id, dev) = extract_world(vec![var("host", "h")]).await;
    let before = common::files(fx.root());
    let rev = revision(&fx, id).await;
    let (start, end) = token_span();
    let scope = SecretScope::Environment { id: dev };
    let draft = fx
        .engine
        .secret_extract(
            id,
            header0(),
            start,
            end,
            "api_token".into(),
            scope.clone(),
            rev,
        )
        .await
        .unwrap();

    assert!(draft.dirty);
    assert_eq!(draft.request.headers[0].value, "Bearer {{api_token}}");
    assert_eq!(
        fx.engine.request(id).await.unwrap().request.headers[0].value,
        "Bearer {{api_token}}"
    );
    assert_eq!(
        store.get(&secret_key(&ws.id, &scope, "api_token")).unwrap(),
        Some(TOKEN.to_owned())
    );
    let env = fx
        .engine
        .environments()
        .await
        .unwrap()
        .environments
        .into_iter()
        .find(|e| e.id == dev)
        .unwrap();
    let row = env
        .variables
        .iter()
        .find(|v| v.key == "api_token")
        .expect("api_token row");
    assert!(row.secret);
    assert_eq!(row.value, "");

    // The env file has the row with an empty value; the request file is unchanged.
    let written = files_containing(fx.root(), "api_token");
    assert!(!written.is_empty(), "no file holds api_token");
    for path in &written {
        let doc = yaml(path);
        let rows = doc["variables"].as_array().expect("variables");
        let row = rows.iter().find(|r| r["key"] == "api_token").unwrap();
        assert_eq!(row["value"].as_str().unwrap_or(""), "");
    }
    let after = common::files(fx.root());
    for (path, bytes) in &after {
        if before.get(path) != Some(bytes) {
            let text = String::from_utf8_lossy(bytes);
            assert!(!text.contains("{{api_token}}"), "{path} written");
        }
    }
    assert!(files_containing(fx.root(), TOKEN).is_empty());
}

#[tokio::test]
async fn ac21_b_extract_to_globals_writes_the_workspace_variables() {
    let (fx, store, ws, id, _) = extract_world(vec![]).await;
    let rev = revision(&fx, id).await;
    let (start, end) = token_span();
    fx.engine
        .secret_extract(
            id,
            header0(),
            start,
            end,
            "api_token".into(),
            SecretScope::Globals,
            rev,
        )
        .await
        .unwrap();
    let doc = yaml(&fx.root().join("sendrook.yaml"));
    let row = doc["variables"]
        .as_array()
        .expect("variables")
        .iter()
        .find(|r| r["key"] == "api_token")
        .cloned()
        .expect("api_token row");
    assert_eq!(row["value"].as_str().unwrap_or(""), "");
    let globals = fx.engine.environments().await.unwrap().globals;
    assert!(globals.iter().any(|v| v.key == "api_token" && v.secret));
    assert_eq!(
        store
            .get(&secret_key(&ws.id, &SecretScope::Globals, "api_token"))
            .unwrap(),
        Some(TOKEN.to_owned())
    );
    assert!(files_containing(fx.root(), TOKEN).is_empty());
}

#[tokio::test]
async fn ac21_c_stale_revision_changes_nothing() {
    let (fx, store, ws, id, dev) = extract_world(vec![secret_row("other")]).await;
    let old = revision(&fx, id).await;
    let scope = SecretScope::Environment { id: dev };
    fx.engine
        .secret_set(scope.clone(), "other".into(), "x".into())
        .await
        .unwrap();
    assert_ne!(revision(&fx, id).await, old);
    let (start, end) = token_span();
    let r = fx
        .engine
        .secret_extract(
            id,
            header0(),
            start,
            end,
            "api_token".into(),
            scope.clone(),
            old,
        )
        .await;
    assert_eq!(err_code(r), "vars.stale_revision");
    assert_eq!(
        store.get(&secret_key(&ws.id, &scope, "api_token")).unwrap(),
        None
    );
    assert_eq!(
        fx.engine.request(id).await.unwrap().request.headers[0].value,
        format!("Bearer {TOKEN}")
    );
    let env = fx.engine.environments().await.unwrap().environments;
    assert!(
        env.iter()
            .all(|e| e.variables.iter().all(|v| v.key != "api_token"))
    );
}

#[tokio::test]
async fn ac21_c_name_of_a_plain_row_is_taken() {
    let (fx, _, _, id, dev) = extract_world(vec![var("api_token", "plain")]).await;
    let rev = revision(&fx, id).await;
    let (start, end) = token_span();
    let r = fx
        .engine
        .secret_extract(
            id,
            header0(),
            start,
            end,
            "api_token".into(),
            SecretScope::Environment { id: dev },
            rev,
        )
        .await;
    let e = err_of(r);
    assert_eq!(e.code(), "secret.name_taken");
    assert_eq!(e.args().get("name").map(String::as_str), Some("api_token"));
}

#[tokio::test]
async fn ac21_c_span_outside_the_field_text_is_invalid() {
    let (fx, _, _, id, dev) = extract_world(vec![]).await;
    let rev = revision(&fx, id).await;
    let r = fx
        .engine
        .secret_extract(
            id,
            header0(),
            7,
            200,
            "api_token".into(),
            SecretScope::Environment { id: dev },
            rev,
        )
        .await;
    assert_eq!(err_code(r), "secret.span_invalid");
}

#[tokio::test]
async fn ac21_d_extract_from_basic_password_templates_the_auth_field() {
    let r = request("R", "GET", "https://api.example.com/");
    let id = r.id;
    let (ws, dev) = ws_of(vec![r], vec![]);
    let (fx, _) = open(&ws).await;
    fx.engine
        .edit_request(id, RequestEdit::Auth(basic("hunter22")))
        .await
        .unwrap();
    let rev = revision(&fx, id).await;
    let draft = fx
        .engine
        .secret_extract(
            id,
            TemplateField::Auth {
                key: "password".into(),
            },
            0,
            8,
            "pw".into(),
            SecretScope::Environment { id: dev },
            rev,
        )
        .await
        .unwrap();
    match draft.request.auth {
        Auth::Basic(b) => assert_eq!(b.password, "{{pw}}"),
        other => panic!("auth changed kind: {other:?}"),
    }
}

// ---- `leaks::mask_text`: the masking of text leaving the machine ----

#[test]
fn ac09_f_mask_text_masks_a_jwt_in_free_text_and_counts_it() {
    assert_eq!(
        mask_text("see eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.c2lnbmF0dXJl now"),
        ("see *** now".to_owned(), 1)
    );
}

#[test]
fn ac09_f_mask_text_keeps_text_without_a_match() {
    let text = "POST http://127.0.0.1:8080/post\nX-Api-Key: ***\n→ 200 OK";
    assert_eq!(mask_text(text), (text.to_owned(), 0));
}

#[test]
fn ac09_f_mask_text_masks_a_whole_pem_private_key() {
    let pem =
        "-----BEGIN PRIVATE KEY-----\nMIIEvQIBADANBgkqhkiG9w0BAQEFAASC\n-----END PRIVATE KEY-----";
    let (text, count) = mask_text(&format!("key:\n{pem}\nafter"));
    assert_eq!(text, "key:\n***\nafter");
    assert_eq!(count, 1);
}

#[test]
fn ac09_f_mask_text_masks_an_escaped_pem_in_json_and_a_cut_one() {
    let json = r#"{"private_key":"-----BEGIN RSA PRIVATE KEY-----\nMIIEvQIBADANBgkqhkiG9w0B\n-----END RSA PRIVATE KEY-----\n","id":1}"#;
    let (text, _) = mask_text(json);
    assert_eq!(text, r#"{"private_key":"***","id":1}"#);
    let (text, _) = mask_text("x -----BEGIN EC PRIVATE KEY-----\nMHcCAQEEIBkg\n[truncated]");
    assert_eq!(text, "x ***");
}

#[test]
fn ac09_f_mask_text_masks_a_private_key_field_of_any_shape() {
    let json =
        r#"{"privateKey": "MIIEvQIBADANBgkqhkiG9w0B\"x", "client_private_key":"abc","name":"n"}"#;
    let (text, count) = mask_text(json);
    assert_eq!(
        text,
        r#"{"privateKey": "***", "client_private_key":"***","name":"n"}"#
    );
    assert_eq!(count, 2);
}
