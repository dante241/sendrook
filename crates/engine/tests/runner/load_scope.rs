//! A load test sends without console, cookie jar writes or scripts, and leaves the run state alone.
//!
//! Clause map:
//! - AC-04.a–b: same wire request as `execute` (headers, auth, unmasked query)
//! - AC-04.c: `execute` still adds one console entry, `run_collection` still no history
//! - AC-05.a–e: no console entry, no history, user jar untouched, a fresh jar per VU
//! - AC-06.a–c: scripts skipped (warning once), no trust gate
//! - AC-06.d–e: assertion failures are errors, an HTTP error status alone is not

use std::collections::BTreeMap;

use sendrook_engine::{CancellationToken, EngineEvent};
use sendrook_load::LoadEngine as _;
use sendrook_model::{
    ConsoleFilter, ErrorCount, HistoryQuery, RunOptions, RunTarget, SendContext, UntrustedScripts,
};

use crate::support::data_scope::Hit;
use crate::support::load::*;

async fn history_len(l: &LoadApi) -> usize {
    l.engine.history_idle().await;
    let query = HistoryQuery {
        text: None,
        request_id: None,
        before: None,
        limit: 200,
    };
    l.engine.history_list(query).await.unwrap().entries.len()
}

fn console(l: &LoadApi) -> (usize, u64) {
    let snapshot = l.engine.console_list(ConsoleFilter::default());
    (snapshot.entries.len(), snapshot.revision)
}

async fn cookies(l: &LoadApi) -> Vec<(String, String)> {
    let rows = l.engine.cookies_list().await.unwrap().cookies;
    rows.into_iter().map(|c| (c.name, c.value)).collect()
}

/// State around a `Session` load (2 VUs, ramp-up 1 s, 2 s, 10 rps) run after one
/// `execute` of `Login` put `sid=1` in the user's jar.
struct SessionLoad {
    console: [(usize, u64); 2],
    history: [usize; 2],
    jar_files: [BTreeMap<String, Vec<u8>>; 2],
    cookies: [Vec<(String, String)>; 2],
    cookie_events: usize,
    /// Server requests received from the load on.
    hits: Vec<Hit>,
}

async fn session_load() -> SessionLoad {
    let l = load_api().await;
    l.engine
        .execute(
            l.id("Login"),
            SendContext::default(),
            CancellationToken::new(),
        )
        .await
        .unwrap();
    let before = (
        console(&l),
        history_len(&l).await,
        l.jar_files(),
        cookies(&l).await,
    );
    assert_eq!(before.3, vec![("sid".into(), "1".into())]);
    let mut events = l.engine.subscribe_events();
    let skip = l.server.count();
    l.report("Session", with_config(config(2, Some(10), 2000, 1000)))
        .await;
    let mut cookie_events = 0;
    while let Ok(e) = events.try_recv() {
        cookie_events += usize::from(matches!(e, EngineEvent::CookiesChanged { .. }));
    }
    let after = (
        console(&l),
        history_len(&l).await,
        l.jar_files(),
        cookies(&l).await,
    );
    let hits = l.server.hits().split_off(skip);
    SessionLoad {
        console: [before.0, after.0],
        history: [before.1, after.1],
        jar_files: [before.2, after.2],
        cookies: [before.3, after.3],
        cookie_events,
        hits,
    }
}

#[tokio::test]
async fn ac04_a_load_and_execute_send_the_same_request() {
    let l = load_api().await;
    l.report("Echo", opts(1, Some(2), 1000)).await;
    l.engine
        .execute(
            l.id("Echo"),
            SendContext::default(),
            CancellationToken::new(),
        )
        .await
        .unwrap();
    let hits = l.hits("/echo");
    assert!(hits.len() >= 2, "{hits:?}");
    let (load, exec) = (&hits[0], hits.last().unwrap());
    assert_eq!(
        (load.method.as_str(), load.target.as_str()),
        ("GET", "/echo")
    );
    assert_eq!(
        (exec.method.as_str(), exec.target.as_str()),
        ("GET", "/echo")
    );
    assert_eq!(header_set(load), header_set(exec));
    let set = header_set(load);
    assert!(set.contains(&("x-env".into(), "e1".into())), "{set:?}");
    assert!(
        set.contains(&("authorization".into(), "Bearer s3cret".into())),
        "{set:?}"
    );
}

#[tokio::test]
async fn ac04_b_key_query_goes_unmasked_on_the_wire() {
    let l = load_api().await;
    l.report("Key", opts(1, Some(2), 1000)).await;
    let hits = l.hits("/ok");
    assert!(!hits.is_empty());
    assert!(
        hits.iter().all(|h| h.query() == "api_key=abc123"),
        "{hits:?}"
    );
}

#[tokio::test]
async fn ac04_c_existing_callers_keep_their_behaviour() {
    let l = load_api().await;
    let (entries, _) = console(&l);
    l.engine
        .execute(l.id("Ok"), SendContext::default(), CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(console(&l).0, entries + 1);
    let history = history_len(&l).await;
    let (tx, _rx) = sendrook_engine::mpsc::channel(1024);
    let target = RunTarget::Item(l.id("Ok"));
    let run = l
        .engine
        .run_collection(target, RunOptions::default(), tx, CancellationToken::new());
    run.await.expect("run failed");
    assert_eq!(history_len(&l).await, history);
}

#[tokio::test]
async fn ac05_a_no_console_entry() {
    let s = session_load().await;
    assert_eq!(s.console[1], s.console[0]);
}

#[tokio::test]
async fn ac05_a_oauth2_token_request_has_no_console_entry() {
    let l = load_api().await;
    let before = console(&l);
    let report = l.report("OAuth", opts(1, Some(2), 1000)).await;
    assert!(report.totals.requests > 0, "{report:?}");
    assert!(!l.hits("/token").is_empty(), "no token request");
    assert_eq!(console(&l), before);
}

#[tokio::test]
async fn ac05_b_no_history_entry() {
    let s = session_load().await;
    assert_eq!(s.history[1], s.history[0]);
}

#[tokio::test]
async fn ac05_c_user_jar_untouched() {
    let s = session_load().await;
    assert_eq!(s.jar_files[1], s.jar_files[0]);
    assert_eq!(s.cookies[1], s.cookies[0]);
    assert_eq!(s.cookie_events, 0);
}

#[tokio::test]
async fn ac05_d_user_cookie_never_sent() {
    let s = session_load().await;
    assert!(!s.hits.is_empty());
    assert!(
        s.hits.iter().all(|h| !sids(h).contains(&"1".to_owned())),
        "{:?}",
        s.hits
    );
}

#[tokio::test]
async fn ac05_e_each_vu_starts_with_a_fresh_jar() {
    let s = session_load().await;
    let me: Vec<usize> = (0..s.hits.len())
        .filter(|&i| s.hits[i].path() == "/me")
        .collect();
    let bare = me.iter().filter(|&&i| sids(&s.hits[i]).is_empty()).count();
    assert_eq!(bare, 2, "{:?}", s.hits);
    for &i in &me {
        let Some(sid) = sids(&s.hits[i]).pop() else {
            continue;
        };
        let k: usize = sid.parse().expect("sid is a number");
        // The user's own login (sid=1) came before the load; `k` was issued by a load login.
        let logins_before = 1 + s.hits[..i].iter().filter(|h| h.path() == "/login").count();
        assert!(k >= 2 && k <= logins_before, "sid={k} at {i}: {:?}", s.hits);
    }
}

#[tokio::test]
async fn ac06_a_scripts_do_not_run() {
    let l = load_api().await;
    l.report("Scripted", opts(1, Some(4), 1000)).await;
    let hits = l.hits("/echo");
    assert!(!hits.is_empty());
    assert!(
        hits.iter().all(|h| h.header("x-script").is_none()),
        "{hits:?}"
    );
}

#[tokio::test]
async fn ac06_b_scripts_skipped_warning_once_per_place() {
    let l = load_api().await;
    let skipped = "load.scripts_skipped";
    let p = l
        .engine
        .load_plan(RunTarget::Item(l.id("Scripted")), &opts(1, Some(2), 1000))
        .await;
    assert_eq!(count(&p.unwrap().warnings, skipped), 1);
    let (result, events) = l.drive("Scripted", opts(1, Some(2), 1000)).await;
    assert_eq!(count(&started_warnings(&events), skipped), 1);
    assert_eq!(count(&result.expect("load failed").warnings, skipped), 1);
    let p = l
        .engine
        .load_plan(RunTarget::Item(l.id("Ok")), &opts(1, Some(2), 1000))
        .await;
    assert_eq!(count(&p.unwrap().warnings, skipped), 0);
}

#[tokio::test]
async fn ac06_c_untrusted_copy_is_not_gated() {
    let l = load_api().await;
    let _copy = l.open_copy().await;
    let mut options = opts(1, Some(2), 1000);
    options.context.untrusted_scripts = UntrustedScripts::Ask;
    let (result, _) = l.drive("Scripted", options).await;
    result.expect("untrusted load failed");
    assert!(!l.hits("/echo").is_empty());
}

#[tokio::test]
async fn ac06_d_failed_assertions_are_errors() {
    let l = load_api().await;
    let report = l.report("Assert404", opts(1, Some(4), 1000)).await;
    let t = &report.totals;
    assert!(t.requests > 0);
    assert_eq!(t.errors, t.requests);
    assert_eq!(t.checks_failed, t.requests);
    let by_code = vec![ErrorCount {
        code: "assert.mismatch".into(),
        count: t.requests,
    }];
    assert_eq!(report.errors_by_code, by_code);
}

#[tokio::test]
async fn ac06_e_error_status_without_assertion_is_no_error() {
    let l = load_api().await;
    let report = l.report("Err500", opts(1, Some(4), 1000)).await;
    assert!(report.totals.requests > 0);
    assert_eq!(report.totals.errors, 0);
    let five: u32 = report.buckets.iter().map(|b| b.status_5xx).sum();
    assert_eq!(five, report.totals.requests);
}
