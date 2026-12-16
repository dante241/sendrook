//! `AiService::ai_prepare` / `ai_send` / `ai_key_state` on machine E: settings checks,
//! keys in the store, the preview store (one send, TTL, settings changes, 16 kept),
//! network rules (no proxy for loopback, TLS always checked, no redirects, no
//! cookies), timeouts, cancel and reply cut, and nothing recorded or logged.
//!
//! | Clause | Test |
//! |---|---|
//! | AC-03.a | `ac03_a_default_settings_are_disabled` |
//! | AC-03.b | `ac03_b_missing_model` |
//! | AC-03.c | `ac03_c_missing_or_invalid_endpoint` |
//! | AC-03.d | `ac03_d_plain_http_only_to_loopback_for_keyed_kinds` |
//! | AC-03.e | `ac03_e_credential_or_wire_headers_are_refused` |
//! | AC-03.f | `ac03_f_no_key_prepares_but_does_not_send` |
//! | AC-04.a, b | `ac04_a_b_keys_live_in_the_store_only` |
//! | AC-04.c | `ac04_c_key_state_per_kind` |
//! | AC-04.d | `ac04_d_empty_key_is_no_key` |
//! | AC-04.e | `ac04_e_without_workspace_no_workspace` |
//! | AC-04.f | `ac04_f_unavailable_store_reads_as_no_key` |
//! | AC-08.a, b | `ac08_a_b_preview_is_exactly_what_is_sent` |
//! | AC-08.c | `ac08_c_preview_sends_once` |
//! | AC-08.d | `ac08_d_preview_expires_by_time_and_by_settings` |
//! | AC-08.e | `ac08_e_seventeen_previews_drop_the_first` |
//! | AC-12.a | `ac12_a_manual_proxy_is_not_used_for_loopback` |
//! | AC-12.b | `ac12_b_tls_is_checked_even_when_defaults_say_no` |
//! | AC-12.c | `ac12_c_redirects_are_not_followed` |
//! | AC-12.d | `ac12_d_no_cookies_are_sent` |
//! | AC-14.a–c | `ac14_a_head_timeout`, `ac14_b_idle_timeout`, `ac14_c_total_timeout` |
//! | AC-14.d | `ac14_d_cancel_after_first_delta` |
//! | AC-14.e | `ac14_e_long_reply_is_cut` |
//! | AC-14.f | `ac14_f_idle_timeout_range` |
//! | AC-20.a | `ac20_a_a_send_records_nothing` |
//! | AC-20.b | `ac20_b_log_has_no_secret_question_or_reply` |

use std::sync::Arc;
use std::time::{Duration, Instant};

use sendrook_engine::CancellationToken;
use sendrook_model::{AiAuthScheme, AiEvent, AiProvider, CookieRow, ProxyMode, WorkspaceTemplate};
use sendrook_storage::{SecretStore, UnavailableStore};
use sendrook_test_support::ai::{FakeProvider, FakeScript, Recorder, Stall};
use sendrook_test_support::trace;
use tokio::sync::mpsc;

use super::support::{
    ANT_KEY, E, GW_KEY, OA_KEY, SECRET, W, args, ask, deltas, done, drain, enable_in, fail, failed,
    has, holding, limits, must, only, ready, ready_with, script, send_preview, workspace_on,
    workspace_w,
};

/// `ai_send` of `preview_id` must fail with `code` before the wire: no event.
async fn refused(w: &W, preview_id: &str, code: &str) {
    let (r, events) = w.send_preview(preview_id).await;
    assert_eq!(fail(r).0, code);
    assert!(events.is_empty(), "{events:?}");
}

/// Machine `e` with an empty workspace open (no environment secrets).
async fn bare(e: &E) {
    must(
        e.engine
            .create_workspace(&e.base.join("w"), "Shop", WorkspaceTemplate::Empty)
            .await,
    );
}

// ---------------------------------------------------------------- AC-03

#[tokio::test(flavor = "multi_thread")]
async fn ac03_a_default_settings_are_disabled() {
    let w = workspace_w().await;
    let p = FakeProvider::start(FakeScript::default()).await;
    let (code, _) = fail(w.prepare(ask(None, None, "hi")).await);
    assert_eq!(code, "ai.disabled");
    super::support::quiet().await;
    assert!(p.requests().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac03_b_missing_model() {
    let w = workspace_w().await;
    for models in [vec![], vec!["  ".to_owned()]] {
        must(w.e.update(|s| {
            enable_in(&mut s.ai, AiProvider::Anthropic, "http://127.0.0.1:9");
            s.ai.anthropic.models = models.clone();
        }));
        assert_eq!(
            fail(w.prepare(ask(None, None, "hi")).await),
            (
                "ai.model_missing".into(),
                args(&[("provider", "anthropic")])
            ),
            "{models:?}"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac03_c_missing_or_invalid_endpoint() {
    let w = workspace_w().await;
    w.e.enable(AiProvider::Gateway, "");
    assert_eq!(
        fail(w.prepare(ask(None, None, "hi")).await),
        (
            "ai.endpoint_missing".into(),
            args(&[("provider", "gateway")])
        )
    );
    for base in ["ht!tp://x", "ftp://h"] {
        w.e.enable(AiProvider::Anthropic, base);
        assert_eq!(
            fail(w.prepare(ask(None, None, "hi")).await),
            ("ai.endpoint_invalid".into(), args(&[("url", base)])),
            "{base}"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac03_d_plain_http_only_to_loopback_for_keyed_kinds() {
    let w = workspace_w().await;
    for p in [
        AiProvider::Gateway,
        AiProvider::Anthropic,
        AiProvider::OpenAi,
    ] {
        w.e.enable(p, "http://api.example.test");
        let (code, a) = fail(w.prepare(ask(None, None, "hi")).await);
        assert_eq!(code, "ai.endpoint_insecure", "{p:?}");
        assert!(a.contains_key("url"), "{p:?} {a:?}");
        for base in ["http://127.0.0.1:9", "http://localhost:9"] {
            w.e.enable(p, base);
            must(w.prepare(ask(None, None, "hi")).await);
        }
    }
    w.e.enable(AiProvider::Ollama, "http://10.0.0.5:11434");
    must(w.prepare(ask(None, None, "hi")).await);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac03_e_credential_or_wire_headers_are_refused() {
    let w = workspace_w().await;
    for name in [
        "Authorization",
        "x-api-key",
        "Cookie",
        "Proxy-Authorization",
        "anthropic-version",
        "a b",
    ] {
        must(w.e.update(|s| {
            enable_in(&mut s.ai, AiProvider::Gateway, "http://127.0.0.1:9");
            s.ai.gateway.custom_headers.insert(name.into(), "x".into());
        }));
        assert_eq!(
            fail(w.prepare(ask(None, None, "hi")).await),
            ("ai.header_invalid".into(), args(&[("name", name)])),
            "{name}"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac03_f_no_key_prepares_but_does_not_send() {
    let w = workspace_w().await;
    let p = FakeProvider::start(FakeScript::default()).await;
    w.e.enable(AiProvider::Anthropic, &p.base_url());
    let preview = w.ask_q("hi").await;
    let (r, events) = w.send_preview(&preview.preview_id).await;
    assert_eq!(
        fail(r),
        ("ai.key_missing".into(), args(&[("provider", "anthropic")]))
    );
    assert!(events.is_empty(), "{events:?}");
    assert!(p.requests().is_empty());
}

// ---------------------------------------------------------------- AC-04

#[tokio::test(flavor = "multi_thread")]
async fn ac04_a_b_keys_live_in_the_store_only() {
    let w = workspace_w().await;
    w.e.enable(AiProvider::Gateway, "https://gw.example");
    w.e.key(AiProvider::Gateway, GW_KEY).await;
    w.e.key(AiProvider::Anthropic, ANT_KEY).await;
    w.e.key(AiProvider::OpenAi, OA_KEY).await;
    for (key, value) in [
        ("sendrook/app/ai/gateway", GW_KEY),
        ("sendrook/app/ai/anthropic", ANT_KEY),
        ("sendrook/app/ai/openai", OA_KEY),
    ] {
        assert_eq!(w.e.store.get(key).unwrap().as_deref(), Some(value), "{key}");
    }
    let settings = std::fs::read_to_string(w.e.settings_file()).unwrap();
    assert!(settings.contains("gw.example"), "{settings}");
    for key in [GW_KEY, ANT_KEY, OA_KEY] {
        assert!(!settings.contains(key), "settings.json holds {key}");
        let leaks = holding(&w.files(), key);
        assert!(leaks.is_empty(), "{key} in {leaks:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_c_key_state_per_kind() {
    let w = workspace_w().await;
    w.e.key(AiProvider::Gateway, GW_KEY).await;
    let state = |p| w.e.ai.ai_key_state(w.engine(), p);
    assert!(must(state(AiProvider::Gateway).await));
    assert!(!must(state(AiProvider::OpenAi).await));
    assert!(!must(state(AiProvider::Ollama).await));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_d_empty_key_is_no_key() {
    let (w, p) = ready(AiProvider::Anthropic).await;
    w.e.key(AiProvider::Anthropic, "").await;
    assert!(!must(
        w.e.ai.ai_key_state(w.engine(), AiProvider::Anthropic).await
    ));
    let preview = w.ask_q("hi").await;
    refused(&w, &preview.preview_id, "ai.key_missing").await;
    assert!(p.requests().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_e_without_workspace_no_workspace() {
    let e = E::new();
    let set = e
        .engine
        .secret_set(
            sendrook_model::SecretScope::Ai {
                provider: AiProvider::Gateway,
            },
            "api_key".into(),
            GW_KEY.into(),
        )
        .await;
    assert_eq!(fail(set).0, "engine.no_workspace");
    assert_eq!(e.store.get("sendrook/app/ai/gateway").unwrap(), None);
    let state = e.ai.ai_key_state(&e.engine, AiProvider::Gateway).await;
    assert_eq!(fail(state).0, "engine.no_workspace");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_f_unavailable_store_reads_as_no_key() {
    let e = E::with_store(Arc::new(UnavailableStore));
    bare(&e).await;
    for p in super::support::ALL {
        assert!(!must(e.ai.ai_key_state(&e.engine, p).await), "{p:?}");
    }
    let p = FakeProvider::start(FakeScript::default()).await;
    e.enable(AiProvider::Anthropic, &p.base_url());
    let preview = must(e.ai.ai_prepare(&e.engine, ask(None, None, "hi")).await);
    let (r, events) = send_preview(&e, &preview.preview_id).await;
    assert_eq!(fail(r).0, "ai.key_missing");
    assert!(events.is_empty());
    assert!(p.requests().is_empty());
}

// ---------------------------------------------------------------- AC-08

#[tokio::test(flavor = "multi_thread")]
async fn ac08_a_b_preview_is_exactly_what_is_sent() {
    let (w, p) = ready(AiProvider::Anthropic).await;
    must(w.e.update(|s| s.ai.anthropic.models = vec!["m-1".into(), "m-2".into()]));
    let preview = w.ask_q("hi").await;
    super::support::quiet().await;
    assert!(p.requests().is_empty(), "prepare reached the provider");
    assert_eq!(preview.provider, AiProvider::Anthropic);
    assert_eq!(preview.model, "m-1");
    assert_eq!(preview.endpoint, format!("{}/v1/messages", p.base_url()));
    assert!(
        preview
            .headers
            .contains(&("x-api-key".to_owned(), "***".to_owned())),
        "{:?}",
        preview.headers
    );
    let json = serde_json::to_string(&preview).unwrap();
    assert!(!json.contains(ANT_KEY), "{json}");
    assert_eq!(preview.bytes, preview.body_text.len() as u64);
    let (r, _) = w.send_preview(&preview.preview_id).await;
    must(r);
    assert_eq!(only(&p).body, preview.body_text.as_bytes());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_c_preview_sends_once() {
    let (w, p) = ready(AiProvider::Anthropic).await;
    let (preview, _) = w.round("hi").await;
    refused(&w, &preview.preview_id, "ai.preview_expired").await;
    assert_eq!(p.requests().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_d_preview_expires_by_time_and_by_settings() {
    let short = E::with_limits(sendrook_ai::AiLimits {
        preview_ttl_ms: 100,
        ..limits()
    });
    let w = workspace_on(short).await;
    let p = FakeProvider::start(FakeScript::default()).await;
    w.ready(AiProvider::Anthropic, &p.base_url()).await;
    let preview = w.ask_q("hi").await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    refused(&w, &preview.preview_id, "ai.preview_expired").await;
    assert!(p.requests().is_empty());

    let (w, p) = ready(AiProvider::Gateway).await;
    let preview = w.ask_q("hi").await;
    must(w.e.update(|s| {
        s.ai.gateway
            .custom_headers
            .insert("X-Tenant".into(), "t2".into());
    }));
    refused(&w, &preview.preview_id, "ai.preview_expired").await;
    let preview = w.ask_q("hi").await;
    must(w.e.update(|s| s.ai.gateway.auth_scheme = AiAuthScheme::XApiKey));
    refused(&w, &preview.preview_id, "ai.preview_expired").await;
    assert!(p.requests().is_empty());

    let (w, p) = ready(AiProvider::Anthropic).await;
    let preview = w.ask_q("hi").await;
    must(w.e.update(|s| s.ai.anthropic.models = vec!["m-2".into()]));
    refused(&w, &preview.preview_id, "ai.preview_expired").await;
    assert!(p.requests().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_e_seventeen_previews_drop_the_first() {
    let (w, p) = ready(AiProvider::Anthropic).await;
    let mut ids = vec![];
    for i in 0..17 {
        ids.push(w.ask_q(&format!("q{i}")).await.preview_id);
    }
    refused(&w, &ids[0], "ai.preview_expired").await;
    let (r, events) = w.send_preview(&ids[16]).await;
    must(r);
    assert_eq!(done(&events).text, "Hello");
    assert_eq!(p.requests().len(), 1);
}

// ---------------------------------------------------------------- AC-12

#[tokio::test(flavor = "multi_thread")]
async fn ac12_a_manual_proxy_is_not_used_for_loopback() {
    let (w, p) = ready(AiProvider::Anthropic).await;
    let t = Recorder::start().await;
    must(w.e.update(|s| {
        s.network.proxy_mode = ProxyMode::Manual;
        s.network.proxy_url = Some(t.url());
    }));
    let (_, result) = w.round("hi").await;
    assert_eq!(result.text, "Hello");
    assert_eq!(p.requests().len(), 1);
    assert_eq!(t.hits(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_b_tls_is_checked_even_when_defaults_say_no() {
    let w = workspace_w().await;
    let p = FakeProvider::start_tls(FakeScript::default()).await;
    w.ready(AiProvider::Anthropic, &p.base_url()).await;
    must(w.e.update(|s| s.defaults.verify_tls = Some(false)));
    let preview = w.ask_q("hi").await;
    let (r, events) = w.send_preview(&preview.preview_id).await;
    must(r);
    let (code, detail) = failed(&events);
    assert_eq!(code, "ai.unreachable");
    assert!(detail.contains_key("endpoint"), "{detail:?}");
    let cause = detail.get("cause").cloned().unwrap_or_default();
    assert!(cause.starts_with("http."), "cause {cause}");
    assert!(p.requests().is_empty(), "{:?}", p.requests());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_c_redirects_are_not_followed() {
    let r = Recorder::start().await;
    let s = FakeScript {
        redirect_to: Some(r.url()),
        ..script(AiProvider::Anthropic)
    };
    let (w, _p) = ready_with(AiProvider::Anthropic, s).await;
    let preview = w.ask_q("hi").await;
    let (res, events) = w.send_preview(&preview.preview_id).await;
    must(res);
    let (code, detail) = failed(&events);
    assert_eq!(code, "ai.provider_error");
    assert_eq!(detail.get("status").map(String::as_str), Some("302"));
    assert_eq!(r.hits(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_d_no_cookies_are_sent() {
    let (w, p) = ready(AiProvider::Anthropic).await;
    let jar = must(w.engine().cookies_list().await).revision;
    must(
        w.engine()
            .cookie_set(
                CookieRow {
                    domain: "127.0.0.1".into(),
                    path: "/".into(),
                    name: "sid".into(),
                    value: "c1".into(),
                    expires: None,
                    secure: false,
                    http_only: false,
                    same_site: None,
                    host_only: true,
                    persistent: false,
                },
                jar,
            )
            .await,
    );
    w.round("hi").await;
    let got = only(&p);
    assert!(
        got.headers.iter().all(|(k, _)| k != "cookie"),
        "{:?}",
        got.headers
    );
}

// ---------------------------------------------------------------- AC-14

/// Sends a question to a P running `script`; the events and the time they took.
async fn timed(s: FakeScript) -> (Vec<AiEvent>, Duration) {
    let (w, _p) = ready_with(AiProvider::Anthropic, s).await;
    let preview = w.ask_q("hi").await;
    let start = Instant::now();
    let (r, events) = w.send_preview(&preview.preview_id).await;
    let took = start.elapsed();
    must(r);
    (events, took)
}

fn stalled(stall: Stall) -> FakeScript {
    FakeScript {
        stall,
        ..script(AiProvider::Anthropic)
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_a_head_timeout() {
    let (events, took) = timed(stalled(Stall::BeforeHead(1000))).await;
    assert_eq!(
        failed(&events),
        (
            "ai.timeout".into(),
            args(&[("phase", "head"), ("secs", "1")])
        )
    );
    assert!(
        took >= Duration::from_millis(300) && took <= Duration::from_secs(2),
        "{took:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_b_idle_timeout() {
    let (events, took) = timed(stalled(Stall::MidStream(2500))).await;
    assert_eq!(deltas(&events), ["Hel"]);
    assert_eq!(
        failed(&events),
        (
            "ai.timeout".into(),
            args(&[("phase", "idle"), ("secs", "1")])
        )
    );
    assert!(
        took >= Duration::from_secs(1) && took <= Duration::from_millis(2500),
        "{took:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_c_total_timeout() {
    let s = FakeScript {
        deltas: (0..20).map(|i| format!("d{i} ")).collect(),
        ..stalled(Stall::Drip(200))
    };
    let (events, _) = timed(s).await;
    assert_eq!(
        failed(&events),
        (
            "ai.timeout".into(),
            args(&[("phase", "total"), ("secs", "3")])
        )
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_d_cancel_after_first_delta() {
    let (w, _p) = ready_with(AiProvider::Anthropic, stalled(Stall::MidStream(2500))).await;
    let preview = w.ask_q("hi").await;
    let cancel = CancellationToken::new();
    let (tx, mut rx) = mpsc::channel(64);
    let reader = async {
        let mut events = vec![];
        while let Some(e) = rx.recv().await {
            let first = matches!(&e, AiEvent::Delta { .. });
            events.push(e);
            if first {
                break;
            }
        }
        let at = Instant::now();
        cancel.cancel();
        events.extend(drain(&mut rx).await);
        (events, at.elapsed())
    };
    let (r, (events, took)) = tokio::join!(
        w.e.ai
            .ai_send(w.engine(), &preview.preview_id, tx, cancel.clone()),
        reader
    );
    must(r);
    let last = super::support::ending(&events);
    assert_eq!(last, &AiEvent::Cancelled { text: "Hel".into() });
    assert!(took <= Duration::from_secs(1), "{took:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_e_long_reply_is_cut() {
    let s = FakeScript {
        deltas: vec!["x".repeat(1000), "y".repeat(1000)],
        ..script(AiProvider::Anthropic)
    };
    let (events, _) = timed(s).await;
    let result = done(&events);
    assert_eq!(result.text.len(), 1024);
    assert!(
        has(&result.warnings, "ai.reply_truncated", &[]),
        "{:?}",
        result.warnings
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_f_idle_timeout_range() {
    let e = E::new();
    for secs in [0u64, 3601] {
        let before = e.revision();
        let r = e.update(|s| s.ai.stream_idle_timeout_sec = secs);
        assert_eq!(
            fail(r),
            (
                "ai.timeout_invalid".into(),
                args(&[("secs", &secs.to_string())])
            ),
        );
        assert_eq!(e.revision(), before, "{secs}");
    }
    for secs in [1u64, 3600] {
        must(e.update(|s| s.ai.stream_idle_timeout_sec = secs));
        assert_eq!(e.engine.user_settings().ai.stream_idle_timeout_sec, secs);
    }
}

// ---------------------------------------------------------------- AC-20

#[tokio::test(flavor = "multi_thread")]
async fn ac20_a_a_send_records_nothing() {
    let (w, _p) = ready(AiProvider::Anthropic).await;
    w.send(w.post_json).await;
    let before = w.traces().await;
    assert!(before.0 >= 1, "history is off: {before:?}");
    w.round("hi").await;
    assert_eq!(w.traces().await, before);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac20_b_log_has_no_secret_question_or_reply() {
    let question = "unique question 20b qzx";
    let mark = trace::mark();
    let mut bodies = vec![];
    for provider in [AiProvider::Anthropic, AiProvider::Gateway] {
        let (w, _p) = ready(provider).await;
        let (preview, result) = w.round(question).await;
        assert_eq!(result.text, "Hello");
        bodies.push(preview.body_text);
    }
    let log = trace::since(mark);
    for needle in ["anthropic", "gateway", "200"] {
        assert!(log.contains(needle), "log lacks {needle}");
    }
    for needle in [ANT_KEY, GW_KEY, SECRET, question, "Hello", "Bearer "] {
        assert!(!log.contains(needle), "log holds {needle}");
    }
    for body in bodies {
        assert!(!log.contains(&body), "log holds a body_text");
    }
}
