//! The JSON-RPC log of MCP sessions, the history entry written when a session closes
//! (stdio: `stdio:<command>` and a JSONL body; HTTP: the first POST), secrets masked, and
//! one console entry per connect.

use std::time::Duration;

use sendrook_engine::CancellationToken;
use sendrook_model::{McpCallKind, MessageDir, MessageKind, RpcInfo, SendContext, SessionMessage};
use serde_json::Value;

use crate::grpc_services::rpc_fx::*;
use crate::mcp_calls::call;

fn rpc_of(m: &SessionMessage) -> &RpcInfo {
    m.rpc
        .as_ref()
        .unwrap_or_else(|| panic!("no rpc info: {m:?}"))
}

fn has_method(m: &SessionMessage, dir: MessageDir, method: &str) -> bool {
    m.kind == MessageKind::Rpc
        && m.dir == dir
        && m.rpc.as_ref().and_then(|r| r.method.as_deref()) == Some(method)
}

/// `Local tools` ready in tab `t`, tools listed, `search_files` called; the log drained.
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

async fn close(live: &mut Live) {
    live.handle.close(None, None).await.unwrap();
    live.closed().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_a_every_line_is_an_rpc_message_initialize_and_its_answer() {
    let fx = rpc().await;
    let live = used(&fx).await;
    let messages = live.messages();
    let init = messages
        .iter()
        .find(|m| has_method(m, MessageDir::Sent, "initialize"))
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
    // Each sent and received JSON-RPC line is one `rpc` message.
    for (m, v) in live
        .rpc_lines(&fx.engine, MessageDir::Sent)
        .into_iter()
        .chain(live.rpc_lines(&fx.engine, MessageDir::Received))
    {
        assert_eq!(v["jsonrpc"], "2.0", "{m:?}");
    }
    assert!(
        messages
            .iter()
            .any(|m| has_method(m, MessageDir::Sent, "tools/list"))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_b_tools_call_carries_its_method_error_answer_its_code() {
    let fx = rpc().await;
    let mut live = used(&fx).await;
    assert!(
        live.messages()
            .iter()
            .any(|m| has_method(m, MessageDir::Sent, "tools/call"))
    );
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
async fn ac16_c_session_message_is_the_line_sent_verbatim() {
    let fx = rpc().await;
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
        .find(|m| has_method(m, MessageDir::Sent, "tools/call"))
        .expect("tools/call logged");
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
async fn ac16_d_stdio_history_on_close_has_every_line_and_masks_secrets() {
    let fx = rpc().await;
    let before = fx.history_count().await;
    let mut live = used(&fx).await;
    // The secret goes out in the arguments and comes back from the env (`FIXTURE_TOKEN`).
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
    let echoed = fx
        .engine
        .mcp_call(
            "t",
            call(
                McpCallKind::Tool,
                "echo_env",
                r#"{"name": "FIXTURE_TOKEN"}"#,
            ),
            &SendContext::default(),
            CancellationToken::new(),
        )
        .await
        .unwrap();
    assert!(
        echoed.result_json.contains(API_KEY),
        "the live result is not masked"
    );
    assert_eq!(
        fx.history_count().await,
        before,
        "no history before the close"
    );
    close(&mut live).await;
    let rpc_lines = live
        .messages()
        .iter()
        .filter(|m| m.kind == MessageKind::Rpc)
        .count();

    let entries = fx.new_entries(before).await;
    assert_eq!(entries.len(), 1, "{entries:?}");
    let e = &entries[0];
    assert!(e.url.starts_with("stdio:node"), "{}", e.url);
    assert!(e.url.contains("files-mcp.mjs"), "{}", e.url);
    assert!(e.url.ends_with("--era legacy"), "{}", e.url);
    let lines = fx.body_lines(e.id).await;
    let rows = rows(&lines);
    assert_eq!(
        rows.iter().filter(|r| r["kind"] == "rpc").count(),
        rpc_lines,
        "{rows:?}"
    );
    assert!(rows.iter().any(|r| r["kind"] == "stderr"), "{rows:?}");
    let text = lines.join("\n");
    assert!(text.contains("***"), "{text}");
    assert!(!text.contains(API_KEY), "{text}");
    let entry = fx.engine.history_get(e.id).await.unwrap();
    assert!(!format!("{entry:?}").contains(API_KEY));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_d_secret_in_the_command_line_is_masked_in_the_url() {
    let line = stdio_command("--era legacy --token {{apiKey}}");
    let fx = rpc_with(|ws, ids| set_command(ws, ids.local_tools, &line)).await;
    let before = fx.history_count().await;
    let mut live = fx.live("t", fx.ids.local_tools).await;
    live.ready().await;
    close(&mut live).await;
    let e = fx.new_entries(before).await.remove(0);
    assert!(e.url.starts_with("stdio:node"), "{}", e.url);
    assert!(e.url.ends_with("--token ***"), "{}", e.url);
    assert!(!e.url.contains(API_KEY), "{}", e.url);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_e_http_history_is_the_first_post_with_bearer_masked() {
    let fx = rpc().await;
    let before = fx.history_count().await;
    let mut live = fx.live("t", fx.ids.remote_tools).await;
    live.ready().await;
    fx.engine.mcp_list("t", McpCallKind::Tool).await.unwrap();
    close(&mut live).await;
    let entries = fx.new_entries(before).await;
    assert_eq!(entries.len(), 1, "{entries:?}");
    let entry = fx.engine.history_get(entries[0].id).await.unwrap();
    let sent = entry.sent.as_ref().expect("the sent request");
    assert_eq!(sent.method, "POST");
    assert_eq!(sent.url, format!("{}/mcp", fx.mcp.base_url));
    // AC-16.e (amended): masked like HTTP history, `***`, no credential.
    let auth = sent_values(sent, "authorization");
    assert_eq!(auth, ["***"]);
    assert!(!auth[0].contains(API_KEY), "{auth:?}");
    assert!(!format!("{entry:?}").contains(API_KEY));
    // The first POST the fixture recorded, whose body is the first JSON-RPC message.
    let first = fx
        .mcp
        .requests()
        .into_iter()
        .find(|r| r.method == "POST")
        .unwrap();
    assert_eq!(sent.url, format!("{}{}", fx.mcp.base_url, first.path));
    let first_sent = live
        .rpc_lines(&fx.engine, MessageDir::Sent)
        .into_iter()
        .next()
        .expect("a sent line")
        .1;
    let first_body: Value = serde_json::from_str(&first.body).unwrap();
    assert_eq!(first_body, first_sent);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_f_one_console_entry_per_connect_of_either_transport() {
    let fx = rpc().await;
    let before = fx.console().len();
    for (tab, id) in [
        ("a", fx.ids.local_tools),
        ("b", fx.ids.remote_tools),
        ("c", fx.ids.local_tools),
    ] {
        let mut live = fx.live(tab, id).await;
        live.ready().await;
        fx.engine.mcp_list(tab, McpCallKind::Tool).await.unwrap();
        close(&mut live).await;
    }
    fx.engine.history_idle().await;
    assert_eq!(fx.console().len(), before + 3);
}
