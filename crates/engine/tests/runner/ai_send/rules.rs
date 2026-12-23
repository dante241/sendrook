//! `ai_send` network rules, provider errors, limits, cancel, single turn and what a send
//! leaves behind (clause map in the parent module).

use std::sync::Arc;
use std::time::{Duration, Instant};

use sendrook_engine::{CancellationToken, Engine};
use sendrook_model::{
    AiEvent, AiProvider, ConsoleFilter, CookieRow, HistoryQuery, NewItem, ParentRef, ProxyMode,
    RequestEdit, RequestKind, SecretScope, SendContext,
};
use sendrook_storage::MemoryStore;
use sendrook_test_support::ai::{
    EchoServer, FakeProvider, FakeScript, Recorder, Stall, closed_port,
};
use sendrook_test_support::trace;
use tokio::sync::mpsc;

use super::{
    ANT_KEY, GW_KEY, REFUSAL_HEAD_MS, Sent, TOKEN, anthropic_on, args, ask, bare, drain, fail,
    header, limits, machine, machine_with_head, only, ready, ready_with, script, send, update,
};

// ---------------------------------------------------------------- AC-12

#[tokio::test(flavor = "multi_thread")]
async fn ac12_a_a_manual_proxy_is_not_used_for_loopback() {
    let fx = ready(AiProvider::Anthropic).await;
    let t = Recorder::start().await;
    update(fx.engine(), |s| {
        s.network.proxy_mode = ProxyMode::Manual;
        s.network.proxy_url = Some(t.url());
    })
    .unwrap();
    let (_, result) = fx.round("hi").await;
    assert_eq!(result.text, "Hello");
    assert_eq!(fx.p.requests().len(), 1);
    assert_eq!(t.hits(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_b_tls_is_checked_even_when_defaults_turn_it_off() {
    let s = EchoServer::start().await;
    let p = FakeProvider::start_tls(FakeScript::default()).await;
    let m = machine().await;
    m.workspace(&s.url()).await;
    m.enable(AiProvider::Anthropic, &p.base_url());
    m.set_key(AiProvider::Anthropic, ANT_KEY).await;
    update(&m.engine, |s| s.defaults.verify_tls = Some(false)).unwrap();
    let preview =
        m.ai.ai_prepare(&m.engine, ask(None, None, "hi"))
            .await
            .unwrap();
    let sent = send(
        &m.ai,
        &m.engine,
        &preview.preview_id,
        CancellationToken::new(),
    )
    .await;
    let (code, detail) = sent.failed();
    assert_eq!(code, "ai.unreachable");
    assert!(detail.contains_key("endpoint"), "{detail:?}");
    let cause = detail.get("cause").cloned().unwrap_or_default();
    assert!(cause.starts_with("http."), "cause {cause}");
    assert!(p.requests().is_empty(), "{:?}", p.requests());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_c_a_redirect_is_not_followed() {
    let r = Recorder::start().await;
    let s = FakeScript {
        redirect_to: Some(r.url()),
        ..script(AiProvider::Anthropic)
    };
    let fx = ready_with(AiProvider::Anthropic, s).await;
    let preview = fx.prepare("hi").await;
    let (code, detail) = fx.send(&preview.preview_id).await.failed();
    assert_eq!(code, "ai.provider_error");
    assert_eq!(detail.get("status").map(String::as_str), Some("302"));
    assert_eq!(r.hits(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_d_no_cookie_is_sent() {
    let fx = ready(AiProvider::Anthropic).await;
    let jar = fx.engine().cookies_list().await.unwrap().revision;
    let row = CookieRow {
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
    };
    fx.engine().cookie_set(row, jar).await.unwrap();
    fx.round("hi").await;
    let got = only(&fx.p);
    assert_eq!(header(&got, "cookie"), None, "{:?}", got.headers);
}

// ---------------------------------------------------------------- AC-13

/// Sends a question to an Anthropic P running `script`.
async fn sent_to(script: FakeScript) -> Sent {
    let fx = ready_with(AiProvider::Anthropic, script).await;
    let preview = fx.prepare("hi").await;
    fx.send(&preview.preview_id).await
}

fn erroring(status: u16, retry_after: Option<u64>, error_body: Option<String>) -> FakeScript {
    FakeScript {
        status,
        retry_after,
        error_body,
        ..script(AiProvider::Anthropic)
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_provider_statuses_map_to_their_codes() {
    // Spec clarification: the 404 model is `m-1`, the model `Machine::enable` configures.
    for status in [401, 403] {
        let (code, _) = sent_to(erroring(status, None, None)).await.failed();
        assert_eq!(code, "ai.key_invalid", "{status}");
    }
    let cases = [
        (404, None, "ai.model_not_found", ("model", "m-1")),
        (429, Some(7), "ai.rate_limited", ("retry_after", "7")),
        (429, None, "ai.rate_limited", ("retry_after", "0")),
    ];
    for (status, retry, want, (name, value)) in cases {
        let (code, detail) = sent_to(erroring(status, retry, None)).await.failed();
        assert_eq!(code, want, "{status} {retry:?}");
        assert_eq!(
            detail.get(name).map(String::as_str),
            Some(value),
            "{status}"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_b_a_500_message_is_masked_and_cut() {
    let boom = r#"{"error":{"message":"boom sk-ant-1"}}"#;
    let (code, detail) = sent_to(erroring(500, None, Some(boom.into())))
        .await
        .failed();
    assert_eq!(code, "ai.provider_error");
    assert_eq!(detail.get("status").map(String::as_str), Some("500"));
    assert_eq!(detail.get("message").map(String::as_str), Some("boom ***"));
    let long = format!(r#"{{"error":{{"message":"{}"}}}}"#, "a".repeat(2000));
    let (_, detail) = sent_to(erroring(500, None, Some(long))).await.failed();
    assert_eq!(detail.get("message"), Some(&"a".repeat(512)));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_c_an_error_mid_stream_fails_after_the_deltas_on_every_kind() {
    for provider in [
        AiProvider::Gateway,
        AiProvider::Anthropic,
        AiProvider::OpenAi,
        AiProvider::Ollama,
    ] {
        let s = FakeScript {
            error_mid_stream: true,
            ..script(provider)
        };
        let fx = ready_with(provider, s).await;
        let preview = fx.prepare("hi").await;
        let sent = fx.send(&preview.preview_id).await;
        assert!(
            matches!(sent.events.first(), Some(AiEvent::Delta { .. })),
            "{provider:?}: {:?}",
            sent.events
        );
        assert_eq!(sent.failed().0, "ai.provider_error", "{provider:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_d_a_closed_port_is_unreachable() {
    let s = EchoServer::start().await;
    let m = machine_with_head(REFUSAL_HEAD_MS).await;
    m.workspace(&s.url()).await;
    m.enable(
        AiProvider::Anthropic,
        &format!("http://127.0.0.1:{}", closed_port()),
    );
    m.set_key(AiProvider::Anthropic, ANT_KEY).await;
    let preview =
        m.ai.ai_prepare(&m.engine, ask(None, None, "hi"))
            .await
            .unwrap();
    let sent = send(
        &m.ai,
        &m.engine,
        &preview.preview_id,
        CancellationToken::new(),
    )
    .await;
    let (code, detail) = sent.failed();
    assert_eq!(code, "ai.unreachable");
    assert!(detail.contains_key("endpoint"), "{detail:?}");
    let cause = detail.get("cause").cloned().unwrap_or_default();
    assert!(cause.starts_with("http."), "cause {cause}");
}

// ---------------------------------------------------------------- AC-14

fn stalled(stall: Stall) -> FakeScript {
    FakeScript {
        stall,
        ..script(AiProvider::Anthropic)
    }
}

/// What a send to an Anthropic P running `script` streamed, and how long it took.
async fn timed(script: FakeScript) -> (Sent, Duration) {
    let fx = ready_with(AiProvider::Anthropic, script).await;
    let preview = fx.prepare("hi").await;
    let start = Instant::now();
    let sent = fx.send(&preview.preview_id).await;
    (sent, start.elapsed())
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_a_a_late_head_is_a_head_timeout() {
    let (sent, took) = timed(stalled(Stall::BeforeHead(1000))).await;
    assert_eq!(
        sent.failed(),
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
async fn ac14_b_a_silent_stream_is_an_idle_timeout() {
    let (sent, took) = timed(stalled(Stall::MidStream(2500))).await;
    assert_eq!(sent.deltas(), ["Hel"]);
    assert_eq!(
        sent.failed(),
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
async fn ac14_c_a_slow_reply_is_a_total_timeout() {
    let s = FakeScript {
        deltas: (0..20).map(|i| format!("d{i} ")).collect(),
        ..stalled(Stall::Drip(200))
    };
    let (sent, _) = timed(s).await;
    assert_eq!(
        sent.failed(),
        (
            "ai.timeout".into(),
            args(&[("phase", "total"), ("secs", "3")])
        )
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_d_cancel_after_the_first_delta_keeps_its_text() {
    let fx = ready_with(AiProvider::Anthropic, stalled(Stall::MidStream(2500))).await;
    let preview = fx.prepare("hi").await;
    let cancel = CancellationToken::new();
    let (tx, mut rx) = mpsc::channel(64);
    let reader = async {
        let first = rx.recv().await;
        let at = Instant::now();
        cancel.cancel();
        let (rest, _) = drain(&mut rx).await;
        (first, rest, at.elapsed())
    };
    let (result, (first, rest, took)) = tokio::join!(
        fx.m.ai
            .ai_send(fx.engine(), &preview.preview_id, tx, cancel.clone()),
        reader
    );
    assert_eq!(first, Some(AiEvent::Delta { text: "Hel".into() }));
    let sent = Sent {
        result,
        events: first.into_iter().chain(rest).collect(),
        closed: true,
    };
    assert_eq!(sent.ending(), &AiEvent::Cancelled { text: "Hel".into() });
    assert!(took <= Duration::from_secs(1), "{took:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_e_a_long_reply_is_cut_with_a_warning() {
    let s = FakeScript {
        deltas: vec!["x".repeat(1000), "y".repeat(1000)],
        ..script(AiProvider::Anthropic)
    };
    let (sent, _) = timed(s).await;
    let result = sent.done();
    assert_eq!(result.text.len(), 1024);
    assert!(
        (result.warnings.iter()).any(|d| d.code == "ai.reply_truncated"),
        "{:?}",
        result.warnings
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_f_the_idle_timeout_must_be_within_1_to_3600() {
    let m = machine().await;
    for secs in [0u64, 3601] {
        let before = m.engine.user_settings_snapshot();
        let r = update(&m.engine, |s| s.ai.stream_idle_timeout_sec = secs);
        assert_eq!(
            fail(r),
            (
                "ai.timeout_invalid".into(),
                args(&[("secs", &secs.to_string())])
            )
        );
        let after = m.engine.user_settings_snapshot();
        assert_eq!(after.revision, before.revision, "{secs}");
        assert_eq!(after.settings, before.settings, "{secs}");
    }
    for secs in [1u64, 3600] {
        update(&m.engine, |s| s.ai.stream_idle_timeout_sec = secs).unwrap();
        assert_eq!(m.engine.user_settings().ai.stream_idle_timeout_sec, secs);
    }
}

// ---------------------------------------------------------------- AC-19

#[tokio::test(flavor = "multi_thread")]
async fn ac19_a_the_second_question_does_not_carry_the_first_reply() {
    let fx = ready(AiProvider::Anthropic).await;
    let (_, first) = fx.round("hi").await;
    assert_eq!(first.text, "Hello");
    fx.round("again").await;
    let got = fx.p.requests();
    assert_eq!(got.len(), 2);
    let body = String::from_utf8_lossy(&got[1].body);
    assert!(!body.contains("Hello"), "{body}");
}

// ---------------------------------------------------------------- AC-20

/// History entries, console revision and entries, and the cookie jar of `engine`.
async fn records(engine: &Engine) -> (usize, u64, usize, Vec<CookieRow>) {
    let query = HistoryQuery {
        text: None,
        request_id: None,
        before: None,
        limit: 500,
    };
    let history = engine.history_list(query).await.unwrap();
    let console = engine.console_list(ConsoleFilter::default());
    let jar = engine.cookies_list().await.unwrap();
    (
        history.entries.len(),
        console.revision,
        console.entries.len(),
        jar.cookies,
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn ac20_a_an_ai_send_records_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, ai) = bare(dir.path(), limits(), Arc::new(MemoryStore::default())).await;
    let s = EchoServer::start().await;
    let p = FakeProvider::start(FakeScript::default()).await;
    anthropic_on(&engine, &p.base_url());
    engine
        .secret_set(
            SecretScope::Ai {
                provider: AiProvider::Anthropic,
            },
            "api_key".into(),
            ANT_KEY.into(),
        )
        .await
        .unwrap();
    let (shop, _) = engine
        .create_item(ParentRef::Workspace, NewItem::Collection, "Shop", None)
        .await
        .unwrap();
    let (id, _) = engine
        .create_request(ParentRef::Collection(shop), "Uuid", None, RequestKind::Http)
        .await
        .unwrap();
    let url = format!("{}/uuid", s.url());
    engine
        .edit_request(id, RequestEdit::Url(url))
        .await
        .unwrap();
    engine
        .send_for_tab("t1", id, SendContext::default(), CancellationToken::new())
        .await
        .unwrap()
        .unwrap();
    let before = records(&engine).await;
    assert!(before.0 >= 1, "history is off: {before:?}");
    let preview = ai.ai_prepare(&engine, ask(None, None, "hi")).await.unwrap();
    let sent = send(&ai, &engine, &preview.preview_id, CancellationToken::new()).await;
    assert_eq!(sent.done().text, "Hello");
    assert_eq!(records(&engine).await, before);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac20_b_the_log_has_no_secret_question_body_or_reply() {
    // Spec clarification: one end-of-send event logs the provider kind, status and `bytes` = `preview.bytes`.
    let question = "ac20b unique question qzx";
    let mark = trace::mark();
    let mut previews = vec![];
    for provider in [AiProvider::Anthropic, AiProvider::Gateway] {
        let fx = ready(provider).await;
        let (preview, result) = fx.round(question).await;
        assert_eq!(result.text, "Hello");
        previews.push(preview);
    }
    let log = trace::since(mark);
    let lower = log.to_lowercase();
    for needle in ["anthropic", "gateway", "200"] {
        assert!(lower.contains(needle), "the log lacks {needle}");
    }
    for preview in &previews {
        let bytes = preview.bytes.to_string();
        assert!(log.contains(&bytes), "the log lacks the size {bytes}");
        assert!(
            !log.contains(&preview.body_text),
            "the log holds a body_text"
        );
    }
    for needle in [ANT_KEY, GW_KEY, TOKEN, question, "Hello", "Bearer "] {
        assert!(!log.contains(needle), "the log holds {needle}");
    }
    // `ai_support::TOKEN`'s value: the secret `token` of environment `Dev`.
    assert!(!log.contains("s3cret"), "the log holds s3cret");
}
