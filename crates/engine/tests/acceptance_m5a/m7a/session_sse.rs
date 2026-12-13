//! AC-12: SSE sessions (events, comments, reconnect with `Last-Event-ID`).

use std::time::Duration;

use sendrook_model::{
    Body, CloseBy, Extra, MessageDir, MessageKind, RawLang, RealtimeSpec, SendContext, SessionEvent,
};

use super::support::*;

async fn open(fx: &Proto, id: sendrook_model::Id) -> Live {
    match open_live(&fx.engine, "t", id, SendContext::default()).await {
        Ok(live) => live,
        Err(e) => panic!("open failed: {} {:?}", e.code(), e.args()),
    }
}

fn sse_with(
    ws: &mut sendrook_model::Workspace,
    path: &str,
    reconnect: Option<bool>,
) -> sendrook_model::Id {
    let mut r = sse_request(path, path);
    r.realtime = Some(RealtimeSpec {
        reconnect,
        ..RealtimeSpec::default()
    });
    add(ws, r)
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_a_comment_then_named_event() {
    let fx = proto().await;
    let mut live = open(&fx, fx.ids.prices).await;
    let comment = live.message(|m| m.dir == MessageDir::Received).await;
    assert_eq!(comment.kind, MessageKind::Comment);
    assert_eq!(comment.preview, "keep-alive");
    let price = live.message(|m| m.dir == MessageDir::Received).await;
    assert_eq!(price.kind, MessageKind::Event);
    assert_eq!(price.sse_event.as_deref(), Some("price"));
    assert_eq!(price.sse_id.as_deref(), Some("1"));
    assert_eq!(price.preview, "{\"symbol\":\"BTC\",\"value\":1}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_b_default_event_name_and_unfinished_event_dropped() {
    let fx = proto().await;
    let mut live = open(&fx, fx.ids.prices).await;
    let mut events = Vec::new();
    loop {
        match live.next().await {
            SessionEvent::Message(m) if m.kind == MessageKind::Event => events.push(m),
            SessionEvent::Reconnecting { .. } => break,
            SessionEvent::Closed { by, .. } => panic!("closed by {by:?}"),
            _ => {}
        }
    }
    assert_eq!(events.len(), 2, "{events:?}");
    assert_eq!(events[1].sse_event.as_deref(), Some("message"));
    assert_eq!(events[1].sse_id.as_deref(), Some("2"));
    assert_eq!(events[1].preview, "a\nb");
    assert!(events.iter().all(|m| m.preview != "tail"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_c_reconnects_after_server_retry_with_last_event_id() {
    let fx = proto().await;
    let mut live = open(&fx, fx.ids.prices).await;
    let seen = live
        .until(|e| matches!(e, SessionEvent::Reconnecting { .. }))
        .await;
    assert_eq!(
        seen.last(),
        Some(&SessionEvent::Reconnecting {
            attempt: 1,
            delay_ms: 200
        })
    );
    let info = live.message(|m| m.dir == MessageDir::Info).await;
    assert_eq!(info.kind, MessageKind::Reconnect);
    let resumed = live.message(|m| m.kind == MessageKind::Event).await;
    assert_eq!(resumed.preview, "resumed");
    let second = &fx.sse.on("/sse/prices")[1];
    assert_eq!(second.header("Last-Event-ID").as_deref(), Some("2"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_d_204_closes_without_reconnecting() {
    let fx = proto().await;
    let mut live = open(&fx, fx.ids.prices).await;
    let (_, _, by) = live.closed().await;
    assert_eq!(by, CloseBy::Server);
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(fx.sse.on("/sse/prices").len(), 3);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_e_default_retry_is_3000_ms() {
    let mut id = None;
    let fx = proto_with(|ws, _| id = Some(sse_with(ws, "/sse/once", None))).await;
    let mut live = open(&fx, id.unwrap()).await;
    let seen = live
        .until(|e| matches!(e, SessionEvent::Reconnecting { .. }))
        .await;
    assert_eq!(
        seen.last(),
        Some(&SessionEvent::Reconnecting {
            attempt: 1,
            delay_ms: 3000
        })
    );
    live.cancel.cancel();
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_f_bad_responses_close_with_error_and_no_retry() {
    let (mut html, mut five) = (None, None);
    let fx = proto_with(|ws, _| {
        html = Some(sse_with(ws, "/sse/html", None));
        five = Some(sse_with(ws, "/sse/500", None));
    })
    .await;
    for (id, path, status, content_type) in [
        (html.unwrap(), "/sse/html", "200", Some("text/html")),
        (five.unwrap(), "/sse/500", "500", None),
    ] {
        let mut live = match open_live(&fx.engine, path, id, SendContext::default()).await {
            Ok(live) => live,
            Err(e) => panic!("open failed: {}", e.code()),
        };
        let (_, _, by) = live.closed().await;
        let CloseBy::Error { error } = by else {
            panic!("closed by {by:?}")
        };
        assert_eq!(error.code, "sse.bad_response");
        assert_eq!(error.detail.get("status").map(String::as_str), Some(status));
        if let Some(ct) = content_type {
            assert_eq!(
                error.detail.get("content_type").map(String::as_str),
                Some(ct)
            );
        }
        tokio::time::sleep(Duration::from_millis(400)).await;
        assert_eq!(fx.sse.on(path).len(), 1);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_g_reconnect_off_closes_at_first_eof() {
    let mut id = None;
    let fx = proto_with(|ws, _| id = Some(sse_with(ws, "/sse/prices", Some(false)))).await;
    let mut live = open(&fx, id.unwrap()).await;
    let seen = live
        .until(|e| matches!(e, SessionEvent::Closed { .. }))
        .await;
    assert!(
        !seen
            .iter()
            .any(|e| matches!(e, SessionEvent::Reconnecting { .. })),
        "{seen:?}"
    );
    let Some(SessionEvent::Closed { by, .. }) = seen.last() else {
        unreachable!()
    };
    assert_eq!(*by, CloseBy::Server);
    assert_eq!(fx.sse.on("/sse/prices").len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_h_sse_session_is_receive_only() {
    let fx = proto().await;
    let live = open(&fx, fx.ids.prices).await;
    let (code, _) = err_of(live.handle.send(text_msg("x")).await);
    assert_eq!(code, "session.receive_only");
    live.cancel.cancel();
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_i_sse_is_a_get_without_body_whatever_the_file_says() {
    let fx = proto_with(|ws, ids| {
        let r = req_mut(ws, ids.prices);
        r.method = "POST".into();
        r.body = Body::Raw {
            lang: RawLang::Text,
            text: "payload".into(),
            extra: Extra::new(),
        };
    })
    .await;
    let mut live = open(&fx, fx.ids.prices).await;
    live.message(|m| m.kind == MessageKind::Event).await;
    let hit = &fx.sse.on("/sse/prices")[0];
    assert_eq!(hit.method, "GET");
    assert!(hit.body.is_empty());
    assert!(hit.header("Content-Length").is_none_or(|v| v == "0"));
    live.cancel.cancel();
    let saved = fx.engine.request(fx.ids.prices).await.unwrap().request;
    assert_eq!(saved.method, "POST");
    assert!(matches!(saved.body, Body::Raw { .. }));
    let text = std::fs::read_to_string(fx.file(fx.ids.prices)).unwrap();
    assert!(
        text.contains("method: POST") && text.contains("payload"),
        "{text}"
    );
}
