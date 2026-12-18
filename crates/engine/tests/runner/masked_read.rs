//! The masked read of a request, the trust gate and the masked send of the engine, over
//! server S and workspaces W (trusted) and U (not trusted).
//!
//! Checks:
//! - `request_masked(Post JSON)` → `unsaved false`, params `api_key = ***`,
//!   header `X-Api-Key: ***`, Bearer token `{{token}}`, body without the JWT nor the PEM
//!   body and with `***`; nothing of `s3cret`, `k-header-1`, `k-query-1`; an unsaved
//!   edit → `unsaved true` with the new URL; a folder → `export.not_a_request`; an
//!   unknown id → the code of `Engine::request`
//! - `trusted_gate` on U (Unknown, then Denied) → `workspace.trust_required`;
//!   on W → `Ok`
//! - `send_json_masked(Post JSON, Dev, cancel, 32768)` → 200, not truncated,
//!   not binary, `application/json`, URL `api_key=***`, headers `[{name, value}]`, JWT
//!   masked, no secret; `Big` truncated at the cap, `Png` binary without a body; a
//!   cancelled send → `cancelled true`
//! - `send_json_masked(Echo)` → server S reflects the real values, the result
//!   holds none of them and holds `***`
//! - `leaks::mask_text` gives the strings and counts of the former context
//!   masking on its five samples
//! - `request_masked` of a plugin auth → every typed field `***`, `{{…}}` kept
//! - `send_json_masked` of a text body holding a GitHub token (no sensitive key) → the
//!   token masked; one across the 32 KiB cut → none of its head left, `truncated`

use std::time::Duration;

use sendrook_engine::leaks::mask_text;
use sendrook_engine::{CancellationToken, Engine};
use sendrook_model::{
    Auth, BearerAuth, Body, Extra, Id, KeyValue, NewItem, ParentRef, PluginAuth, RawLang,
    RequestEdit, RequestKind, SendContext, TrustDecision, Variable, WorkspaceTemplate,
};
use sendrook_test_support::ai::EchoServer;
use tempfile::TempDir;

use crate::ai_support::{HEADER_KEY, Machine, QUERY_KEY, S_JWT, TOKEN, machine};

/// The body of the PEM private key in the body of `Post JSON`.
const PEM_BODY: &str = "MIIBVQ";
/// The response body cap of the sends.
const CAP: usize = 32_768;

/// Ids of workspace W or U.
struct Ws {
    auth: Id,
    post_json: Id,
    echo: Id,
    big: Id,
    png: Id,
    hang: Id,
}

/// A machine with its own workspace root dir.
struct Open {
    _root: TempDir,
    m: Machine,
    ws: Ws,
}

fn var(key: &str, value: &str, secret: bool) -> Variable {
    Variable {
        key: key.into(),
        value: value.into(),
        enabled: true,
        prompt: false,
        secret,
        description: None,
        extra: Extra::new(),
    }
}

fn raw(text: String) -> Body {
    Body::Raw {
        lang: RawLang::Json,
        text,
        extra: Extra::new(),
    }
}

/// Adds a request `name` under `parent` with the given edits, saved.
async fn add(e: &Engine, parent: ParentRef, name: &str, edits: Vec<RequestEdit>) -> Id {
    let (id, _) = e
        .create_request(parent, name, None, RequestKind::Http)
        .await
        .unwrap();
    for edit in edits {
        e.edit_request(id, edit).await.unwrap();
    }
    e.save_request(id).await.unwrap();
    id
}

/// `POST {{base}}{path}` with `api_key = k-query-1`, `X-Api-Key: k-header-1`, Bearer
/// `{{token}}` and `body`.
fn credentialed(path: &str, body: String) -> Vec<RequestEdit> {
    vec![
        RequestEdit::Method("POST".into()),
        RequestEdit::Url(format!("{{{{base}}}}{path}?api_key={QUERY_KEY}")),
        RequestEdit::Headers(vec![KeyValue::new("X-Api-Key", HEADER_KEY)]),
        RequestEdit::Auth(Auth::Bearer(BearerAuth {
            token: "{{token}}".into(),
            prefix: None,
            extra: Extra::new(),
        })),
        RequestEdit::Body(raw(body)),
    ]
}

fn get(url: String) -> Vec<RequestEdit> {
    vec![RequestEdit::Url(url)]
}

/// A machine with a workspace shaped like W at `<tmp>/w`: environment `Dev` (selected)
/// with `base = <base>` and secret `token = s3cret`, collection `Shop` → folder `Auth`
/// → `Post JSON` and `Echo`, plus `Big`, `Png` and `Hang` (to `hang_port`).
async fn open(base: &str, hang_port: u16) -> Open {
    let root = tempfile::tempdir().unwrap();
    let m = machine().await;
    let e = &m.engine;
    e.create_workspace(&root.path().join("w"), "Shop", WorkspaceTemplate::Empty)
        .await
        .unwrap();
    let revision = e.environments().await.unwrap().revision;
    let snapshot = e.create_environment("Dev".into(), revision).await.unwrap();
    let mut dev = (snapshot.environments.iter())
        .find(|env| env.name == "Dev")
        .unwrap()
        .clone();
    dev.variables = vec![var("base", base, false), var("token", "", true)];
    let dev_id = dev.id;
    e.save_environment(dev, snapshot.revision).await.unwrap();
    e.secret_set(
        sendrook_model::SecretScope::Environment { id: dev_id },
        "token".into(),
        TOKEN.into(),
    )
    .await
    .unwrap();
    e.select_environment(Some(dev_id)).await.unwrap();
    let (shop, _) = e
        .create_item(ParentRef::Workspace, NewItem::Collection, "Shop", None)
        .await
        .unwrap();
    let (auth, _) = e
        .create_item(ParentRef::Collection(shop), NewItem::Folder, "Auth", None)
        .await
        .unwrap();
    let post_body = format!(
        r#"{{"name":"Sendrook","jwt":"{S_JWT}","key":"-----BEGIN PRIVATE KEY-----\n{PEM_BODY}\n-----END PRIVATE KEY-----"}}"#
    );
    let post_json = add(
        e,
        ParentRef::Folder(auth),
        "Post JSON",
        credentialed("/post", post_body),
    )
    .await;
    let echo = add(
        e,
        ParentRef::Folder(auth),
        "Echo",
        credentialed("/echo", r#"{"t":"{{token}}"}"#.into()),
    )
    .await;
    let in_shop = ParentRef::Collection(shop);
    let big = add(e, in_shop, "Big", get("{{base}}/big".into())).await;
    let png = add(e, in_shop, "Png", get("{{base}}/png".into())).await;
    let hang = add(
        e,
        in_shop,
        "Hang",
        get(format!("http://127.0.0.1:{hang_port}/")),
    )
    .await;
    Open {
        _root: root,
        m,
        ws: Ws {
            auth,
            post_json,
            echo,
            big,
            png,
            hang,
        },
    }
}

fn assert_no_secret(text: &str) {
    for secret in [TOKEN, HEADER_KEY, QUERY_KEY] {
        assert!(!text.contains(secret), "{secret} in:\n{text}");
    }
}

// ---- the masked read of a request ----

#[tokio::test(flavor = "multi_thread")]
async fn ac14_a_request_masked_hides_typed_credentials_and_body_leaks() {
    let s = EchoServer::start().await;
    let w = open(&s.url(), 9).await;
    let masked = w.m.engine.request_masked(w.ws.post_json).await.unwrap();
    assert!(!masked.unsaved);
    let r = &masked.request;
    let param = r.params.iter().find(|p| p.key == "api_key").unwrap();
    assert_eq!(param.value, "***");
    let header = r.headers.iter().find(|h| h.key == "X-Api-Key").unwrap();
    assert_eq!(header.value, "***");
    match &r.auth {
        Auth::Bearer(b) => assert_eq!(b.token, "{{token}}"),
        other => panic!("auth {other:?}"),
    }
    let Body::Raw { text, .. } = &r.body else {
        panic!("body {:?}", r.body);
    };
    assert!(!text.contains(S_JWT), "{text}");
    assert!(!text.contains(PEM_BODY), "{text}");
    assert!(text.contains("***"), "{text}");
    assert_no_secret(&serde_json::to_string(&masked).unwrap());
    assert_eq!(s.hits(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_a_request_masked_reads_the_unsaved_draft() {
    let s = EchoServer::start().await;
    let w = open(&s.url(), 9).await;
    w.m.engine
        .edit_request(w.ws.post_json, RequestEdit::Url("{{base}}/post2".into()))
        .await
        .unwrap();
    let masked = w.m.engine.request_masked(w.ws.post_json).await.unwrap();
    assert!(masked.unsaved);
    assert!(
        masked.request.url.contains("/post2"),
        "{}",
        masked.request.url
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_a_request_masked_refuses_a_folder_and_an_unknown_id() {
    let s = EchoServer::start().await;
    let w = open(&s.url(), 9).await;
    let e = &w.m.engine;
    assert!(e.request_masked(w.ws.auth).await.is_err());
    let unknown = Id::new();
    let got = e.request_masked(unknown).await.unwrap_err();
    let want = e.request(unknown).await.unwrap_err();
    assert_eq!(got.code(), want.code());
}

// ---- the trust gate ----

#[tokio::test(flavor = "multi_thread")]
async fn ac15_a_trusted_gate_opens_only_on_a_trusted_workspace() {
    let s = EchoServer::start().await;
    let w = open(&s.url(), 9).await;
    let u = open(&s.url(), 9).await;
    u.m.engine
        .set_workspace_trust(TrustDecision::Revoke)
        .await
        .unwrap();
    let err = u.m.engine.trusted_gate().await.unwrap_err();
    assert_eq!(err.code(), "workspace.trust_required");
    u.m.engine
        .set_workspace_trust(TrustDecision::Deny)
        .await
        .unwrap();
    let err = u.m.engine.trusted_gate().await.unwrap_err();
    assert_eq!(err.code(), "workspace.trust_required");
    w.m.engine.trusted_gate().await.unwrap();
}

// ---- the masked send ----

#[tokio::test(flavor = "multi_thread")]
async fn ac17_a_send_json_masked_answers_the_masked_response() {
    let s = EchoServer::start().await;
    let w = open(&s.url(), 9).await;
    let sent =
        w.m.engine
            .send_json_masked(
                w.ws.post_json,
                SendContext::default(),
                CancellationToken::new(),
                CAP,
            )
            .await
            .unwrap();
    assert_eq!(s.hits(), 1);
    assert_eq!(sent.status, 200);
    assert!(!sent.truncated);
    assert!(!sent.binary);
    assert!(!sent.cancelled);
    assert_eq!(sent.content_type.as_deref(), Some("application/json"));
    assert!(sent.url.contains("api_key=***"), "{}", sent.url);
    assert!(!sent.headers.is_empty());
    let json = serde_json::to_value(&sent).unwrap();
    assert!(json["headers"][0]["name"].is_string(), "{json}");
    assert!(json["headers"][0]["value"].is_string(), "{json}");
    let body = sent.body.as_deref().unwrap();
    assert!(!body.contains(S_JWT), "{body}");
    assert!(body.contains("***"), "{body}");
    assert_no_secret(&json.to_string());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_a_send_json_masked_cuts_a_big_body_and_drops_a_binary_one() {
    let s = EchoServer::start().await;
    let w = open(&s.url(), 9).await;
    let e = &w.m.engine;
    let big = e
        .send_json_masked(
            w.ws.big,
            SendContext::default(),
            CancellationToken::new(),
            CAP,
        )
        .await
        .unwrap();
    assert!(big.truncated);
    assert_eq!(big.body_size, 40_960);
    assert!(big.body.as_deref().unwrap().len() <= CAP);
    let png = e
        .send_json_masked(
            w.ws.png,
            SendContext::default(),
            CancellationToken::new(),
            CAP,
        )
        .await
        .unwrap();
    assert!(png.binary);
    assert_eq!(png.body_size, 2_000);
    assert!(png.body.is_none());
    let json = serde_json::to_value(&png).unwrap();
    assert!(json.get("body").is_none(), "{json}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_a_send_json_masked_reports_a_cancelled_send() {
    let hole = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = hole.local_addr().unwrap().port();
    let s = EchoServer::start().await;
    let w = open(&s.url(), port).await;
    let cancel = CancellationToken::new();
    let fire = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(300)).await;
        fire.cancel();
    });
    let sent =
        w.m.engine
            .send_json_masked(w.ws.hang, SendContext::default(), cancel, CAP)
            .await
            .unwrap();
    assert!(sent.cancelled);
    drop(hole);
}

// ---- the server gets real values, the masked send hides them ----

#[tokio::test(flavor = "multi_thread")]
async fn ac17_e_send_json_masked_masks_what_the_server_reflects() {
    let s = EchoServer::start().await;
    let w = open(&s.url(), 9).await;
    let e = &w.m.engine;
    let plain = e
        .send_json(w.ws.echo, SendContext::default(), CancellationToken::new())
        .await
        .unwrap();
    let reflected = plain["response"]["body"]["text"].as_str().unwrap();
    for secret in [TOKEN, HEADER_KEY, QUERY_KEY] {
        assert!(
            reflected.contains(secret),
            "{secret} not reflected:\n{reflected}"
        );
    }
    let sent = e
        .send_json_masked(
            w.ws.echo,
            SendContext::default(),
            CancellationToken::new(),
            CAP,
        )
        .await
        .unwrap();
    assert_eq!(s.hits(), 2);
    assert_eq!(sent.status, 200);
    assert!(sent.body.as_deref().unwrap().contains("***"), "{sent:?}");
    assert_no_secret(&serde_json::to_string(&sent).unwrap());
}

// ---- `leaks::mask_text` on the former context masking samples ----

#[test]
fn ac32_c_mask_text_gives_the_old_results_on_the_five_samples() {
    assert_eq!(
        mask_text(&format!("see {S_JWT} now")),
        ("see *** now".to_owned(), 1)
    );
    let plain = "POST http://127.0.0.1:8080/post\nX-Api-Key: ***\n→ 200 OK";
    assert_eq!(mask_text(plain), (plain.to_owned(), 0));
    let pem =
        "-----BEGIN PRIVATE KEY-----\nMIIEvQIBADANBgkqhkiG9w0BAQEFAASC\n-----END PRIVATE KEY-----";
    assert_eq!(
        mask_text(&format!("key:\n{pem}\nafter")),
        ("key:\n***\nafter".to_owned(), 1)
    );
    let json = r#"{"private_key":"-----BEGIN RSA PRIVATE KEY-----\nMIIEvQIBADANBgkqhkiG9w0B\n-----END RSA PRIVATE KEY-----\n","id":1}"#;
    assert_eq!(mask_text(json).0, r#"{"private_key":"***","id":1}"#);
    let cut = "x -----BEGIN EC PRIVATE KEY-----\nMHcCAQEEIBkg\n[truncated]";
    assert_eq!(mask_text(cut).0, "x ***");
    let fields =
        r#"{"privateKey": "MIIEvQIBADANBgkqhkiG9w0B\"x", "client_private_key":"abc","name":"n"}"#;
    assert_eq!(
        mask_text(fields),
        (
            r#"{"privateKey": "***", "client_private_key":"***","name":"n"}"#.to_owned(),
            2
        )
    );
}

// ---- one masked read path: plugin auth and secret shapes in any body ----

/// A GitHub token shape, built so the source holds none.
fn github_token() -> String {
    format!("ghp_{}", "A1b2".repeat(9))
}

fn text(text: String) -> Body {
    Body::Raw {
        lang: RawLang::Text,
        text,
        extra: Extra::new(),
    }
}

/// `POST {{base}}/echo` with the text body `body`, saved under folder `Auth`.
async fn text_echo(w: &Open, body: String) -> Id {
    let body = text(body);
    let edits = vec![
        RequestEdit::Method("POST".into()),
        RequestEdit::Url("{{base}}/echo".into()),
        RequestEdit::Body(body),
    ];
    add(
        &w.m.engine,
        ParentRef::Folder(w.ws.auth),
        "Text Echo",
        edits,
    )
    .await
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_a_request_masked_hides_the_typed_plugin_auth_fields() {
    let s = EchoServer::start().await;
    let w = open(&s.url(), 9).await;
    let fields = [
        ("secret", "plugin-lit-secret-1"),
        ("ref", "{{token}}"),
        ("blank", ""),
    ];
    let plugin = PluginAuth {
        plugin: "acme".into(),
        auth_type: "sign".into(),
        fields: (fields.iter())
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect(),
        extra: Extra::new(),
    };
    let id = add(
        &w.m.engine,
        ParentRef::Folder(w.ws.auth),
        "Plugin",
        vec![RequestEdit::Auth(Auth::Plugin(plugin))],
    )
    .await;
    let masked = w.m.engine.request_masked(id).await.unwrap();
    let Auth::Plugin(got) = &masked.request.auth else {
        panic!("auth {:?}", masked.request.auth);
    };
    assert_eq!(got.fields["secret"], "***");
    assert_eq!(got.fields["ref"], "{{token}}");
    assert_eq!(got.fields["blank"], "");
    let json = serde_json::to_string(&masked).unwrap();
    assert!(!json.contains("plugin-lit-secret-1"), "{json}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_a_send_json_masked_masks_a_secret_shape_under_no_sensitive_key() {
    let s = EchoServer::start().await;
    let w = open(&s.url(), 9).await;
    let token = github_token();
    let id = text_echo(&w, format!("hello {token} bye")).await;
    let sent =
        w.m.engine
            .send_json_masked(id, SendContext::default(), CancellationToken::new(), CAP)
            .await
            .unwrap();
    assert_eq!(sent.status, 200);
    let body = sent.body.as_deref().unwrap();
    assert!(!body.contains("ghp_"), "{body}");
    assert!(body.contains("hello *** bye"), "{body}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_a_send_json_masked_masks_a_secret_shape_across_the_cut() {
    let s = EchoServer::start().await;
    let w = open(&s.url(), 9).await;
    let e = &w.m.engine;
    let token = github_token();
    let len = 40_000;
    let padded = |head: usize| {
        format!(
            "{}{token}{}",
            " ".repeat(head),
            " ".repeat(len - head - token.len())
        )
    };
    let id = text_echo(&w, padded(0)).await;
    let reflected_at = |plain: serde_json::Value| {
        let text = plain["response"]["body"]["text"]
            .as_str()
            .unwrap()
            .to_owned();
        text.find(&token).unwrap()
    };
    let plain = e
        .send_json(id, SendContext::default(), CancellationToken::new())
        .await
        .unwrap();
    // The token starts 10 bytes before the cut.
    let head = CAP - 10 - reflected_at(plain);
    e.edit_request(id, RequestEdit::Body(text(padded(head))))
        .await
        .unwrap();
    e.save_request(id).await.unwrap();
    let plain = e
        .send_json(id, SendContext::default(), CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(reflected_at(plain), CAP - 10);
    let sent = e
        .send_json_masked(id, SendContext::default(), CancellationToken::new(), CAP)
        .await
        .unwrap();
    assert!(sent.truncated);
    let body = sent.body.as_deref().unwrap();
    assert!(body.len() <= CAP);
    assert!(!body.contains("ghp_"), "{}", &body[body.len() - 40..]);
    assert_eq!(&body[CAP - 10..CAP - 7], "***");
}
