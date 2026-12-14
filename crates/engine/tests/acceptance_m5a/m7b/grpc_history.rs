//! AC-11: one history entry and one console entry per gRPC call, secrets masked.

use std::collections::BTreeSet;

use sendrook_model::{SendContext, SessionEvent};

use super::support::*;

async fn call(fx: &Rpc, id: sendrook_model::Id) {
    let mut live = fx.live("t", id).await;
    live.until(|e| matches!(e, SessionEvent::Closed { .. }))
        .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_a_entry_with_masked_authorization() {
    let fx = rpc().await;
    let before = fx.history_count().await;
    call(&fx, fx.ids.stream).await;
    let entries = fx.new_entries(before).await;
    assert_eq!(entries.len(), 1, "{entries:?}");
    let e = &entries[0];
    assert_eq!(e.method, "POST");
    assert_eq!(e.status, Some(200));
    let entry = fx.engine.history_get(e.id).await.unwrap();
    let sent = entry.sent.as_ref().unwrap();
    assert_eq!(sent.method, "POST");
    assert_eq!(
        sent.url,
        format!("{}/helloworld.Greeter/SayHelloStream", fx.grpc.url())
    );
    // AC-11.a (amended): `authorization` is masked as in HTTP history, `***`.
    let auth = sent_values(sent, "authorization");
    assert_eq!(auth, ["***"]);
    assert!(!auth[0].contains(API_KEY), "{auth:?}");
    assert!(!format!("{entry:?}").contains(API_KEY));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_b_body_is_jsonl_messages_then_status() {
    let fx = rpc().await;
    let before = fx.history_count().await;
    call(&fx, fx.ids.stream).await;
    let e = fx.new_entries(before).await.remove(0);
    let rows = rows(&fx.body_lines(e.id).await);
    assert_eq!(rows.len(), 4, "{rows:?}");
    let keys: BTreeSet<&str> = ["seq", "dir", "at", "kind", "size", "text"].into();
    for r in &rows[..3] {
        let got: BTreeSet<&str> = r.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(got, keys, "{r}");
    }
    let last = &rows[3];
    assert_eq!(last["status"], 0, "{last}");
    assert_eq!(last["name"], "OK", "{last}");
    assert!(last["trailers"].is_array(), "{last}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_c_secret_in_message_masked_in_history_and_console() {
    let fx = rpc().await;
    fx.set_message(fx.ids.say_hello, r#"{"name": "{{apiKey}}"}"#)
        .await;
    let before = fx.history_count().await;
    call(&fx, fx.ids.say_hello).await;
    let e = fx.new_entries(before).await.remove(0);
    let body = fx.body_lines(e.id).await.join("\n");
    assert!(body.contains("***"), "{body}");
    assert!(!body.contains(API_KEY), "{body}");
    let console = format!("{:?}", fx.console());
    assert!(!console.contains(API_KEY));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_d_console_per_call_services_not_in_history() {
    let fx = rpc().await;
    let console = fx.console().len();
    call(&fx, fx.ids.say_hello).await;
    fx.engine.history_idle().await;
    assert_eq!(fx.console().len(), console + 1);

    let history = fx.history_count().await;
    fx.engine
        .grpc_services(fx.ids.say_hello, &SendContext::default(), true)
        .await
        .unwrap();
    assert_eq!(fx.history_count().await, history);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_e_error_before_network_not_in_history() {
    let fx = rpc().await;
    fx.set_message(fx.ids.say_hello, r#"{"name": "#).await;
    let history = fx.history_count().await;
    let (code, _) = failure(&fx.engine, "t", fx.ids.say_hello, SendContext::default()).await;
    assert_eq!(code, "grpc.message_invalid");
    assert_eq!(fx.history_count().await, history);
}
