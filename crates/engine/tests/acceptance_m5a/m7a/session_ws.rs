//! AC-10: opening a WebSocket session; AC-11: sending, closing and reconnecting;
//! AC-13: the message log of a tab.

use std::time::{Duration, Instant};

use sendrook_model::{
    CloseBy, CookieRow, MessageDir, MessageFormat, MessageKind, RealtimeSpec, Scripts, SendContext,
    SessionEvent, SessionMessage, UntrustedScripts, Variable,
};

use super::support::*;

fn ctx() -> SendContext {
    SendContext::default()
}

/// A websocket request to `path` with `realtime` set, added to `Protocols`.
fn ws_with(
    ws: &mut sendrook_model::Workspace,
    path: &str,
    spec: RealtimeSpec,
) -> sendrook_model::Id {
    let mut r = ws_request(path, path);
    r.headers = vec![kv("Sec-WebSocket-Protocol", "chat.v2")];
    r.realtime = Some(spec);
    add(ws, r)
}

async fn open(fx: &Proto, tab: &str, id: sendrook_model::Id) -> Live {
    match open_live(&fx.engine, tab, id, ctx()).await {
        Ok(live) => live,
        Err(e) => panic!("open failed: {} {:?}", e.code(), e.args()),
    }
}

/// Opens `Chat stream` and waits for `Open` and the info message after it.
async fn open_chat(fx: &Proto, tab: &str) -> Live {
    let mut live = open(fx, tab, fx.ids.chat).await;
    live.opened().await;
    live.message(|m| m.kind == MessageKind::Open).await;
    live
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_a_open_event_then_info_message() {
    let fx = proto().await;
    let mut live = open(&fx, "t", fx.ids.chat).await;
    let SessionEvent::Open { handshake } = live.next().await else {
        panic!("first event is not Open")
    };
    assert_eq!(handshake.status, 101);
    assert_eq!(handshake.subprotocol.as_deref(), Some("chat.v2"));
    assert_eq!(handshake.sent.method, "GET");
    assert!(handshake.sent.url.contains("/ws/chat?room=ops"));
    let hit = &fx.ws.on("/ws/chat")[0];
    let sent: Vec<&str> = handshake
        .sent
        .headers
        .iter()
        .map(|h| h.name.as_str())
        .collect();
    let wire: Vec<&str> = hit.headers.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(sent, wire);
    let SessionEvent::Message(m) = live.next().await else {
        panic!("second event is not a message")
    };
    assert_eq!((m.dir, m.kind), (MessageDir::Info, MessageKind::Open));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_b_auth_inherited_headers_and_cookies_applied() {
    let fx = proto_with(|ws, _| protocols_mut(ws).headers = vec![kv("X-Team", "core")]).await;
    let rev = fx.engine.cookies_list().await.unwrap().revision;
    fx.engine
        .cookie_set(
            CookieRow {
                domain: "127.0.0.1".into(),
                path: "/".into(),
                name: "sid".into(),
                value: "1".into(),
                expires: None,
                secure: false,
                http_only: false,
                same_site: None,
                host_only: true,
                persistent: false,
            },
            rev,
        )
        .await
        .unwrap();
    let _live = open_chat(&fx, "t").await;
    let hit = &fx.ws.on("/ws/chat")[0];
    assert_eq!(
        hit.header("Authorization").as_deref(),
        Some(format!("Bearer {TOKEN}").as_str())
    );
    assert_eq!(hit.header("X-Team").as_deref(), Some("core"));
    assert!(hit.header("Cookie").unwrap_or_default().contains("sid=1"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_c_pre_request_runs_post_response_skipped() {
    let fx = proto_with(|ws, ids| {
        let probe = "{{countriesApi}}/graphql-500".to_string();
        req_mut(ws, ids.chat).scripts = Scripts {
            pre_request: "pm.request.headers.add({key:'X-Pre', value:'1'});".into(),
            post_response: format!(
                "pm.sendRequest(pm.variables.replaceIn('{probe}'), () => {{}});"
            ),
            ..Scripts::default()
        };
    })
    .await;
    let mut live = open(&fx, "t", fx.ids.chat).await;
    let handshake = live.opened().await;
    assert_eq!(
        fx.ws.on("/ws/chat")[0].header("X-Pre").as_deref(),
        Some("1")
    );
    assert!(
        codes(&handshake.warnings).contains(&"session.post_skipped".to_string()),
        "{:?}",
        handshake.warnings
    );
    live.handle.close(None, None).await.unwrap();
    live.closed().await;
    assert_eq!(fx.gql.count("/graphql-500"), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_d_untrusted_workspace_with_script_refused() {
    let fx = proto().await;
    let (_tmp, engine) = fx
        .untrusted_copy(|ws| {
            req_mut(ws, fx.ids.chat).scripts = Scripts {
                pre_request: "pm.variables.set('a', '1');".into(),
                ..Scripts::default()
            };
        })
        .await;
    let ask = SendContext {
        untrusted_scripts: UntrustedScripts::Ask,
        ..SendContext::default()
    };
    let (r, count) = open_live_counted(&engine, "t", fx.ids.chat, ask).await;
    let (code, _) = err_of(r);
    assert_eq!(code, "workspace.trust_required");
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(fx.ws.connections(), 0);
    assert_eq!(count.load(std::sync::atomic::Ordering::SeqCst), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_e_wrong_kind_and_missing_prompt() {
    let mut prompted = None;
    let fx = proto_with(|ws, _| {
        ws.environments[0].variables.push(Variable {
            prompt: true,
            ..var("room", "")
        });
        prompted = Some(add(ws, ws_request("Prompted", "/ws/chat?room={{room}}")));
    })
    .await;
    for (id, kind) in [(fx.ids.get_json, "http"), (fx.ids.countries, "graphql")] {
        let (code, args) = err_of(open_live(&fx.engine, "t", id, ctx()).await);
        assert_eq!(code, "send.kind_unsupported");
        assert_eq!(args.get("kind").map(String::as_str), Some(kind));
    }
    let (code, _) = err_of(open_live(&fx.engine, "t", prompted.unwrap(), ctx()).await);
    assert_eq!(code, "template.prompt_required");
    assert_eq!(fx.ws.connections(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_f_one_console_entry_per_handshake() {
    let mut missing = None;
    let fx = proto_with(|ws, _| missing = Some(add(ws, ws_request("Missing", "/ws/404")))).await;
    let before = fx.console().len();
    let mut live = open_chat(&fx, "t").await;
    live.handle.send(text_msg("hi")).await.unwrap();
    live.message(|m| m.dir == MessageDir::Received).await;
    live.handle.close(None, None).await.unwrap();
    live.closed().await;
    assert_eq!(fx.console().len(), before + 1);

    let _ = open_live(&fx.engine, "t2", missing.unwrap(), ctx()).await;
    let console = fx.console();
    assert_eq!(console.len(), before + 2);
    assert!(console.last().unwrap().error.is_some());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_g_cancel_closes_quickly_without_error_entry() {
    let fx = proto().await;
    let before = fx.console().len();
    let mut live = open_chat(&fx, "t").await;
    let fired = Instant::now();
    live.cancel.cancel();
    let (_, _, by) = tokio::time::timeout(CANCEL_MAX, live.closed())
        .await
        .expect("no Closed within 1 s of cancel");
    assert_eq!(by, CloseBy::Cancelled);
    assert!(fired.elapsed() <= CANCEL_MAX);
    let console = fx.console();
    assert_eq!(console.len(), before + 1);
    assert!(console.iter().all(|e| e.error.is_none()), "{console:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_h_websocket_handshake_is_get_whatever_the_file_says() {
    let fx = proto_with(|ws, ids| req_mut(ws, ids.chat).method = "POST".into()).await;
    let mut live = open(&fx, "t", fx.ids.chat).await;
    let handshake = live.opened().await;
    assert_eq!(handshake.sent.method, "GET");
    assert_eq!(fx.ws.on("/ws/chat")[0].method, "GET");
    let text = std::fs::read_to_string(fx.file(fx.ids.chat)).unwrap();
    assert!(text.contains("method: POST"), "{text}");
    assert_eq!(
        fx.engine.request(fx.ids.chat).await.unwrap().request.method,
        "POST"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_a_text_sent_then_echo_with_rising_seq() {
    let fx = proto().await;
    let mut live = open_chat(&fx, "t").await;
    live.handle.send(text_msg("hi")).await.unwrap();
    let sent = live.message(|m| m.dir == MessageDir::Sent).await;
    assert_eq!((sent.kind, sent.size), (MessageKind::Text, 2));
    let echo = live.message(|m| m.dir == MessageDir::Received).await;
    assert_eq!(
        (echo.kind, echo.preview.as_str()),
        (MessageKind::Text, "hi")
    );
    assert_eq!(echo.seq, sent.seq + 1);
    assert!(echo.at_unix_us >= sent.at_unix_us);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_b_json_checked_before_sending() {
    let fx = proto().await;
    let mut live = open_chat(&fx, "t").await;
    live.handle
        .send(json_msg(r#"{"type":"join","room":"ops"}"#))
        .await
        .unwrap();
    let sent = live.message(|m| m.dir == MessageDir::Sent).await;
    assert_eq!(sent.size, 28);
    live.message(|m| m.dir == MessageDir::Received).await;

    let (code, args) = err_of(live.handle.send(json_msg("{")).await);
    assert_eq!(code, "ws.json_invalid");
    assert_eq!(args.get("line").map(String::as_str), Some("1"));
    assert_eq!(args.get("column").map(String::as_str), Some("1"));
    live.handle.send(text_msg("after")).await.unwrap();
    let next = live.message(|m| m.dir == MessageDir::Sent).await;
    assert_eq!(next.preview, "after");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_c_binary_from_base64() {
    let fx = proto().await;
    let mut live = open_chat(&fx, "t").await;
    live.handle.send(binary_msg("AAEC")).await.unwrap();
    let sent = live.message(|m| m.dir == MessageDir::Sent).await;
    assert_eq!((sent.kind, sent.size), (MessageKind::Binary, 3));
    assert_eq!(sent.preview, "AAEC");
    let echo = live.message(|m| m.dir == MessageDir::Received).await;
    assert_eq!(
        (echo.kind, echo.preview.as_str()),
        (MessageKind::Binary, "AAEC")
    );
    let (code, _) = err_of(live.handle.send(binary_msg("@@")).await);
    assert_eq!(code, "ws.binary_invalid");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_d_ping_interval_sends_logged_pings() {
    let mut id = None;
    let fx = proto_with(|ws, _| {
        id = Some(ws_with(
            ws,
            "/ws/chat",
            RealtimeSpec {
                ping_interval_s: Some(1),
                ..RealtimeSpec::default()
            },
        ));
    })
    .await;
    let mut live = open(&fx, "t", id.unwrap()).await;
    let until = Instant::now() + Duration::from_millis(2500);
    let (mut pings, mut pongs) = (0, 0);
    while Instant::now() < until {
        let left = until - Instant::now();
        let Ok(Some(e)) = tokio::time::timeout(left, live.rx.recv()).await else {
            break;
        };
        if let SessionEvent::Message(m) = e {
            match (m.dir, m.kind) {
                (MessageDir::Sent, MessageKind::Ping) => pings += 1,
                (MessageDir::Received, MessageKind::Pong) => pongs += 1,
                _ => {}
            }
        }
    }
    assert!(pings >= 2, "{pings} pings");
    assert!(pongs >= 1, "{pongs} pongs");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_e_disconnect_sends_1000_reserved_codes_refused() {
    let fx = proto().await;
    let mut live = open_chat(&fx, "t").await;
    for code in [1005u16, 1006, 1015] {
        let (c, args) = err_of(live.handle.close(Some(code), None).await);
        assert_eq!(c, "session.close_code_invalid");
        assert_eq!(args.get("code"), Some(&code.to_string()));
    }
    live.handle.send(text_msg("still open")).await.unwrap();
    live.message(|m| m.dir == MessageDir::Received).await;

    live.handle.close(None, None).await.unwrap();
    let (code, _, by) = live.closed().await;
    assert_eq!(code, Some(1000));
    assert_eq!(by, CloseBy::Client);
    assert_eq!(fx.ws.wait_close().await, Some(1000));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_f_server_close_code_and_reason() {
    let fx = proto().await;
    let mut live = open_chat(&fx, "t").await;
    live.handle
        .send(text_msg(r#"{"type":"close-4000"}"#))
        .await
        .unwrap();
    let (code, reason, by) = live.closed().await;
    assert_eq!(code, Some(4000));
    assert_eq!(reason.as_deref(), Some("bye"));
    assert_eq!(by, CloseBy::Server);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_g_message_over_16_mib_closes_1009() {
    let mut id = None;
    let fx = proto_with(|ws, _| id = Some(ws_with(ws, "/ws/big", RealtimeSpec::default()))).await;
    let mut live = open(&fx, "t", id.unwrap()).await;
    let (_, _, by) = live.closed().await;
    let CloseBy::Error { error } = by else {
        panic!("closed by {by:?}")
    };
    assert_eq!(error.code, "ws.message_too_large");
    assert_eq!(
        error.detail.get("max").map(String::as_str),
        Some("16777216")
    );
    assert!(error.detail.contains_key("bytes"), "{:?}", error.detail);
    assert_eq!(fx.ws.wait_close().await, Some(1009));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_h_reconnect_only_when_asked() {
    let (mut on, mut off, mut stop) = (None, None, None);
    let fx = proto_with(|ws, _| {
        let spec = RealtimeSpec {
            reconnect: Some(true),
            ..RealtimeSpec::default()
        };
        on = Some(ws_with(ws, "/ws/drop", spec.clone()));
        off = Some(ws_with(ws, "/ws/drop", RealtimeSpec::default()));
        stop = Some(ws_with(ws, "/ws/drop", spec));
    })
    .await;

    let mut live = open(&fx, "a", on.unwrap()).await;
    live.opened().await;
    let seen = live
        .until(|e| matches!(e, SessionEvent::Reconnecting { .. }))
        .await;
    assert_eq!(
        seen.last(),
        Some(&SessionEvent::Reconnecting {
            attempt: 1,
            delay_ms: 1000
        })
    );
    let mut saw_info = false;
    loop {
        match live.next().await {
            SessionEvent::Message(m)
                if m.dir == MessageDir::Info && m.kind == MessageKind::Reconnect =>
            {
                saw_info = true
            }
            SessionEvent::Open { .. } => break,
            SessionEvent::Closed { by, .. } => panic!("closed by {by:?} instead of reopening"),
            _ => {}
        }
    }
    assert!(saw_info);
    live.cancel.cancel();

    let mut live = open(&fx, "b", off.unwrap()).await;
    let (code, _, by) = live.closed().await;
    assert_eq!((code, by), (None, CloseBy::Server));
    tokio::time::sleep(Duration::from_millis(1300)).await;
    assert!(
        live.rx.try_recv().is_err(),
        "reconnected without reconnect: true"
    );

    let mut live = open(&fx, "c", stop.unwrap()).await;
    live.until(|e| matches!(e, SessionEvent::Reconnecting { .. }))
        .await;
    live.handle.close(None, None).await.unwrap();
    let (_, _, by) = live.closed().await;
    assert_eq!(by, CloseBy::Client);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_i_burst_in_order_with_consecutive_seq() {
    let fx = proto().await;
    let mut live = open_chat(&fx, "t").await;
    live.handle
        .send(text_msg(r#"{"type":"burst"}"#))
        .await
        .unwrap();
    let mut got: Vec<SessionMessage> = Vec::new();
    while got.len() < 3 {
        got.push(live.message(|m| m.dir == MessageDir::Received).await);
    }
    let texts: Vec<&str> = got.iter().map(|m| m.preview.as_str()).collect();
    assert_eq!(texts, ["m1", "m2", "m3"]);
    assert_eq!(got[1].seq, got[0].seq + 1);
    assert_eq!(got[2].seq, got[1].seq + 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_a_log_keeps_the_last_5000_messages() {
    let mut id = None;
    let fx =
        proto_with(|ws, _| id = Some(ws_with(ws, "/ws/flood?n=5000", RealtimeSpec::default())))
            .await;
    let mut live = open(&fx, "t", id.unwrap()).await;
    let mut seqs = Vec::new();
    let mut received = 0;
    while received < 5000 {
        if let SessionEvent::Message(m) = live.next().await {
            seqs.push(m.seq);
            if m.dir == MessageDir::Received {
                received += 1;
            }
        }
    }
    assert_eq!(seqs.len(), 5001);
    let first = seqs[0];
    let (code, args) = err_of(fx.engine.session_message("t", first));
    assert_eq!(code, "session.message_not_found");
    assert_eq!(args.get("seq"), Some(&first.to_string()));
    fx.engine.session_message("t", seqs[1]).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_b_log_capped_at_32_mib() {
    let mut id = None;
    let fx = proto_with(|ws, _| id = Some(ws_with(ws, "/ws/heavy", RealtimeSpec::default()))).await;
    let mut live = open(&fx, "t", id.unwrap()).await;
    let mut seqs = Vec::new();
    while seqs.len() < 9 {
        let m = live.message(|m| m.dir == MessageDir::Received).await;
        seqs.push(m.seq);
    }
    let kept: Vec<u64> = seqs
        .iter()
        .copied()
        .filter(|s| fx.engine.session_message("t", *s).is_ok())
        .collect();
    assert!(kept.len() <= 8, "{kept:?}");
    assert!(kept.contains(&seqs[8]));
    assert!(!kept.contains(&seqs[0]));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_c_preview_and_full_body_limits() {
    let fx = proto().await;
    let mut live = open_chat(&fx, "t").await;
    let big = "a".repeat(3 * MIB);
    live.handle.send(text_msg(&big)).await.unwrap();
    let sent = live.message(|m| m.dir == MessageDir::Sent).await;
    assert_eq!(sent.preview.len(), 65_536);
    assert_eq!(sent.size, 3_145_728);
    let body = fx.engine.session_message("t", sent.seq).unwrap();
    assert_eq!(body.data.len(), 2 * MIB);
    assert!(body.truncated);
    assert_eq!(body.size, 3_145_728);
    assert_eq!(body.format, MessageFormat::Text);

    live.handle.send(binary_msg("AAEC")).await.unwrap();
    let bin = live
        .message(|m| m.dir == MessageDir::Sent && m.kind == MessageKind::Binary)
        .await;
    let body = fx.engine.session_message("t", bin.seq).unwrap();
    assert_eq!(body.format, MessageFormat::Binary);
    assert_eq!(body.data, "AAEC");
    assert!(!body.truncated);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_d_log_outlives_close_and_clear_keeps_seq_rising() {
    let fx = proto().await;
    let mut live = open_chat(&fx, "t").await;
    live.handle.send(text_msg("one")).await.unwrap();
    let one = live.message(|m| m.dir == MessageDir::Received).await;
    fx.engine.clear_session_log("t").unwrap();
    let (code, _) = err_of(fx.engine.session_message("t", one.seq));
    assert_eq!(code, "session.message_not_found");
    live.handle.send(text_msg("two")).await.unwrap();
    let two = live.message(|m| m.dir == MessageDir::Received).await;
    assert!(two.seq > one.seq);
    live.handle.close(None, None).await.unwrap();
    live.closed().await;
    let body = fx.engine.session_message("t", two.seq).unwrap();
    assert_eq!(body.data, "two");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_e_opening_another_root_cancels_sessions() {
    let fx = proto().await;
    let mut live = open_chat(&fx, "t").await;
    fx.engine.open_workspace(&fx.root).await.unwrap();
    let (_, _, by) = live.closed().await;
    assert_eq!(by, CloseBy::Cancelled);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_f_tab_without_session_is_not_open() {
    let fx = proto().await;
    let (code, _) = err_of(fx.engine.session_message("nobody", 1));
    assert_eq!(code, "session.not_open");

    let mut live = open_chat(&fx, "t").await;
    fx.engine.forget_session("t");
    live.closed().await;
    let (code, _) = err_of(live.handle.send(text_msg("x")).await);
    assert_eq!(code, "session.not_open");
    let (code, _) = err_of(live.handle.close(None, None).await);
    assert_eq!(code, "session.not_open");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_g_forget_session_cancels_and_drops_the_log() {
    let fx = proto().await;
    let mut live = open_chat(&fx, "t").await;
    live.handle.send(text_msg("hi")).await.unwrap();
    let m = live.message(|m| m.dir == MessageDir::Received).await;
    fx.engine.forget_session("t");
    let (_, _, by) = live.closed().await;
    assert_eq!(by, CloseBy::Cancelled);
    let (code, _) = err_of(fx.engine.session_message("t", m.seq));
    assert_eq!(code, "session.not_open");

    // A session already closed: its log goes too.
    let mut live = open_chat(&fx, "u").await;
    live.handle.close(None, None).await.unwrap();
    live.closed().await;
    fx.engine.forget_session("u");
    let (code, _) = err_of(fx.engine.session_message("u", 1));
    assert_eq!(code, "session.not_open");
}
