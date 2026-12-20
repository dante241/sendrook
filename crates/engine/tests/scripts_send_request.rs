//! `pm.sendRequest` through the engine's send path.
//!
//! Clause map:
//! - AC-12.a: `Fetcher` → server gets `POST /login` (object `{url, method: "POST"}`), `GET /me`
//!   (URL string = GET), then `GET /plain` with `x-tok: tk-1`; logs `true 200` then `me ann`;
//!   the callback `res` has `status`, `headers.get`, `text()`, `json()`, `responseTime`
//! - AC-12.b: cookie `sid=s1` from `/login` goes to the jar (next send carries `Cookie: sid=s1`)
//! - AC-12.c: a `pm.sendRequest` request has its own console entry, no history entry, runs no script
//!   (not even the scripts of a saved request at the same URL)
//! - AC-12.e: unreachable URL → `callback(err, null)` with `err.code = "http.connect_refused"`
//! - AC-12.f: cancelling the parent send during `pm.sendRequest` stops both → `Cancelled`

use crate::scripts_vars_support;

use std::time::{Duration, Instant};

use scripts_vars_support::*;
use sendrook_engine::{CancellationToken, ExecutionResult};
use sendrook_model::{HistoryQuery, SendContext};

#[tokio::test]
async fn ac12_a_fetcher_sends_object_and_string_forms_first() {
    let t = trusted().await;
    let d = t.ok(t.ids.fetcher).await;
    let calls: Vec<(String, String)> = t
        .server
        .hits()
        .iter()
        .map(|h| (h.method.clone(), h.path().to_string()))
        .collect();
    let expected = [("POST", "/login"), ("GET", "/me"), ("GET", "/plain")]
        .map(|(m, p)| (m.to_string(), p.to_string()));
    assert_eq!(calls, expected);
    assert_eq!(t.server.last().header("x-tok").as_deref(), Some("tk-1"));
    assert_eq!(log_texts(&d.script_logs), ["true 200", "me ann"]);
}

#[tokio::test]
async fn ac12_a_callback_response_has_status_headers_body_and_time() {
    let r = plain(
        "Reads me",
        pre(concat!(
            r#"pm.sendRequest(pm.environment.get("baseUrl") + "/me", (err, res) => "#,
            r#"console.log(res.status, res.headers.get("Content-Type"), res.text(), "#,
            r#"res.json().me, res.responseTime >= 0));"#,
        )),
    );
    let id = r.id;
    let t = trusted_lab(vec![r]).await;
    let d = t.ok(id).await;
    assert_eq!(
        log_texts(&d.script_logs),
        [r#"OK application/json {"me":"ann"} ann true"#]
    );
}

#[tokio::test]
async fn ac12_b_cookie_from_a_script_request_lands_in_the_jar() {
    let t = trusted().await;
    t.ok(t.ids.fetcher).await;
    t.ok(t.ids.ping).await;
    let cookie = t.server.last().header("cookie").unwrap_or_default();
    assert!(cookie.contains("sid=s1"), "{cookie:?}");
}

#[tokio::test]
async fn ac12_c_script_requests_get_console_entries_but_no_history_or_scripts() {
    let t = trusted().await;
    let d = view(&t, t.ids.fetcher).await;
    t.engine.history_idle().await;
    let entries = console(&t.engine);
    for path in ["/login", "/me"] {
        let count = entries.iter().filter(|e| e.url.ends_with(path)).count();
        assert_eq!(count, 1, "console entries for {path}: {entries:?}");
    }
    let query = HistoryQuery {
        text: None,
        request_id: None,
        before: None,
        limit: 0,
    };
    let page = t.engine.history_list(query).await.unwrap();
    assert_eq!(page.entries.len(), 1, "{:?}", page.entries);
    assert_eq!(page.entries[0].request_id, t.ids.fetcher);
    // Only the parent ran the collection's post-response script.
    assert_eq!(verdicts(&d.tests), pass(&["collection ok"]));
}

#[tokio::test]
async fn ac12_c_a_saved_request_hit_by_send_request_runs_none_of_its_scripts() {
    let target = scripted(
        echo_query("Target", "t=1"),
        both(
            r#"pm.request.headers.add({key: "X-Child-Pre", value: "1"}); pm.environment.set("targetPre", "1");"#,
            r#"console.log("target post"); pm.environment.set("targetPost", "1"); pm.test("target test", () => {});"#,
        ),
    );
    let caller = plain(
        "Caller",
        pre(
            r#"pm.sendRequest({url: pm.environment.get("baseUrl") + "/echo?t=1", method: "POST"}, (err, res) => console.log("cb", res.code));"#,
        ),
    );
    let id = caller.id;
    let t = trusted_lab(vec![target, caller]).await;
    let d = t.ok(id).await;
    assert_eq!(last_echo_query(&t, "t").as_deref(), Some("1"));
    assert_eq!(last_echo_header(&t, "x-child-pre"), None);
    assert_eq!(log_texts(&d.script_logs), ["cb 200"]);
    assert!(d.tests.is_empty(), "{:?}", d.tests);
    let values = t.dev_values().await;
    assert!(
        !values.contains_key("targetPre") && !values.contains_key("targetPost"),
        "{values:?}"
    );
}

#[tokio::test]
async fn ac12_e_unreachable_url_reaches_the_callback_as_an_error() {
    let code = format!(
        "pm.sendRequest(\"{}/x\", (err, res) => console.log(err.code, res === null));",
        dead_base()
    );
    let r = plain("Unreachable", pre(&code));
    let id = r.id;
    let t = trusted_lab(vec![r]).await;
    let d = t.ok(id).await;
    assert_eq!(log_texts(&d.script_logs), ["http.connect_refused true"]);
}

#[tokio::test]
async fn ac12_f_cancelling_the_parent_stops_the_script_request_too() {
    let r = plain(
        "Waits",
        pre(r#"pm.sendRequest(pm.environment.get("baseUrl") + "/slow", () => {});"#),
    );
    let id = r.id;
    let t = trusted_lab(vec![r]).await;
    let cancel = CancellationToken::new();
    let trigger = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(300)).await;
        trigger.cancel();
    });
    let started = Instant::now();
    let result = t
        .engine
        .execute(id, SendContext::default(), cancel)
        .await
        .unwrap();
    assert!(matches!(result, ExecutionResult::Cancelled), "{result:?}");
    // `/slow` answers 1.5 s after it is hit: returning earlier means the child was cut short.
    assert!(
        started.elapsed() < Duration::from_millis(1500),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(t.server.count_path("/plain"), 0);
}
