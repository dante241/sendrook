//! A load sends through the one pipeline but leaves no trace: same wire as `execute`
//! (AC-04.a–c), no console / history / user jar / cookie events and a fresh jar per VU
//! (AC-05.a–e), scripts skipped while assertions run (AC-06.a–e).

use std::fs;
use std::time::{Duration, Instant};

use sendrook_engine::{CancellationToken, EngineEvent};
use sendrook_model::{
    ConsoleFilter, ConsoleSnapshot, CookieRow, ErrorCount, HistoryQuery, LoadConfig, LoadEvent,
    RunOptions, RunTarget, SendContext, UntrustedScripts,
};

use super::support::*;

async fn history_count(fx: &Lx) -> usize {
    fx.engine.history_idle().await;
    fx.engine
        .history_list(HistoryQuery {
            text: None,
            request_id: None,
            before: None,
            limit: 0,
        })
        .await
        .unwrap()
        .entries
        .len()
}

fn console_snapshot(fx: &Lx) -> ConsoleSnapshot {
    fx.engine.console_list(ConsoleFilter::default())
}

fn sid(hit: &Hit) -> Option<u32> {
    let cookie = hit.header("cookie")?;
    cookie
        .split(';')
        .find_map(|c| c.trim().strip_prefix("sid="))
        .and_then(|v| v.parse().ok())
}

/// The `Session` load of AC-05 after one `execute` of `Login` saved `sid=1`.
struct SessionLoad {
    fx: Lx,
    console_before: ConsoleSnapshot,
    history_before: usize,
    jar_before: Vec<u8>,
    cookies_before: Vec<CookieRow>,
    events: Vec<EngineEvent>,
    /// Requests the server received during the load, in order.
    during: Vec<Hit>,
}

async fn session_load() -> SessionLoad {
    let fx = load_fx().await;
    fx.engine
        .execute(
            fx.ids.login,
            SendContext::default(),
            CancellationToken::new(),
        )
        .await
        .unwrap();
    let start = Instant::now();
    while !fs::read_to_string(fx.jar_file()).is_ok_and(|t| t.contains("sid")) {
        assert!(start.elapsed() < Duration::from_secs(5), "jar never saved");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let history_before = history_count(&fx).await;
    let console_before = console_snapshot(&fx);
    let jar_before = fs::read(fx.jar_file()).unwrap();
    let cookies_before = fx.engine.cookies_list().await.unwrap().cookies;
    let mut rx = fx.engine.subscribe_events();
    let pre = fx.server.count();
    let config = LoadConfig {
        vus: 2,
        rps: Some(10),
        duration_ms: 2_000,
        ramp_up_ms: 1_000,
        no_limits: false,
    };
    let ran = fx.load(fx.ids.session, options(config)).await;
    assert!(ran.result.is_ok(), "{:?}", ran.result);
    let mut events = vec![];
    while let Ok(e) = rx.try_recv() {
        events.push(e);
    }
    let during = fx.server.hits()[pre..].to_vec();
    SessionLoad {
        fx,
        console_before,
        history_before,
        jar_before,
        cookies_before,
        events,
        during,
    }
}

#[tokio::test]
async fn ac04_a_load_and_execute_send_the_same_request() {
    let fx = load_fx().await;
    fx.report(fx.ids.echo, short()).await;
    let loaded = hits_on(&fx.server, "/echo");
    assert!(!loaded.is_empty());
    fx.engine
        .execute(
            fx.ids.echo,
            SendContext::default(),
            CancellationToken::new(),
        )
        .await
        .unwrap();
    let sent = fx.server.last();
    let first = &loaded[0];
    assert_eq!((first.method.as_str(), first.path()), ("GET", "/echo"));
    assert_eq!((sent.method.as_str(), sent.path()), ("GET", "/echo"));
    assert_eq!(header_set(first), header_set(&sent));
    assert_eq!(first.header("x-env").as_deref(), Some("e1"));
    assert_eq!(
        first.header("authorization").as_deref(),
        Some("Bearer s3cret")
    );
}

#[tokio::test]
async fn ac04_b_wire_query_is_not_masked() {
    let fx = load_fx().await;
    fx.report(fx.ids.key, short()).await;
    let hits = hits_on(&fx.server, "/ok");
    assert!(!hits.is_empty());
    assert!(
        hits.iter()
            .all(|h| query_of(h, "api_key").as_deref() == Some("abc123"))
    );
}

#[tokio::test]
async fn ac04_c_old_callers_keep_console_and_no_history() {
    let fx = load_fx().await;
    let before = console_snapshot(&fx).entries.len();
    fx.engine
        .execute(fx.ids.ok, SendContext::default(), CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(console_snapshot(&fx).entries.len(), before + 1);
    let history = history_count(&fx).await;
    let (tx, _rx) = sendrook_engine::mpsc::channel(256);
    fx.engine
        .run_collection(
            RunTarget::Item(fx.ids.ok),
            RunOptions::default(),
            tx,
            CancellationToken::new(),
        )
        .await
        .unwrap();
    assert_eq!(history_count(&fx).await, history);
}

#[tokio::test]
async fn ac05_a_console_untouched() {
    let s = session_load().await;
    let after = console_snapshot(&s.fx);
    assert_eq!(after.entries.len(), s.console_before.entries.len());
    assert_eq!(after.revision, s.console_before.revision);
}

#[tokio::test]
async fn ac05_b_history_untouched() {
    let s = session_load().await;
    assert_eq!(history_count(&s.fx).await, s.history_before);
}

#[tokio::test]
async fn ac05_c_user_jar_and_cookie_events_untouched() {
    let s = session_load().await;
    assert_eq!(fs::read(s.fx.jar_file()).unwrap(), s.jar_before);
    assert_eq!(
        s.fx.engine.cookies_list().await.unwrap().cookies,
        s.cookies_before
    );
    assert!(
        !s.events
            .iter()
            .any(|e| matches!(e, EngineEvent::CookiesChanged { .. })),
        "{:?}",
        s.events
    );
}

#[tokio::test]
async fn ac05_d_user_cookie_never_sent() {
    let s = session_load().await;
    assert!(!s.during.is_empty());
    assert!(s.during.iter().all(|h| sid(h) != Some(1)));
}

#[tokio::test]
async fn ac05_e_each_vu_starts_with_a_fresh_jar() {
    let s = session_load().await;
    let mut logins = 1;
    let mut bare = 0;
    for h in &s.during {
        match h.path() {
            "/login" => logins += 1,
            "/me" => match sid(h) {
                None => bare += 1,
                Some(k) => assert!(k >= 2 && k <= logins, "sid={k} after {logins} logins"),
            },
            _ => {}
        }
    }
    assert_eq!(bare, 2, "{:?}", s.during);
}

#[tokio::test]
async fn ac06_a_pre_request_script_does_not_run() {
    let fx = load_fx().await;
    fx.report(fx.ids.scripted, short()).await;
    let hits = hits_on(&fx.server, "/echo");
    assert!(!hits.is_empty());
    assert!(hits.iter().all(|h| h.header("x-script").is_none()));
}

#[tokio::test]
async fn ac06_b_scripts_skipped_warning_once_everywhere() {
    let fx = load_fx().await;
    let skipped = |list: &[sendrook_model::Diagnostic]| {
        list.iter()
            .filter(|d| d.code == "load.scripts_skipped")
            .count()
    };
    let plan = fx.plan(fx.ids.scripted, &short()).await.unwrap();
    assert_eq!(skipped(&plan.warnings), 1);
    let ran = fx.load(fx.ids.scripted, short()).await;
    assert_eq!(skipped(&ran.report().warnings), 1);
    let started = ran.events.iter().find_map(|e| match e {
        LoadEvent::Started { warnings, .. } => Some(skipped(warnings)),
        _ => None,
    });
    assert_eq!(started, Some(1));
    let plan = fx.plan(fx.ids.ok, &short()).await.unwrap();
    assert_eq!(skipped(&plan.warnings), 0);
}

#[tokio::test]
async fn ac06_c_untrusted_copy_runs_without_trust_prompt() {
    let fx = load_fx().await;
    let _copy = fx.open_copy().await;
    let ask = SendContext {
        untrusted_scripts: UntrustedScripts::Ask,
        ..SendContext::default()
    };
    let ran = fx
        .load(fx.ids.scripted, options_ctx(short().config, ask))
        .await;
    assert!(ran.result.is_ok(), "{:?}", ran.result);
    assert!(fx.server.count() > 0);
}

#[tokio::test]
async fn ac06_d_failed_assertion_is_an_error() {
    let fx = load_fx().await;
    let r = fx.report(fx.ids.assert404, short()).await;
    let n = r.totals.requests;
    assert!(n > 0);
    assert_eq!(r.totals.errors, n);
    assert_eq!(
        r.errors_by_code,
        vec![ErrorCount {
            code: "assert.mismatch".into(),
            count: n,
        }]
    );
    assert_eq!(r.totals.checks_failed, n);
}

#[tokio::test]
async fn ac06_e_http_error_without_assertion_is_no_error() {
    let fx = load_fx().await;
    let r = fx.report(fx.ids.err500, short()).await;
    assert!(r.totals.requests > 0);
    assert_eq!(r.totals.errors, 0);
    let five: u32 = r.buckets.iter().map(|b| b.status_5xx).sum();
    assert_eq!(five, r.totals.requests);
}
