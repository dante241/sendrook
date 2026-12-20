//! AC-09: `history_open` makes an unsaved draft (template, parent folder, stored
//! response in the caller's viewer) and `history_view` only loads the stored response.

use sendrook_model::{Diagnostic, Id, Request, ResponseSource};

use crate::m4b::common::*;

/// `Keyed`: a typed `X-Api-Key` (masked in history), nothing else secret.
pub fn keyed() -> Request {
    let mut r = request("Keyed", "GET", "{{baseUrl}}/me");
    r.headers = vec![kv("X-Api-Key", "abc123secret")];
    r
}

/// `Dead`: an absolute URL on a closed port, so its entry is `failed`.
pub fn dead() -> Request {
    request("Dead", "GET", &format!("{}/x", dead_base()))
}

pub fn masked_fields(warnings: &[Diagnostic]) -> Vec<String> {
    warnings
        .iter()
        .filter(|d| d.code == "history.masked_fields")
        .map(|d| d.args.get("fields").cloned().unwrap_or_default())
        .collect()
}

#[tokio::test]
async fn ac09_a_open_makes_a_draft_without_files() {
    let srv = Server::fixture();
    let fx = Fx::open(&srv.base).await;
    fx.send(fx.ids.me).await;
    let entry = fx.entry_of(fx.ids.me).await;
    let before = files(fx.root());
    let view_id = Id::new().to_string();
    let opened = fx.engine.history_open(&view_id, entry.id).await.unwrap();
    let draft = &opened.draft.request;
    assert_ne!(draft.id, fx.ids.me);
    assert_eq!(draft.name, "Me");
    let auth = draft
        .headers
        .iter()
        .find(|h| h.key == "Authorization")
        .unwrap();
    assert_eq!(auth.value, "Bearer {{token}}");
    assert_eq!(files(fx.root()), before, "files written in the workspace");
}

#[tokio::test]
async fn ac09_b_parent_is_the_folder_and_view_is_the_stored_response() {
    let srv = Server::fixture();
    let fx = Fx::open(&srv.base).await;
    fx.send(fx.ids.me).await;
    let entry = fx.entry_of(fx.ids.me).await;
    let opened = fx
        .engine
        .history_open(&Id::new().to_string(), entry.id)
        .await
        .unwrap();
    assert_eq!(opened.parent_id, Some(fx.ids.auth));
    let view = opened.view.expect("stored response");
    assert_eq!(view.status, 200);
    assert_eq!(
        view.source,
        ResponseSource::History {
            history_id: entry.id,
            truncated: false
        }
    );
}

#[tokio::test]
async fn ac09_c_sending_the_draft_records_it() {
    let srv = Server::fixture();
    let fx = Fx::open(&srv.base).await;
    fx.send(fx.ids.me).await;
    let entry = fx.entry_of(fx.ids.me).await;
    let opened = fx
        .engine
        .history_open(&Id::new().to_string(), entry.id)
        .await
        .unwrap();
    let draft = opened.draft.request.id;
    let (_, view) = fx.send(draft).await;
    assert_eq!(view.status, 200);
    let me = srv
        .hits()
        .into_iter()
        .rev()
        .find(|h| h.path() == "/me")
        .unwrap();
    assert_eq!(
        me.header("authorization").as_deref(),
        Some(format!("Bearer {TOKEN}").as_str()),
        "variables resolve through the parent"
    );
    let mine: Vec<_> = fx
        .all()
        .await
        .into_iter()
        .filter(|e| e.request_id == draft)
        .collect();
    assert_eq!(mine.len(), 1);
}

#[tokio::test]
async fn ac09_c_draft_resolves_response_refs_in_its_collection() {
    let srv = Server::fixture();
    let mut chained = request("Chained", "GET", "{{baseUrl}}/chained");
    let bearer = r#"Bearer {{response("Login", "expired:0").body.access_token}}"#;
    chained.headers = vec![kv("Authorization", bearer)];
    let id = chained.id;
    let fx = Fx::open_extra(&srv.base, vec![chained]).await;
    fx.send(id).await;
    let entry = fx.entry_of(id).await;
    let viewer = Id::new().to_string();
    let opened = fx.engine.history_open(&viewer, entry.id).await.unwrap();
    let draft = opened.draft.request.id;
    let before = srv.hits().len();
    let sent = fx.send_tab(&Id::new().to_string(), draft).await;
    assert!(
        sent.is_ok(),
        "draft send failed: {:?}",
        sent.err().map(|e| e.code())
    );
    let hits = srv.hits().split_off(before);
    let paths: Vec<&str> = hits.iter().map(|h| h.path()).collect();
    assert_eq!(paths, ["/auth/login", "/chained"], "Login is sent first");
    let auth = hits[1].header("authorization");
    assert_eq!(auth.as_deref(), Some(format!("Bearer {ACCESS}").as_str()));
}

#[tokio::test]
async fn ac09_d_masked_template_warns() {
    let srv = Server::fixture();
    let k = keyed();
    let id = k.id;
    let fx = Fx::open_extra(&srv.base, vec![k]).await;
    fx.send(id).await;
    let entry = fx.entry_of(id).await;
    let opened = fx
        .engine
        .history_open(&Id::new().to_string(), entry.id)
        .await
        .unwrap();
    let fields = masked_fields(&opened.warnings);
    assert_eq!(fields.len(), 1, "{:?}", opened.warnings);
    assert!(fields[0].contains("headers.X-Api-Key"), "{}", fields[0]);
    assert!(!fields[0].contains("auth"), "{}", fields[0]);
}

#[tokio::test]
async fn ac09_e_deleted_request_opens_without_parent() {
    let srv = Server::fixture();
    let fx = Fx::open(&srv.base).await;
    fx.send(fx.ids.me).await;
    let entry = fx.entry_of(fx.ids.me).await;
    fx.engine.delete_items(&[fx.ids.me]).await.unwrap();
    let opened = fx
        .engine
        .history_open(&Id::new().to_string(), entry.id)
        .await
        .unwrap();
    assert_eq!(opened.parent_id, None);
    assert_eq!(opened.draft.request.name, "Me");
}

#[tokio::test]
async fn ac09_f_failed_entry_opens_without_view() {
    let srv = Server::fixture();
    let d = dead();
    let id = d.id;
    let fx = Fx::open_extra(&srv.base, vec![d]).await;
    assert!(fx.send_tab(&Id::new().to_string(), id).await.is_err());
    let entry = fx.entry_of(id).await;
    let opened = fx
        .engine
        .history_open(&Id::new().to_string(), entry.id)
        .await
        .unwrap();
    assert!(opened.view.is_none());
    assert_eq!(opened.draft.request.name, "Dead");
}

#[tokio::test]
async fn ac09_g_discarded_draft_is_gone() {
    let srv = Server::fixture();
    let fx = Fx::open(&srv.base).await;
    fx.send(fx.ids.me).await;
    let entry = fx.entry_of(fx.ids.me).await;
    let opened = fx
        .engine
        .history_open(&Id::new().to_string(), entry.id)
        .await
        .unwrap();
    let draft = opened.draft.request.id;
    fx.engine.request(draft).await.unwrap();
    // Discarding an unsaved draft drops it; the returned draft is not asserted.
    let _ = fx.engine.discard_draft(draft).await;
    let missing = err_code(fx.engine.request(Id::new()).await);
    assert_eq!(err_code(fx.engine.request(draft).await), missing);
}

#[tokio::test]
async fn ac09_h_view_loads_the_stored_response_only() {
    let srv = Server::fixture();
    let d = dead();
    let dead_id = d.id;
    let fx = Fx::open_extra(&srv.base, vec![d]).await;
    fx.send(fx.ids.login).await;
    assert!(fx.send_tab(&Id::new().to_string(), dead_id).await.is_err());
    let login = fx.entry_of(fx.ids.login).await;
    let failed = fx.entry_of(dead_id).await;
    let dirty = fx.engine.dirty_requests().await;

    let view_id = Id::new().to_string();
    let view = fx
        .engine
        .history_view(&view_id, login.id)
        .await
        .unwrap()
        .expect("stored response");
    assert_eq!(
        view.source,
        ResponseSource::History {
            history_id: login.id,
            truncated: false
        }
    );
    assert!(
        view_text(&fx.engine, &view_id)
            .await
            .contains("access_token")
    );
    assert_eq!(fx.engine.dirty_requests().await, dirty, "a draft was made");

    let none = fx
        .engine
        .history_view(&Id::new().to_string(), failed.id)
        .await
        .unwrap();
    assert!(none.is_none());
    assert_eq!(
        err_code(
            fx.engine
                .history_view(&Id::new().to_string(), Id::new())
                .await
        ),
        "history.not_found"
    );
}

#[tokio::test]
async fn ac09_i_open_installs_into_the_given_viewer() {
    let srv = Server::fixture();
    let fx = Fx::open(&srv.base).await;
    fx.send(fx.ids.login).await;
    let entry = fx.entry_of(fx.ids.login).await;
    let view_id = Id::new().to_string();
    fx.engine.history_open(&view_id, entry.id).await.unwrap();
    assert!(
        view_text(&fx.engine, &view_id)
            .await
            .contains("access_token")
    );
    fx.engine.close_response(&view_id);
    assert!(
        fx.engine
            .response_text(&view_id, sendrook_model::TextMode::Raw, 0, 10)
            .await
            .is_err(),
        "viewer still held after close"
    );
}
