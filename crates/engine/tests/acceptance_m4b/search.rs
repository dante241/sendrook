//! AC-07: `history_list` — workspace scope, newest first, substring search (≥ 3 chars
//! via the index, shorter on URL + name only), literal query text, paging, match preview,
//! header lines, only the first 64 KiB of a body indexed, limit clamping.

use std::collections::BTreeSet;
use std::sync::Arc;

use sendrook_engine::CancellationToken;
use sendrook_model::{HistoryQuery, HistorySummary, Id, SendContext};
use sendrook_storage::{History, HistoryStore};

use crate::m4b::common::*;

const KIB: usize = 1024;

fn route(hit: &Hit) -> Reply {
    match hit.path() {
        "/me" => Reply::json(200, r#"{"id":42}"#).header("X-Request-Id", "1"),
        "/echo" => Reply::new(200, "hello me").header("Content-Type", "text/plain"),
        "/far" => Reply::new(200, padded("zzfarmarker", 66 * KIB)),
        "/near" => Reply::new(200, padded("zznearmarker", 100)),
        _ => fixture_route(hit),
    }
}

/// 70 KiB of filler with `marker` at byte `at`.
fn padded(marker: &str, at: usize) -> Vec<u8> {
    let mut body = vec![b'.'; 70 * KIB];
    body[at..at + marker.len()].copy_from_slice(marker.as_bytes());
    body
}

struct Searched {
    _srv: Server,
    fx: Fx,
    echo: Id,
    _billing: (sendrook_engine::Engine, Id, tempfile::TempDir),
}

/// `cv-api`: Login, Me, Refresh token, Echo sent in that order; `billing`: Invoices.
async fn searched() -> Searched {
    let srv = Server::with(route);
    let echo = request("Echo", "POST", "{{baseUrl}}/echo");
    let echo_id = echo.id;
    let fx = Fx::open_extra(&srv.base, vec![echo]).await;
    for id in [fx.ids.login, fx.ids.me, fx.ids.refresh, echo_id] {
        let tab = Id::new().to_string();
        fx.send_tab(&tab, id).await.unwrap();
    }
    let billing = fx.billing(&srv.base).await;
    billing
        .0
        .send_for_tab(
            &Id::new().to_string(),
            billing.1,
            SendContext::default(),
            CancellationToken::new(),
        )
        .await
        .unwrap();
    fx.idle().await;
    Searched {
        _srv: srv,
        fx,
        echo: echo_id,
        _billing: billing,
    }
}

fn names(entries: &[HistorySummary]) -> Vec<&str> {
    entries.iter().map(|e| e.request_name.as_str()).collect()
}

fn squash(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

#[tokio::test]
async fn ac07_a_b_token_matches_login_and_refresh_any_case() {
    let s = searched().await;
    let lower = list_all(&s.fx.engine, Some("token")).await;
    assert_eq!(names(&lower), ["Refresh token", "Login"]);
    assert!(lower.iter().all(|e| e.workspace_id == s.fx.ids.workspace));
    let upper = list_all(&s.fx.engine, Some("TOKEN")).await;
    assert_eq!(
        upper.iter().map(|e| e.id).collect::<Vec<_>>(),
        lower.iter().map(|e| e.id).collect::<Vec<_>>()
    );
}

#[tokio::test]
async fn ac07_c_two_chars_match_url_and_name_only() {
    let s = searched().await;
    let hits = list_all(&s.fx.engine, Some("me")).await;
    assert_eq!(names(&hits), ["Me"], "Echo answers `hello me`");
    assert!(hits.iter().all(|e| e.request_id != s.echo));
}

#[tokio::test]
async fn ac07_d_empty_text_lists_the_workspace_newest_first() {
    let s = searched().await;
    let all = list_all(&s.fx.engine, None).await;
    assert_eq!(names(&all), ["Echo", "Refresh token", "Me", "Login"]);
    assert_eq!(names(&list_all(&s.fx.engine, Some("")).await), names(&all));
}

#[tokio::test]
async fn ac07_e_secret_value_not_searchable() {
    let s = searched().await;
    assert!(list_all(&s.fx.engine, Some(TOKEN)).await.is_empty());
}

#[tokio::test]
async fn ac07_f_query_syntax_is_literal_text() {
    let s = searched().await;
    let page =
        s.fx.engine
            .history_list(query(Some("\"a\" OR b*")))
            .await
            .expect("query syntax is not an error");
    assert!(page.entries.is_empty());
}

async fn paged(n: usize) -> (Server, Fx, Vec<Id>) {
    let srv = Server::fixture();
    let h = Arc::new(History::memory().unwrap());
    let fx = Fx::open_store(&srv.base, h.clone() as Arc<dyn HistoryStore>).await;
    let ids = seed(&h, fx.ids.workspace, n, now_ms());
    (srv, fx, ids)
}

#[tokio::test]
async fn ac07_g_pages_of_50_with_cursor() {
    let (_srv, fx, ids) = paged(120).await;
    let page = |before| HistoryQuery {
        text: None,
        request_id: None,
        before,
        limit: 50,
    };
    let p1 = fx.engine.history_list(page(None)).await.unwrap();
    assert_eq!(p1.entries.len(), 50);
    let p2 = fx.engine.history_list(page(p1.next)).await.unwrap();
    assert_eq!(p2.entries.len(), 50);
    let p3 = fx.engine.history_list(page(p2.next)).await.unwrap();
    assert_eq!(p3.entries.len(), 20);
    assert!(p3.next.is_none());
    let seen: Vec<Id> = [p1.entries, p2.entries, p3.entries]
        .into_iter()
        .flatten()
        .map(|e| e.id)
        .collect();
    assert_eq!(
        seen.iter().collect::<BTreeSet<_>>().len(),
        120,
        "duplicates"
    );
    let newest_first: Vec<Id> = ids.into_iter().rev().collect();
    assert_eq!(seen, newest_first);
}

#[tokio::test]
async fn ac07_h_preview_is_the_matching_line_or_the_url_path() {
    let s = searched().await;
    let hit = list_all(&s.fx.engine, Some("token")).await;
    let login = hit.iter().find(|e| e.request_name == "Login").unwrap();
    assert!(
        squash(&login.preview).contains(r#""access_token":"***""#),
        "{}",
        login.preview
    );
    let all = list_all(&s.fx.engine, None).await;
    let login = all.iter().find(|e| e.request_name == "Login").unwrap();
    assert_eq!(login.preview, "/auth/login");
}

#[tokio::test]
async fn ac07_i_header_line_match() {
    let s = searched().await;
    let hit = list_all(&s.fx.engine, Some("x-request-id")).await;
    assert_eq!(names(&hit), ["Me"]);
    assert_eq!(hit[0].preview.to_ascii_lowercase(), "x-request-id: 1");
}

#[tokio::test]
async fn ac07_j_only_the_first_64_kib_of_a_body_is_indexed() {
    let srv = Server::with(route);
    let far = request("Far", "GET", "{{baseUrl}}/far");
    let near = request("Near", "GET", "{{baseUrl}}/near");
    let ids = (far.id, near.id);
    let fx = Fx::open_extra(&srv.base, vec![far, near]).await;
    fx.send(ids.0).await;
    fx.send(ids.1).await;
    fx.idle().await;
    assert!(list_all(&fx.engine, Some("zzfarmarker")).await.is_empty());
    let near = list_all(&fx.engine, Some("zznearmarker")).await;
    assert_eq!(near.len(), 1);
    assert_eq!(near[0].request_id, ids.1);
}

#[tokio::test]
async fn ac07_k_limit_is_clamped() {
    let (_srv, fx, _) = paged(250).await;
    let with = |limit| HistoryQuery {
        text: None,
        request_id: None,
        before: None,
        limit,
    };
    let zero = fx.engine.history_list(with(0)).await.unwrap();
    assert_eq!(zero.entries.len(), 50);
    let big = fx.engine.history_list(with(300)).await.unwrap();
    assert_eq!(big.entries.len(), 200);
}
