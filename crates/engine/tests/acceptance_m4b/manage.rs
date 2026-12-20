//! AC-08: `history_get` / `history_delete` / `history_clear`, workspace stats,
//! `HistoryChanged` revisions, and a database too new to use (history off, sends work).

use std::fs;

use sendrook_engine::WorkspaceRegistry;
use sendrook_model::{ConsoleFilter, HistoryClearScope, Id};

use crate::m4b::common::*;

fn uniq() -> sendrook_model::Request {
    request("Uniq", "GET", "{{baseUrl}}/zqxuniqpath")
}

#[tokio::test]
async fn ac08_a_get_returns_the_full_entry() {
    let srv = Server::fixture();
    let fx = Fx::open(&srv.base).await;
    fx.send(fx.ids.me).await;
    let e = fx.full(fx.ids.me).await;
    assert_eq!(e.request.id, fx.ids.me);
    assert_eq!(e.request.name, "Me");
    let sent = e.sent.expect("sent request");
    assert_eq!(sent.method, "GET");
    assert!(sent.url.ends_with("/me"), "{}", sent.url);
    assert!(matches!(e.request_body, sendrook_model::HistoryBody::None));
    assert_eq!(e.response.expect("stored response").status, 200);
}

#[tokio::test]
async fn ac08_b_unknown_id_is_not_found() {
    let srv = Server::fixture();
    let fx = Fx::open(&srv.base).await;
    assert_eq!(
        err_code(fx.engine.history_get(Id::new()).await),
        "history.not_found"
    );
}

#[tokio::test]
async fn ac08_c_delete_removes_entry_and_its_text() {
    let srv = Server::fixture();
    let u = uniq();
    let id = u.id;
    let fx = Fx::open_extra(&srv.base, vec![u]).await;
    fx.send(id).await;
    fx.send(fx.ids.me).await;
    let a = fx.entry_of(id).await.id;
    assert_eq!(list_all(&fx.engine, Some("zqxuniqpath")).await.len(), 1);
    assert_eq!(fx.engine.history_delete(vec![a]).await.unwrap(), 1);
    assert_eq!(
        err_code(fx.engine.history_get(a).await),
        "history.not_found"
    );
    assert!(list_all(&fx.engine, Some("zqxuniqpath")).await.is_empty());
    assert_eq!(fx.all().await.len(), 1);
}

#[tokio::test]
async fn ac08_d_delete_unknown_id_is_zero() {
    let srv = Server::fixture();
    let fx = Fx::open(&srv.base).await;
    fx.send(fx.ids.me).await;
    fx.idle().await;
    assert_eq!(fx.engine.history_delete(vec![Id::new()]).await.unwrap(), 0);
    assert_eq!(fx.all().await.len(), 1);
}

#[tokio::test]
async fn ac08_e_clear_workspace_then_all() {
    let srv = Server::fixture();
    let fx = Fx::open(&srv.base).await;
    for id in [fx.ids.login, fx.ids.me, fx.ids.refresh] {
        fx.send_tab(&Id::new().to_string(), id).await.unwrap();
    }
    let (billing, invoices, _dir) = fx.billing(&srv.base).await;
    for _ in 0..2 {
        billing
            .send_for_tab(
                &Id::new().to_string(),
                invoices,
                sendrook_model::SendContext::default(),
                sendrook_engine::CancellationToken::new(),
            )
            .await
            .unwrap();
    }
    fx.idle().await;
    assert_eq!(
        fx.engine
            .history_clear(HistoryClearScope::Workspace)
            .await
            .unwrap(),
        3
    );
    assert!(fx.all().await.is_empty());
    assert_eq!(list_all(&billing, None).await.len(), 2);
    fx.engine
        .history_clear(HistoryClearScope::All)
        .await
        .unwrap();
    assert!(list_all(&billing, None).await.is_empty());
}

#[tokio::test]
async fn ac08_f_workspace_info_has_history_stats() {
    let srv = Server::fixture();
    let fx = Fx::open(&srv.base).await;
    for id in [fx.ids.login, fx.ids.me, fx.ids.refresh] {
        fx.send_tab(&Id::new().to_string(), id).await.unwrap();
    }
    fx.idle().await;
    let registry = WorkspaceRegistry::new(fx.engine.shared().clone());
    let info = registry.info(fx.root()).await.unwrap();
    let stats = info.history.expect("history stats");
    assert_eq!(stats.entries, 3);
    assert!(stats.bytes > 0);
}

#[tokio::test]
async fn ac08_g_every_change_raises_the_revision() {
    let srv = Server::fixture();
    let fx = Fx::open(&srv.base).await;
    let mut rx = fx.engine.shared().subscribe_history();
    let mut last = 0u64;
    let mut next = |rx: &mut tokio::sync::broadcast::Receiver<_>| {
        let ev: sendrook_model::HistoryChanged = rx.try_recv().expect("HistoryChanged");
        assert_eq!(ev.workspace_id, Some(fx.ids.workspace));
        assert!(ev.revision > last, "revision {} after {last}", ev.revision);
        last = ev.revision;
    };

    fx.send(fx.ids.me).await;
    fx.send(fx.ids.login).await;
    fx.idle().await;
    next(&mut rx);
    next(&mut rx);
    let me = fx.entry_of(fx.ids.me).await.id;
    fx.engine.history_delete(vec![me]).await.unwrap();
    next(&mut rx);
    fx.engine
        .history_clear(HistoryClearScope::Workspace)
        .await
        .unwrap();
    next(&mut rx);
}

#[tokio::test]
async fn ac08_h_too_new_database_turns_history_off() {
    let srv = Server::fixture();
    let data = tempfile::tempdir().unwrap();
    let db = data.path().join("history.sqlite");
    newer_db(&db, 99);
    let before = fs::read(&db).unwrap();
    let fx = Fx::open_in(cv_api(&srv.base, vec![]), data).await;

    let err = fx.engine.shared().history_error().expect("history is off");
    assert_eq!(err.code(), "history.too_new");
    assert_eq!(
        err_code(fx.engine.history_list(query(None)).await),
        "history.too_new"
    );
    assert_eq!(
        err_code(fx.engine.history_get(Id::new()).await),
        "history.too_new"
    );
    assert_eq!(
        err_code(
            fx.engine
                .history_view(&Id::new().to_string(), Id::new())
                .await
        ),
        "history.too_new"
    );

    let (_, view) = fx.send(fx.ids.me).await;
    assert_eq!(view.status, 200);
    fx.idle().await;
    for e in fx.engine.console_list(ConsoleFilter::default()).entries {
        let full = fx.engine.console_get(e.id).unwrap();
        let history: Vec<String> = codes(&full.warnings)
            .into_iter()
            .filter(|c| c.starts_with("history."))
            .collect();
        assert!(history.is_empty(), "{history:?}");
    }
    assert_eq!(fs::read(&db).unwrap(), before, "database changed");
}
