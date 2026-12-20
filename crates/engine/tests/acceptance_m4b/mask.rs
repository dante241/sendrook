//! AC-04: secrets and tokens never reach `history.sqlite*`; the stored request is the
//! template (`{{var}}` kept, typed credentials `***`), the wire copy and bodies are masked.

use sendrook_model::{Auth, Body, HistoryBody, Id, Request};

use crate::m4b::common::*;

/// `Literal`: typed `X-Api-Key: abc123secret` and a literal Bearer `tok-literal-999`.
fn literal() -> Request {
    let mut r = request("Literal", "GET", "{{baseUrl}}/me");
    r.headers = vec![kv("X-Api-Key", "abc123secret")];
    r.auth = bearer("tok-literal-999");
    r
}

/// `Plain`: no secret anywhere; the server answers `hello plain`.
fn plain() -> Request {
    request("Plain", "GET", "{{baseUrl}}/plain")
}

fn plain_route(hit: &Hit) -> Reply {
    match hit.path() {
        "/plain" => Reply::new(200, "hello plain").header("Content-Type", "text/plain"),
        _ => fixture_route(hit),
    }
}

async fn sent_all(fx: &Fx) {
    for id in [fx.ids.login, fx.ids.me, fx.ids.refresh] {
        let tab = Id::new().to_string();
        fx.send_tab(&tab, id).await.unwrap();
    }
    fx.idle().await;
}

fn squash(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

#[tokio::test]
async fn ac04_a_no_secret_bytes_in_history_files() {
    let srv = Server::fixture();
    let fx = Fx::open(&srv.base).await;
    sent_all(&fx).await;
    let wire: Vec<String> = srv
        .hits()
        .iter()
        .map(|h| format!("{h:?} {}", String::from_utf8_lossy(&h.body)))
        .collect();
    assert!(
        wire.iter().any(|h| h.contains(TOKEN)),
        "token went on the wire"
    );
    assert!(
        wire.iter().any(|h| h.contains(PASSWORD)),
        "password went on the wire"
    );
    assert_eq!(fx.all().await.len(), 3);
    for (name, bytes) in db_bytes(fx.data.path()) {
        for secret in [TOKEN, PASSWORD, ACCESS] {
            assert!(!contains(&bytes, secret.as_bytes()), "{secret} in {name}");
        }
    }
}

#[tokio::test]
async fn ac04_b_stored_request_is_the_template() {
    let srv = Server::fixture();
    let fx = Fx::open(&srv.base).await;
    sent_all(&fx).await;
    let me = fx.full(fx.ids.me).await;
    let auth = me
        .request
        .headers
        .iter()
        .find(|h| h.key == "Authorization")
        .expect("Authorization row");
    assert_eq!(auth.value, "Bearer {{token}}");
    let login = fx.full(fx.ids.login).await;
    match &login.request.body {
        Body::Raw { text, .. } => assert!(text.contains("{{password}}"), "{text}"),
        other => panic!("Login body {other:?}"),
    }
}

#[tokio::test]
async fn ac04_c_wire_copy_masks_header_and_query() {
    let srv = Server::fixture();
    let fx = Fx::open(&srv.base).await;
    sent_all(&fx).await;
    let me = fx.full(fx.ids.me).await;
    let sent = me.sent.expect("sent request of Me");
    let auth = sent
        .headers
        .iter()
        .find(|h| h.name.eq_ignore_ascii_case("authorization"))
        .expect("Authorization sent");
    assert_eq!(auth.value, "***");
    let refresh = fx.full(fx.ids.refresh).await;
    let url = refresh.sent.expect("sent request of Refresh token").url;
    assert!(url.contains("token=***"), "{url}");
    assert!(
        refresh.summary.url.contains("token=***"),
        "{}",
        refresh.summary.url
    );
}

#[tokio::test]
async fn ac04_d_response_body_token_masked_other_fields_kept() {
    let srv = Server::fixture();
    let fx = Fx::open(&srv.base).await;
    sent_all(&fx).await;
    let id = fx.entry_of(fx.ids.login).await.id;
    let view_id = Id::new().to_string();
    fx.engine.history_view(&view_id, id).await.unwrap().unwrap();
    let body = squash(&view_text(&fx.engine, &view_id).await);
    assert!(body.contains(r#""access_token":"***""#), "{body}");
    assert!(body.contains(r#""token_type":"Bearer""#), "{body}");
    assert!(!body.contains(ACCESS), "{body}");
}

#[tokio::test]
async fn ac04_e_typed_credentials_in_template_masked_vars_kept() {
    let srv = Server::fixture();
    let lit = literal();
    let id = lit.id;
    let fx = Fx::open_extra(&srv.base, vec![lit]).await;
    fx.send(id).await;
    let e = fx.full(id).await;
    assert_eq!(e.request.url, "{{baseUrl}}/me");
    let key = e
        .request
        .headers
        .iter()
        .find(|h| h.key == "X-Api-Key")
        .expect("X-Api-Key row");
    assert_eq!(key.value, "***");
    match &e.request.auth {
        Auth::Bearer(b) => assert_eq!(b.token, "***"),
        other => panic!("auth {other:?}"),
    }
    for (name, bytes) in db_bytes(fx.data.path()) {
        for secret in ["abc123secret", "tok-literal-999"] {
            assert!(!contains(&bytes, secret.as_bytes()), "{secret} in {name}");
        }
    }
}

#[tokio::test]
async fn ac04_f_redacted_flag_and_plain_body_verbatim() {
    let srv = Server::with(plain_route);
    let p = plain();
    let id = p.id;
    let fx = Fx::open_extra(&srv.base, vec![p]).await;
    fx.send(fx.ids.me).await;
    fx.send(id).await;
    assert!(fx.entry_of(fx.ids.me).await.redacted);
    let plain = fx.entry_of(id).await;
    assert!(!plain.redacted, "{plain:?}");
    let view_id = Id::new().to_string();
    fx.engine
        .history_view(&view_id, plain.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(view_text(&fx.engine, &view_id).await, "hello plain");
    let entry = fx.engine.history_get(plain.id).await.unwrap();
    assert!(
        matches!(entry.request_body, HistoryBody::None),
        "{:?}",
        entry.request_body
    );
}

#[tokio::test]
async fn ac04_g_secret_text_is_not_searchable() {
    let srv = Server::fixture();
    let fx = Fx::open(&srv.base).await;
    sent_all(&fx).await;
    for secret in [PASSWORD, TOKEN, ACCESS] {
        assert!(
            list_all(&fx.engine, Some(secret)).await.is_empty(),
            "{secret} found"
        );
    }
}
