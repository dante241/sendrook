//! History and console of gRPC sessions: one entry per finished call, the body as JSONL
//! messages plus a status line, secrets masked.

use std::collections::BTreeSet;

use sendrook_model::{Id, SendContext, SessionEvent};
use serde_json::Value;

use crate::grpc_services::rpc_fx::*;

/// Runs a session of `id` until it is closed.
async fn call(fx: &Rpc, id: Id) {
    let mut live = fx.live("t", id).await;
    live.until(|e| matches!(e, SessionEvent::Closed { .. }))
        .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_a_one_entry_with_the_wire_request_masked() {
    let fx = rpc().await;
    let before = fx.history_count().await;
    call(&fx, fx.ids.stream).await;
    let entries = fx.new_entries(before).await;
    assert_eq!(entries.len(), 1, "{entries:?}");
    assert_eq!(fx.history_count().await, before + 1);
    assert_eq!(entries[0].status, Some(200));

    let entry = fx.engine.history_get(entries[0].id).await.unwrap();
    let sent = entry.sent.as_ref().expect("the sent request");
    assert_eq!(sent.method, "POST");
    let url = format!("{}/helloworld.Greeter/SayHelloStream", fx.grpc.url());
    assert!(url.starts_with("grpc://127.0.0.1:"), "{url}");
    assert_eq!(sent.url, url);
    // AC-11.a (amended): `authorization` is masked as in HTTP history, `***`.
    let auth = sent_values(sent, "authorization");
    assert_eq!(auth, ["***"]);
    assert!(!auth[0].contains(API_KEY), "{auth:?}");
    assert!(!format!("{entry:?}").contains(API_KEY));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_b_body_is_three_message_lines_then_the_status() {
    let fx = rpc().await;
    let before = fx.history_count().await;
    call(&fx, fx.ids.stream).await;
    let entry = fx.new_entries(before).await.remove(0);
    let rows: Vec<Value> = rows(&fx.body_lines(entry.id).await);
    assert_eq!(rows.len(), 4, "{rows:?}");
    let keys: BTreeSet<&str> = ["seq", "dir", "at", "kind", "size", "text"].into();
    for row in &rows[..3] {
        let got: BTreeSet<&str> = row.as_object().unwrap().keys().map(|k| &**k).collect();
        assert_eq!(got, keys, "{row}");
    }
    for (row, i) in rows[..3].iter().zip(1..) {
        let text = row["text"].as_str().unwrap_or_default();
        assert!(text.contains(&format!("Hello Sendrook ({i})")), "{row}");
    }
    let status = &rows[3];
    assert_eq!(status["status"], 0, "{status}");
    assert_eq!(status["name"], "OK", "{status}");
    assert!(status["trailers"].is_array(), "{status}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_c_secret_in_the_message_is_masked() {
    let fx = rpc().await;
    fx.set_message(fx.ids.say_hello, r#"{"name": "{{apiKey}}"}"#)
        .await;
    let before = fx.history_count().await;
    call(&fx, fx.ids.say_hello).await;
    let entry = fx.new_entries(before).await.remove(0);
    let body = fx.body_lines(entry.id).await.join("\n");
    assert!(body.contains("***"), "{body}");
    assert!(!body.contains(API_KEY), "{body}");
    let console = format!("{:?}", fx.console());
    assert!(!console.contains(API_KEY), "{console}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_d_one_console_entry_per_call_and_services_not_in_history() {
    let fx = rpc().await;
    let console = fx.console().len();
    call(&fx, fx.ids.say_hello).await;
    fx.engine.history_idle().await;
    assert_eq!(fx.console().len(), console + 1);

    let history = fx.history_count().await;
    let ctx = SendContext::default();
    let services = fx.engine.grpc_services(fx.ids.say_hello, &ctx, true).await;
    services.unwrap_or_else(|e| panic!("grpc_services: {} {:?}", e.code(), e.args()));
    assert_eq!(fx.history_count().await, history);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_e_error_before_the_network_writes_no_history() {
    let fx = rpc().await;
    fx.set_message(fx.ids.say_hello, r#"{"name": "#).await;
    let history = fx.history_count().await;
    let (code, _) = failure(&fx.engine, "t", fx.ids.say_hello, SendContext::default()).await;
    assert_eq!(code, "grpc.message_invalid");
    assert_eq!(fx.history_count().await, history);
}
