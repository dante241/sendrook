//! AC-11: per-request history and comparing stored responses (`response_diff` with a
//! `History` reference, body or header part).

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use sendrook_model::{
    DiffKind, DiffPart, DiffRow, HistoryQuery, Id, Request, ResponseRef, TransformView,
};

use crate::m4b::common::*;

/// `/login`: pretty JSON whose `expires_in` is 900 on the first call, 3600 after.
/// `/same`: one fixed body, `X-Request-Id` = call number (1, 2, …).
/// `/fixed`: one fixed body and fixed headers.
fn route(calls: Arc<AtomicUsize>) -> impl Fn(&Hit) -> Reply + Send + Sync + 'static {
    move |hit: &Hit| match hit.path() {
        "/login" => {
            let n = calls.fetch_add(1, Ordering::SeqCst);
            let expires = if n == 0 { 900 } else { 3600 };
            Reply::json(
                200,
                &format!(
                    "{{\n  \"token_type\": \"Bearer\",\n  \"expires_in\": {expires},\n  \"scope\": \"read\"\n}}"
                ),
            )
        }
        "/same" => {
            let n = calls.fetch_add(1, Ordering::SeqCst) + 1;
            Reply::json(200, "{\n  \"ok\": true\n}").header("X-Request-Id", &n.to_string())
        }
        "/fixed" => Reply::json(200, "{\n  \"ok\": true\n}").header("X-Request-Id", "7"),
        _ => fixture_route(hit),
    }
}

struct Cmp {
    _srv: Server,
    fx: Fx,
    login: Id,
    same: Id,
    fixed: Id,
}

async fn cmp() -> Cmp {
    let srv = Server::with(route(Arc::new(AtomicUsize::new(0))));
    let reqs: Vec<Request> = ["login", "same", "fixed"]
        .iter()
        .map(|p| request(&format!("Cmp {p}"), "GET", &format!("{{{{baseUrl}}}}/{p}")))
        .collect();
    let ids = (reqs[0].id, reqs[1].id, reqs[2].id);
    let fx = Fx::open_extra(&srv.base, reqs).await;
    Cmp {
        _srv: srv,
        fx,
        login: ids.0,
        same: ids.1,
        fixed: ids.2,
    }
}

impl Cmp {
    /// Sends `id` twice; returns (first entry, second entry).
    async fn twice(&self, id: Id) -> (Id, Id) {
        self.fx.send(id).await;
        self.fx.send(id).await;
        self.fx.idle().await;
        let page = self
            .fx
            .engine
            .history_list(HistoryQuery {
                text: None,
                request_id: Some(id),
                before: None,
                limit: 2,
            })
            .await
            .unwrap();
        (page.entries[1].id, page.entries[0].id)
    }

    async fn diff(
        &self,
        current: ResponseRef,
        baseline: ResponseRef,
        part: DiffPart,
    ) -> TransformView {
        self.fx
            .engine
            .response_diff(Id::new(), current, baseline, part)
            .await
            .unwrap()
            .expect("diff finished")
    }

    async fn rows(&self, view: &TransformView) -> Vec<DiffRow> {
        self.fx
            .engine
            .response_diff_page(view.id, 0, 10_000)
            .await
            .unwrap()
            .rows
    }
}

fn changed(rows: &[DiffRow], kind: DiffKind) -> Vec<String> {
    rows.iter()
        .filter(|r| r.kind == kind)
        .map(|r| r.text.trim().trim_end_matches(',').to_string())
        .collect()
}

#[tokio::test]
async fn ac11_a_request_history_keeps_the_10_newest() {
    let c = cmp().await;
    for _ in 0..12 {
        c.fx.send(c.fx.ids.login).await;
    }
    c.fx.send(c.fx.ids.me).await;
    c.fx.idle().await;
    let page =
        c.fx.engine
            .history_list(HistoryQuery {
                text: None,
                request_id: Some(c.fx.ids.login),
                before: None,
                limit: 10,
            })
            .await
            .unwrap();
    assert_eq!(page.entries.len(), 10);
    assert!(page.entries.iter().all(|e| e.request_id == c.fx.ids.login));
    let newest: Vec<Id> = list_all(&c.fx.engine, None)
        .await
        .into_iter()
        .filter(|e| e.request_id == c.fx.ids.login)
        .take(10)
        .map(|e| e.id)
        .collect();
    assert_eq!(
        page.entries.iter().map(|e| e.id).collect::<Vec<_>>(),
        newest
    );
}

#[tokio::test]
async fn ac11_b_body_diff_of_two_entries() {
    let c = cmp().await;
    let (b, a) = c.twice(c.login).await;
    let view = c
        .diff(
            ResponseRef::History { id: a },
            ResponseRef::History { id: b },
            DiffPart::Body,
        )
        .await;
    let rows = c.rows(&view).await;
    assert_eq!(changed(&rows, DiffKind::Delete), [r#""expires_in": 900"#]);
    assert_eq!(changed(&rows, DiffKind::Insert), [r#""expires_in": 3600"#]);
}

#[tokio::test]
async fn ac11_c_header_diff_counts_changed_headers() {
    let c = cmp().await;
    let (b, a) = c.twice(c.same).await;
    let view = c
        .diff(
            ResponseRef::History { id: a },
            ResponseRef::History { id: b },
            DiffPart::Headers,
        )
        .await;
    assert_eq!(view.changed_headers, Some(1));
    let rows = c.rows(&view).await;
    let del = changed(&rows, DiffKind::Delete);
    let ins = changed(&rows, DiffKind::Insert);
    assert_eq!(del.len(), 1, "{rows:?}");
    assert_eq!(ins.len(), 1, "{rows:?}");
    assert_eq!(del[0].to_ascii_lowercase(), "x-request-id: 1");
    assert_eq!(ins[0].to_ascii_lowercase(), "x-request-id: 2");
}

#[tokio::test]
async fn ac11_d_identical_responses_have_no_changes() {
    let c = cmp().await;
    let (b, a) = c.twice(c.fixed).await;
    for part in [DiffPart::Body, DiffPart::Headers] {
        let headers = matches!(part, DiffPart::Headers);
        let view = c
            .diff(
                ResponseRef::History { id: a },
                ResponseRef::History { id: b },
                part,
            )
            .await;
        let rows = c.rows(&view).await;
        assert!(changed(&rows, DiffKind::Insert).is_empty(), "{rows:?}");
        assert!(changed(&rows, DiffKind::Delete).is_empty(), "{rows:?}");
        if headers {
            assert_eq!(view.changed_headers, Some(0));
        }
    }
}

#[tokio::test]
async fn ac11_e_deleted_entry_is_missing() {
    let c = cmp().await;
    let (b, a) = c.twice(c.fixed).await;
    c.fx.engine.history_delete(vec![b]).await.unwrap();
    let r =
        c.fx.engine
            .response_diff(
                Id::new(),
                ResponseRef::History { id: a },
                ResponseRef::History { id: b },
                DiffPart::Body,
            )
            .await;
    assert_eq!(err_code(r), "response.history_missing");
}

#[tokio::test]
async fn ac11_f_tab_snapshot_against_history() {
    let c = cmp().await;
    c.fx.send(c.login).await;
    let first = c.fx.entry_of(c.login).await.id;
    let (_, view) = c.fx.send(c.login).await;
    let diff = c
        .diff(
            ResponseRef::Snapshot {
                id: view.snapshot_id,
            },
            ResponseRef::History { id: first },
            DiffPart::Body,
        )
        .await;
    let rows = c.rows(&diff).await;
    assert_eq!(changed(&rows, DiffKind::Insert), [r#""expires_in": 3600"#]);
}
