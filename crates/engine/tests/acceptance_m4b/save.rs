//! AC-10: `history_save` writes a new request from an entry; `request_save_as` turns an
//! unsaved draft into a saved request; masked values are kept as `***` with a warning.

use std::fs;

use sendrook_model::Id;

use crate::m4b::common::*;
use crate::m4b::open::{keyed, masked_fields};

#[tokio::test]
async fn ac10_a_save_entry_as_a_new_request_under_auth() {
    let srv = Server::fixture();
    let fx = Fx::open(&srv.base).await;
    fx.send(fx.ids.me).await;
    let entry = fx.entry_of(fx.ids.me).await;
    let saved = fx
        .engine
        .history_save(entry.id, fx.ids.auth, Some("Me copy".into()))
        .await
        .unwrap();
    assert_ne!(saved.request_id, fx.ids.me);
    let draft = fx.engine.request(saved.request_id).await.unwrap();
    assert_eq!(draft.request.name, "Me copy");
    let file = fx.engine.item_file(saved.request_id).unwrap();
    let me_file = fx.engine.item_file(fx.ids.me).unwrap();
    assert_eq!(file.parent(), me_file.parent(), "not under Auth");
    let yaml = fs::read_to_string(&file).unwrap();
    assert!(yaml.contains("Bearer {{token}}"), "{yaml}");
}

#[tokio::test]
async fn ac10_b_save_as_keeps_the_draft_id() {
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
    let saved = fx
        .engine
        .request_save_as(draft, fx.ids.auth, None)
        .await
        .unwrap();
    assert_eq!(saved.request_id, draft);
    let now = fx.engine.request(draft).await.unwrap();
    assert_eq!(now.request.name, opened.draft.request.name);
    assert!(!now.dirty);
    assert!(!fx.engine.dirty_requests().await.contains(&draft));
    assert!(fx.engine.item_file(draft).unwrap().is_file());
}

#[tokio::test]
async fn ac10_c_masked_value_saved_verbatim_with_warning() {
    let srv = Server::fixture();
    let k = keyed();
    let id = k.id;
    let fx = Fx::open_extra(&srv.base, vec![k]).await;
    fx.send(id).await;
    let original = fx.engine.item_file(id).unwrap();
    let before = fs::read(&original).unwrap();
    let entry = fx.entry_of(id).await;
    let saved = fx
        .engine
        .history_save(entry.id, fx.ids.auth, Some("Keyed copy".into()))
        .await
        .unwrap();
    let fields = masked_fields(&saved.warnings);
    assert_eq!(fields.len(), 1, "{:?}", saved.warnings);
    assert!(fields[0].contains("headers.X-Api-Key"));
    let yaml = fs::read_to_string(fx.engine.item_file(saved.request_id).unwrap()).unwrap();
    assert!(yaml.contains("***"), "{yaml}");
    assert!(!yaml.contains("abc123secret"), "{yaml}");
    assert_eq!(fs::read(&original).unwrap(), before, "original changed");
}

#[tokio::test]
async fn ac10_d_unknown_parent_is_refused() {
    let srv = Server::fixture();
    let fx = Fx::open(&srv.base).await;
    fx.send(fx.ids.me).await;
    let entry = fx.entry_of(fx.ids.me).await;
    let before = files(fx.root());
    let parent = Id::new();
    let err = match fx
        .engine
        .history_save(entry.id, parent, Some("Lost".into()))
        .await
    {
        Ok(_) => panic!("saved under an unknown parent"),
        Err(e) => e,
    };
    assert_eq!(err.code(), "history.parent_missing");
    assert_eq!(files(fx.root()).len(), before.len());
}

#[tokio::test]
async fn ac10_e_same_name_adds_a_second_request() {
    let srv = Server::fixture();
    let fx = Fx::open(&srv.base).await;
    fx.send(fx.ids.me).await;
    let me_file = fx.engine.item_file(fx.ids.me).unwrap();
    let before = fs::read(&me_file).unwrap();
    let entry = fx.entry_of(fx.ids.me).await;
    let saved = fx
        .engine
        .history_save(entry.id, fx.ids.auth, Some("Me".into()))
        .await
        .unwrap();
    assert_ne!(saved.request_id, fx.ids.me);
    let file = fx.engine.item_file(saved.request_id).unwrap();
    assert_ne!(file, me_file);
    assert_eq!(file.parent(), me_file.parent());
    assert_eq!(
        fx.engine
            .request(saved.request_id)
            .await
            .unwrap()
            .request
            .name,
        "Me"
    );
    assert_eq!(fs::read(&me_file).unwrap(), before, "old Me changed");
}
