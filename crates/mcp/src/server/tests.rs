//! Tests of the server dispatcher.

use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use bytes::Bytes;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use super::{
    CallCx, CallError, Dispatcher, HttpIn, HttpOut, LIST_TTL_MS, SUPPORTED_VERSIONS, ServerInfo,
    ToolDef, ToolResult, Tools,
};

const MODERN: &str = "2026-07-28";

/// Fake tools: `echo` answers its arguments, `fail` answers an error result, `wait`
/// waits for the call's cancel; any other name is unknown.
#[derive(Default)]
struct Fake {
    hits: AtomicUsize,
    cancel_seen: AtomicBool,
    clients: Mutex<Vec<String>>,
}

impl Tools for Fake {
    fn list(&self) -> Vec<ToolDef> {
        ["echo", "fail", "wait"]
            .into_iter()
            .map(|name| ToolDef {
                name: name.to_owned(),
                title: format!("{name} title"),
                description: format!("{name} description"),
                input_schema: json!({"type": "object"}),
                output_schema: json!({"type": "object"}),
                annotations: json!({"readOnlyHint": true}),
            })
            .collect()
    }

    fn call(
        &self,
        name: &str,
        args: Value,
        cx: CallCx,
    ) -> super::BoxFuture<'_, Result<ToolResult, CallError>> {
        let name = name.to_owned();
        Box::pin(async move {
            self.hits.fetch_add(1, Ordering::SeqCst);
            self.clients.lock().unwrap().push(cx.client.clone());
            match name.as_str() {
                "echo" => Ok(ToolResult {
                    structured: json!({"echo": args, "line": "a\nb"}),
                    is_error: false,
                }),
                "fail" => Ok(ToolResult {
                    structured: json!({"reason": "nope"}),
                    is_error: true,
                }),
                "wait" => {
                    let fired = tokio::time::timeout(Duration::from_secs(5), cx.cancel.cancelled())
                        .await
                        .is_ok();
                    self.cancel_seen.store(fired, Ordering::SeqCst);
                    Ok(ToolResult {
                        structured: json!({"late": true}),
                        is_error: false,
                    })
                }
                other => Err(CallError::UnknownTool(other.to_owned())),
            }
        })
    }
}

fn dispatcher(fake: &Arc<Fake>) -> Dispatcher {
    Dispatcher::new(
        Arc::clone(fake) as Arc<dyn Tools>,
        ServerInfo {
            name: "sendrook".to_owned(),
            version: "0.1.0".to_owned(),
            instructions: None,
        },
        Box::new(|| "session-1".to_owned()),
    )
}

/// A modern request body: `params` with the modern `_meta`.
fn modern(id: u64, method: &str, mut params: Value) -> Value {
    params["_meta"] = json!({
        "io.modelcontextprotocol/protocolVersion": MODERN,
        "io.modelcontextprotocol/clientInfo": {"name": "Claude Desktop", "version": "1.0"},
        "io.modelcontextprotocol/clientCapabilities": {},
    });
    json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})
}

fn post(headers: &[(&str, &str)], body: &str) -> HttpIn {
    HttpIn {
        method: "POST".to_owned(),
        path: "/mcp".to_owned(),
        headers: headers
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect(),
        body: Bytes::from(body.to_owned()),
    }
}

/// A modern POST with the headers a well-behaved client sends.
fn modern_post(body: &Value) -> HttpIn {
    let method = body["method"].as_str().unwrap_or_default();
    let mut headers = vec![
        ("MCP-Protocol-Version", MODERN),
        ("Mcp-Method", method),
        ("Content-Type", "application/json"),
    ];
    if let Some(name) = body["params"]["name"].as_str() {
        headers.push(("Mcp-Name", name));
    }
    post(&headers, &body.to_string())
}

fn header<'a>(out: &'a HttpOut, name: &str) -> Option<&'a str> {
    out.headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}

fn body(out: &HttpOut) -> Value {
    serde_json::from_slice(&out.body).unwrap()
}

async fn answer(d: &Dispatcher, req: HttpIn) -> HttpOut {
    d.answer_http(req, CancellationToken::new()).await
}

#[tokio::test]
async fn ac03_a_discover_lists_versions_capabilities_and_server() {
    let fake = Arc::new(Fake::default());
    let d = dispatcher(&fake);
    let out = answer(&d, modern_post(&modern(1, "server/discover", json!({})))).await;
    assert_eq!(out.status, 200);
    let v = body(&out);
    assert_eq!(v["jsonrpc"], "2.0");
    assert_eq!(v["id"], 1);
    assert_eq!(v["result"]["supportedVersions"], json!(SUPPORTED_VERSIONS));
    assert_eq!(
        v["result"]["supportedVersions"],
        json!(["2026-07-28", "2025-11-25", "2025-06-18", "2025-03-26"])
    );
    assert!(v["result"]["capabilities"]["tools"].is_object());
    assert_eq!(v["result"]["serverInfo"]["name"], "sendrook");
    assert_eq!(v["result"]["resultType"], "complete");
    assert_eq!(header(&out, "content-type"), Some("application/json"));
    assert!(header(&out, "mcp-session-id").is_none());
    assert_eq!(out.client.as_deref(), Some("Claude Desktop"));
}

#[tokio::test]
async fn ac03_b_tools_list_has_ttl_and_private_cache_scope() {
    let fake = Arc::new(Fake::default());
    let d = dispatcher(&fake);
    let out = answer(&d, modern_post(&modern(2, "tools/list", json!({})))).await;
    assert_eq!(out.status, 200);
    let v = body(&out);
    let result = &v["result"];
    assert!(result["ttlMs"].as_u64().is_some_and(|t| t > 0));
    assert_eq!(result["ttlMs"], LIST_TTL_MS);
    assert_eq!(result["cacheScope"], "private");
    assert_eq!(result["resultType"], "complete");
    let tools = result["tools"].as_array().unwrap();
    let mut names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    names.sort_unstable();
    assert_eq!(names, ["echo", "fail", "wait"]);
}

#[tokio::test]
async fn ac03_c_mcp_name_or_method_unlike_the_body_is_32020() {
    let fake = Arc::new(Fake::default());
    let d = dispatcher(&fake);
    let call = modern(
        3,
        "tools/call",
        json!({"name": "list_workspaces", "arguments": {}}),
    );
    let req = post(
        &[
            ("MCP-Protocol-Version", MODERN),
            ("Mcp-Method", "tools/call"),
            ("Mcp-Name", "get_request"),
        ],
        &call.to_string(),
    );
    let out = answer(&d, req).await;
    assert_eq!(out.status, 400);
    assert_eq!(body(&out)["error"]["code"], -32020);
    assert_eq!(header(&out, "content-type"), Some("application/json"));

    let list = modern(4, "tools/list", json!({}));
    let req = post(
        &[
            ("MCP-Protocol-Version", MODERN),
            ("Mcp-Method", "server/discover"),
        ],
        &list.to_string(),
    );
    let out = answer(&d, req).await;
    assert_eq!(out.status, 400);
    assert_eq!(body(&out)["error"]["code"], -32020);
    assert_eq!(fake.hits.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn ac03_d_unsupported_version_header_is_32022_with_supported_list() {
    let fake = Arc::new(Fake::default());
    let d = dispatcher(&fake);
    let mut req = modern_post(&modern(5, "tools/list", json!({})));
    for (name, value) in &mut req.headers {
        if name == "MCP-Protocol-Version" {
            *value = "2099-01-01".to_owned();
        }
    }
    let out = answer(&d, req).await;
    assert_eq!(out.status, 400);
    let v = body(&out);
    assert_eq!(v["error"]["code"], -32022);
    assert_eq!(v["error"]["data"]["supported"], json!(SUPPORTED_VERSIONS));
    assert_eq!(header(&out, "content-type"), Some("application/json"));
}

#[tokio::test]
async fn ac03_modern_notification_and_response_are_202_without_body() {
    let fake = Arc::new(Fake::default());
    let d = dispatcher(&fake);
    let notification = json!({"jsonrpc": "2.0", "method": "notifications/initialized", "params": {
        "_meta": {"io.modelcontextprotocol/protocolVersion": MODERN}
    }});
    let out = answer(&d, modern_post(&notification)).await;
    assert_eq!(out.status, 202);
    assert!(out.body.is_empty());
    let response = json!({"jsonrpc": "2.0", "id": 5, "result": {}});
    let headers = [
        ("MCP-Protocol-Version", MODERN),
        ("Content-Type", "application/json"),
    ];
    let out = answer(&d, post(&headers, &response.to_string())).await;
    assert_eq!(out.status, 202);
    assert!(out.body.is_empty());
}

#[tokio::test]
async fn ac03_e_unknown_modern_method_is_404_32601() {
    let fake = Arc::new(Fake::default());
    let d = dispatcher(&fake);
    let out = answer(&d, modern_post(&modern(6, "resources/list", json!({})))).await;
    assert_eq!(out.status, 404);
    let v = body(&out);
    assert_eq!(v["error"]["code"], -32601);
    assert_eq!(v["id"], 6);
    assert_eq!(header(&out, "content-type"), Some("application/json"));
}

#[tokio::test]
async fn ac03_f_modern_meta_without_version_header_is_32020() {
    let fake = Arc::new(Fake::default());
    let d = dispatcher(&fake);
    let req = post(
        &[("Mcp-Method", "server/discover")],
        &modern(7, "server/discover", json!({})).to_string(),
    );
    let out = answer(&d, req).await;
    assert_eq!(out.status, 400);
    assert_eq!(body(&out)["error"]["code"], -32020);
}

#[tokio::test]
async fn ac03_g_get_options_delete_without_session_are_405_other_path_404() {
    let fake = Arc::new(Fake::default());
    let d = dispatcher(&fake);
    for method in ["GET", "OPTIONS", "DELETE"] {
        let req = HttpIn {
            method: method.to_owned(),
            path: "/mcp".to_owned(),
            headers: Vec::new(),
            body: Bytes::new(),
        };
        let out = answer(&d, req).await;
        assert_eq!(out.status, 405, "{method}");
        assert_eq!(header(&out, "content-type"), Some("application/json"));
    }
    let mut req = modern_post(&modern(8, "server/discover", json!({})));
    req.path = "/".to_owned();
    let out = answer(&d, req).await;
    assert_eq!(out.status, 404);
}

#[tokio::test]
async fn ac03_h_unknown_session_header_is_ignored_and_never_answered() {
    let fake = Arc::new(Fake::default());
    let d = dispatcher(&fake);
    let mut req = modern_post(&modern(9, "tools/list", json!({})));
    req.headers
        .push(("Mcp-Session-Id".to_owned(), "nobody-knows-me".to_owned()));
    let out = answer(&d, req).await;
    assert_eq!(out.status, 200);
    assert!(body(&out)["result"]["tools"].is_array());
    assert!(header(&out, "mcp-session-id").is_none());
}

#[tokio::test]
async fn ac03_i_ac05_d_tool_result_is_text_of_structured_and_complete() {
    let fake = Arc::new(Fake::default());
    let d = dispatcher(&fake);
    let call = modern(
        10,
        "tools/call",
        json!({"name": "echo", "arguments": {"a": 1}}),
    );
    let out = answer(&d, modern_post(&call)).await;
    assert_eq!(out.status, 200);
    assert_eq!(header(&out, "content-type"), Some("application/json"));
    assert_eq!(out.client.as_deref(), Some("Claude Desktop"));
    let v = body(&out);
    let result = &v["result"];
    assert_eq!(result["resultType"], "complete");
    assert_eq!(
        result["structuredContent"],
        json!({"echo": {"a": 1}, "line": "a\nb"})
    );
    let content = result["content"].as_array().unwrap();
    assert_eq!(content.len(), 1);
    assert_eq!(content[0]["type"], "text");
    let text = content[0]["text"].as_str().unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(text).unwrap(),
        result["structuredContent"]
    );
    assert!(result.get("isError").is_none() || result["isError"] == false);
    assert_eq!(*fake.clients.lock().unwrap(), ["Claude Desktop"]);

    let call = modern(11, "tools/call", json!({"name": "fail", "arguments": {}}));
    let v = body(&answer(&d, modern_post(&call)).await);
    assert_eq!(v["result"]["isError"], true);
    assert_eq!(v["result"]["structuredContent"], json!({"reason": "nope"}));
    assert_eq!(v["result"]["resultType"], "complete");
}

#[tokio::test]
async fn ac05_a_broken_json_is_32700_with_null_id() {
    let fake = Arc::new(Fake::default());
    let d = dispatcher(&fake);
    let out = answer(&d, post(&[("MCP-Protocol-Version", MODERN)], "{")).await;
    assert_eq!(out.status, 200);
    let v = body(&out);
    assert_eq!(v["error"]["code"], -32700);
    assert!(v["id"].is_null());
    assert_eq!(header(&out, "content-type"), Some("application/json"));
}

#[tokio::test]
async fn ac05_b_message_without_method_is_32600() {
    let fake = Arc::new(Fake::default());
    let d = dispatcher(&fake);
    let out = answer(
        &d,
        post(
            &[("MCP-Protocol-Version", MODERN)],
            r#"{"jsonrpc":"2.0","id":1}"#,
        ),
    )
    .await;
    assert_eq!(body(&out)["error"]["code"], -32600);
}

#[tokio::test]
async fn ac05_c_unknown_tool_is_32602_not_an_error_result() {
    let fake = Arc::new(Fake::default());
    let d = dispatcher(&fake);
    let call = modern(
        12,
        "tools/call",
        json!({"name": "drop_db", "arguments": {}}),
    );
    let v = body(&answer(&d, modern_post(&call)).await);
    assert_eq!(v["error"]["code"], -32602);
    assert!(v.get("result").is_none());
}

fn lines(out: &[u8]) -> Vec<Value> {
    let text = std::str::from_utf8(out).unwrap();
    assert!(text.is_empty() || text.ends_with('\n'));
    text.lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

#[tokio::test]
async fn ac06_a_serve_lines_answers_one_object_per_line_and_ends_on_eof() {
    let fake = Arc::new(Fake::default());
    let d = dispatcher(&fake);
    let input = format!(
        "{}\n{}\n{}\n",
        modern(1, "server/discover", json!({})),
        modern(2, "tools/list", json!({})),
        json!({"jsonrpc": "2.0", "method": "notifications/initialized", "params": {
            "_meta": {"io.modelcontextprotocol/protocolVersion": MODERN}
        }}),
    );
    let mut out = Vec::new();
    let served = d
        .serve_lines(input.as_bytes(), &mut out, CancellationToken::new())
        .await;
    assert!(served.is_ok());
    let answers = lines(&out);
    assert_eq!(answers.len(), 2);
    let mut ids: Vec<u64> = answers.iter().map(|a| a["id"].as_u64().unwrap()).collect();
    ids.sort_unstable();
    assert_eq!(ids, [1, 2]);
    for a in &answers {
        assert_eq!(a["jsonrpc"], "2.0");
        assert_eq!(a["result"]["resultType"], "complete");
    }
}

#[tokio::test]
async fn ac06_a_serve_lines_keeps_newlines_inside_strings_escaped() {
    let fake = Arc::new(Fake::default());
    let d = dispatcher(&fake);
    let input = format!(
        "{}\n",
        modern(3, "tools/call", json!({"name": "echo", "arguments": {}}))
    );
    let mut out = Vec::new();
    d.serve_lines(input.as_bytes(), &mut out, CancellationToken::new())
        .await
        .unwrap();
    let answers = lines(&out);
    assert_eq!(answers.len(), 1);
    assert_eq!(answers[0]["id"], 3);
    assert_eq!(answers[0]["result"]["structuredContent"]["line"], "a\nb");
}

#[tokio::test]
async fn ac06_a_serve_lines_never_answers_a_notification_with_an_unsupported_version() {
    let fake = Arc::new(Fake::default());
    let d = dispatcher(&fake);
    let input = format!(
        "{}\n{}\n",
        json!({"jsonrpc": "2.0", "method": "notifications/initialized", "params": {
            "_meta": {"io.modelcontextprotocol/protocolVersion": "2099-01-01"}
        }}),
        json!({"jsonrpc": "2.0", "id": 4, "method": "tools/list", "params": {
            "_meta": {"io.modelcontextprotocol/protocolVersion": "2099-01-01"}
        }}),
    );
    let mut out = Vec::new();
    d.serve_lines(input.as_bytes(), &mut out, CancellationToken::new())
        .await
        .unwrap();
    let answers = lines(&out);
    assert_eq!(answers.len(), 1);
    assert_eq!(answers[0]["id"], 4);
    assert_eq!(answers[0]["error"]["code"], -32022);
}

#[tokio::test]
async fn ac18_a_cancelled_notification_fires_call_cancel_and_drops_its_answer() {
    let fake = Arc::new(Fake::default());
    let d = dispatcher(&fake);
    let cancelled = |id: u64| {
        json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {
            "requestId": id,
            "_meta": {"io.modelcontextprotocol/protocolVersion": MODERN},
        }})
    };
    let input = format!(
        "{}\n{}\n{}\n{}\n",
        modern(7, "tools/call", json!({"name": "wait", "arguments": {}})),
        cancelled(7),
        cancelled(99),
        modern(8, "tools/list", json!({})),
    );
    let mut out = Vec::new();
    let served = tokio::time::timeout(
        Duration::from_secs(10),
        d.serve_lines(input.as_bytes(), &mut out, CancellationToken::new()),
    )
    .await
    .unwrap();
    assert!(served.is_ok());
    assert!(fake.cancel_seen.load(Ordering::SeqCst));
    let answers = lines(&out);
    assert_eq!(answers.len(), 1);
    assert_eq!(answers[0]["id"], 8);
    assert!(answers.iter().all(|a| a["id"] != 7));
}
