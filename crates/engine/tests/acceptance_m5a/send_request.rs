//! `pm.sendRequest` through the engine (AC-12).

use std::time::{Duration, Instant};

use sendrook_engine::{CancellationToken, ExecutionResult};
use sendrook_model::{HistoryQuery, SendContext};

use crate::support::*;

#[tokio::test]
async fn ac12_a_fetcher_object_and_string_forms_then_the_request() {
    let t = trusted().await;
    let d = t.ok(t.ids.fetcher).await;
    let calls: Vec<(String, String)> = t
        .server
        .hits()
        .iter()
        .map(|h| (h.method.clone(), h.path().to_string()))
        .collect();
    assert_eq!(
        calls,
        [
            ("POST".to_string(), "/login".to_string()),
            ("GET".to_string(), "/me".to_string()),
            ("GET".to_string(), "/plain".to_string()),
        ]
    );
    assert_eq!(t.server.last().header("x-tok").as_deref(), Some("tk-1"));
    assert_eq!(log_texts(&d.script_logs), ["true 200", "me ann"]);
}

#[tokio::test]
async fn ac12_b_cookie_from_send_request_lands_in_the_jar() {
    let t = trusted().await;
    t.ok(t.ids.fetcher).await;
    t.ok(t.ids.ping).await;
    let cookie = t.server.last().header("cookie").unwrap_or_default();
    assert!(cookie.contains("sid=s1"), "{cookie:?}");
}

#[tokio::test]
async fn ac12_c_own_console_entry_no_history_no_scripts() {
    let t = trusted().await;
    let d = t
        .engine
        .send_for_tab(
            "tab-1",
            t.ids.fetcher,
            SendContext::default(),
            CancellationToken::new(),
        )
        .await
        .unwrap()
        .expect("a response view");
    t.engine.history_idle().await;
    let entries = console(&t.engine);
    for path in ["/login", "/me"] {
        assert_eq!(
            entries.iter().filter(|e| e.url.ends_with(path)).count(),
            1,
            "console entries for {path}: {entries:?}"
        );
    }
    let page = t
        .engine
        .history_list(HistoryQuery {
            text: None,
            request_id: None,
            before: None,
            limit: 0,
        })
        .await
        .unwrap();
    assert_eq!(page.entries.len(), 1, "{:?}", page.entries);
    assert_eq!(page.entries[0].request_id, t.ids.fetcher);
    assert_eq!(verdicts(&d.tests), pass(&["collection ok"]));
}

#[tokio::test]
async fn ac12_d_postman_request_object() {
    let r = scripted(
        request("Object", "GET", &at("/plain")),
        pre(concat!(
            "pm.sendRequest({url: pm.environment.get(\"baseUrl\") + \"/echo?o=1\", method: \"POST\", ",
            "header: [{key: \"X-Obj\", value: \"1\"}], body: {mode: \"raw\", raw: \"{\\\"k\\\":\\\"v\\\"}\"}}, ",
            "(err, res) => console.log(res.json().json.k));",
        )),
    );
    let id = r.id;
    let t = trusted_lab(vec![r]).await;
    let d = t.ok(id).await;
    let hit = hits_on(&t.server, "/echo").pop().expect("no /echo request");
    assert_eq!(hit.method, "POST");
    assert_eq!(query_of(&hit, "o").as_deref(), Some("1"));
    assert_eq!(hit.header("x-obj").as_deref(), Some("1"));
    assert_eq!(hit.body_text(), r#"{"k":"v"}"#);
    assert_eq!(log_texts(&d.script_logs), ["v"]);
}

#[tokio::test]
async fn ac12_e_unreachable_url_calls_back_with_error() {
    let r = scripted(
        request("Unreachable", "GET", &at("/plain")),
        pre(&format!(
            "pm.sendRequest(\"{}/x\", (err, res) => console.log(err.code, res === null));",
            dead_base()
        )),
    );
    let id = r.id;
    let t = trusted_lab(vec![r]).await;
    let d = t.ok(id).await;
    assert_eq!(log_texts(&d.script_logs), ["http.connect_refused true"]);
}

#[tokio::test]
async fn ac12_f_cancelling_the_parent_stops_both() {
    let r = scripted(
        request("Waits", "GET", &at("/plain")),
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
    let r = t
        .engine
        .execute(id, SendContext::default(), cancel)
        .await
        .unwrap();
    assert!(matches!(r, ExecutionResult::Cancelled), "{r:?}");
    assert!(started.elapsed() < Duration::from_millis(1400));
    assert_eq!(t.server.count_path("/plain"), 0);
}
