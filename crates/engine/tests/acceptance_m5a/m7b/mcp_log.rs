//! AC-16: the JSON-RPC log of an MCP session, its history entry and console entries.

use std::time::Duration;

use sendrook_engine::CancellationToken;
use sendrook_model::{McpCallKind, MessageDir, MessageKind, SendContext, SessionMessage};
use serde_json::Value;

use super::mcp_calls::call;
use super::support::*;

fn rpc_of(m: &SessionMessage) -> &sendrook_model::RpcInfo {
    m.rpc
        .as_ref()
        .unwrap_or_else(|| panic!("no rpc info: {m:?}"))
}

/// `Local tools` ready, tools listed, `search_files` called; the log drained.
async fn used(fx: &Rpc) -> Live {
    let mut live = fx.live("t", fx.ids.local_tools).await;
    live.ready().await;
    fx.engine.mcp_list("t", McpCallKind::Tool).await.unwrap();
    fx.engine
        .mcp_call(
            "t",
            search_call(),
            &SendContext::default(),
            CancellationToken::new(),
        )
        .await
        .unwrap();
    live.drain(Duration::from_millis(200)).await;
    live
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_a_initialize_and_its_result_logged() {
    let fx = rpc().await;
    let live = used(&fx).await;
    let messages = live.messages();
    let init = messages
        .iter()
        .find(|m| {
            m.kind == MessageKind::Rpc
                && m.dir == MessageDir::Sent
                && m.rpc.as_ref().and_then(|r| r.method.as_deref()) == Some("initialize")
        })
        .expect("initialize sent");
    assert_eq!(rpc_of(init).id.as_deref(), Some("1"));
    let answer = messages
        .iter()
        .find(|m| {
            m.kind == MessageKind::Rpc
                && m.dir == MessageDir::Received
                && m.rpc.as_ref().and_then(|r| r.id.as_deref()) == Some("1")
        })
        .expect("answer to id 1");
    assert!(rpc_of(answer).elapsed_ms.is_some(), "{answer:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_b_tools_call_method_and_error_code() {
    let fx = rpc().await;
    let mut live = used(&fx).await;
    assert!(live.messages().iter().any(|m| {
        m.kind == MessageKind::Rpc
            && m.dir == MessageDir::Sent
            && m.rpc.as_ref().and_then(|r| r.method.as_deref()) == Some("tools/call")
    }));
    let _ = fx
        .engine
        .mcp_call(
            "t",
            call(McpCallKind::Tool, "nope", ""),
            &SendContext::default(),
            CancellationToken::new(),
        )
        .await;
    let err = live
        .message(|m| {
            m.kind == MessageKind::Rpc
                && m.dir == MessageDir::Received
                && m.rpc.as_ref().is_some_and(|r| r.error_code.is_some())
        })
        .await;
    assert_eq!(rpc_of(&err).error_code, Some(-32602));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_c_session_message_is_the_line_sent() {
    let fx = rpc().await;
    let live = used(&fx).await;
    let (_, v) = live
        .rpc_lines(&fx.engine, MessageDir::Sent)
        .into_iter()
        .find(|(_, v)| v["method"] == "tools/call")
        .unwrap();
    assert_eq!(v["params"]["name"], "search_files");

    let mut remote = fx.live("r", fx.ids.remote_tools).await;
    remote.ready().await;
    fx.engine
        .mcp_call(
            "r",
            search_call(),
            &SendContext::default(),
            CancellationToken::new(),
        )
        .await
        .unwrap();
    remote.drain(Duration::from_millis(200)).await;
    let line = remote
        .messages()
        .into_iter()
        .find(|m| {
            m.kind == MessageKind::Rpc
                && m.dir == MessageDir::Sent
                && m.rpc.as_ref().and_then(|r| r.method.as_deref()) == Some("tools/call")
        })
        .unwrap();
    let data = fx.engine.session_message("r", line.seq).unwrap().data;
    let posted = fx
        .mcp
        .requests()
        .into_iter()
        .find(|r| {
            r.method == "POST"
                && serde_json::from_str::<Value>(&r.body).is_ok_and(|v| v["method"] == "tools/call")
        })
        .unwrap();
    assert_eq!(data, posted.body);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_d_history_entry_on_close_with_secrets_masked() {
    let fx = rpc().await;
    let before = fx.history_count().await;
    let mut live = used(&fx).await;
    fx.engine
        .mcp_call(
            "t",
            call(
                McpCallKind::Tool,
                "search_files",
                r#"{"pattern": "*.yaml", "contains": "{{apiKey}}"}"#,
            ),
            &SendContext::default(),
            CancellationToken::new(),
        )
        .await
        .unwrap();
    live.handle.close(None, None).await.unwrap();
    live.closed().await;
    let rpc_lines = live
        .messages()
        .iter()
        .filter(|m| m.kind == MessageKind::Rpc)
        .count();
    let entries = fx.new_entries(before).await;
    assert_eq!(entries.len(), 1, "{entries:?}");
    let e = &entries[0];
    assert!(e.url.starts_with("stdio:node"), "{}", e.url);
    let lines = fx.body_lines(e.id).await;
    let rows = rows(&lines);
    assert_eq!(
        rows.iter().filter(|r| r["kind"] == "rpc").count(),
        rpc_lines
    );
    assert!(rows.iter().any(|r| r["kind"] == "stderr"), "{rows:?}");
    let text = lines.join("\n");
    assert!(text.contains("***"), "{text}");
    assert!(!text.contains(API_KEY), "{text}");
    let entry = fx.engine.history_get(e.id).await.unwrap();
    assert!(!format!("{entry:?}").contains(API_KEY));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_e_http_history_is_the_first_post() {
    let fx = rpc().await;
    let before = fx.history_count().await;
    let mut live = fx.live("t", fx.ids.remote_tools).await;
    live.ready().await;
    live.handle.close(None, None).await.unwrap();
    live.closed().await;
    let e = fx.new_entries(before).await.remove(0);
    let entry = fx.engine.history_get(e.id).await.unwrap();
    let sent = entry.sent.as_ref().unwrap();
    assert_eq!(sent.method, "POST");
    assert_eq!(sent.url, format!("{}/mcp", fx.mcp.base_url));
    // AC-16.e: masked like HTTP history, one rule for every kind.
    let auth = sent_values(sent, "Authorization");
    assert_eq!(auth, ["***"]);
    assert!(!auth[0].contains(API_KEY));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_f_console_entry_per_connect() {
    let fx = rpc().await;
    let before = fx.console().len();
    for tab in ["a", "b"] {
        let mut live = fx.live(tab, fx.ids.local_tools).await;
        live.ready().await;
        live.handle.close(None, None).await.unwrap();
        live.closed().await;
    }
    fx.engine.history_idle().await;
    assert_eq!(fx.console().len(), before + 2);
}
