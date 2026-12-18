//! Tests of legacy-era sessions.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use bytes::Bytes;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use crate::server::{
    BoxFuture, CallCx, CallError, Dispatcher, HttpIn, HttpOut, MAX_SESSIONS, ServerInfo, ToolDef,
    ToolResult, Tools,
};

const CLIENT: &str = "Old Client";

/// One tool, `echo`, answering its arguments; any other name is unknown.
struct Echo;

impl Tools for Echo {
    fn list(&self) -> Vec<ToolDef> {
        vec![ToolDef {
            name: "echo".to_owned(),
            title: "Echo".to_owned(),
            description: "Echoes".to_owned(),
            input_schema: json!({"type": "object"}),
            output_schema: json!({"type": "object"}),
            annotations: json!({}),
        }]
    }

    fn call(
        &self,
        name: &str,
        args: Value,
        _cx: CallCx,
    ) -> BoxFuture<'_, Result<ToolResult, CallError>> {
        let name = name.to_owned();
        Box::pin(async move {
            match name.as_str() {
                "echo" => Ok(ToolResult {
                    structured: json!({"echo": args}),
                    is_error: false,
                }),
                other => Err(CallError::UnknownTool(other.to_owned())),
            }
        })
    }
}

/// A dispatcher whose session ids are `s1`, `s2`, ….
fn dispatcher() -> Dispatcher {
    let counter = AtomicUsize::new(0);
    Dispatcher::new(
        Arc::new(Echo),
        ServerInfo {
            name: "sendrook".to_owned(),
            version: "0.1.0".to_owned(),
            instructions: None,
        },
        Box::new(move || format!("s{}", counter.fetch_add(1, Ordering::SeqCst) + 1)),
    )
}

fn rpc(id: u64, method: &str, params: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})
}

fn init_body(version: &str) -> Value {
    rpc(
        1,
        "initialize",
        json!({"protocolVersion": version, "capabilities": {},
            "clientInfo": {"name": CLIENT, "version": "1"}}),
    )
}

fn call_body(id: u64) -> Value {
    rpc(
        id,
        "tools/call",
        json!({"name": "echo", "arguments": {"a": 1}}),
    )
}

fn request(method: &str, headers: &[(&str, &str)], body: &str) -> HttpIn {
    HttpIn {
        method: method.to_owned(),
        path: "/mcp".to_owned(),
        headers: headers
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect(),
        body: Bytes::from(body.to_owned()),
    }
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

async fn send(d: &Dispatcher, req: HttpIn) -> HttpOut {
    d.answer_http(req, CancellationToken::new()).await
}

/// `body` in session `sid` with version header `version`.
async fn in_session(d: &Dispatcher, sid: &str, version: &str, body: &Value) -> HttpOut {
    let headers = [("Mcp-Session-Id", sid), ("MCP-Protocol-Version", version)];
    send(d, request("POST", &headers, &body.to_string())).await
}

/// Opens a session of `version`: the session id.
async fn open(d: &Dispatcher, version: &str) -> String {
    let out = send(d, request("POST", &[], &init_body(version).to_string())).await;
    assert_eq!(out.status, 200);
    header(&out, "mcp-session-id").unwrap().to_owned()
}

#[tokio::test]
async fn ac04_a_initialize_negotiates_version_and_describes_server() {
    let d = dispatcher();
    for (asked, given) in [
        ("2025-11-25", "2025-11-25"),
        ("2025-06-18", "2025-06-18"),
        ("2025-03-26", "2025-03-26"),
        ("2024-11-05", "2025-11-25"),
        ("1999-01-01", "2025-11-25"),
    ] {
        let out = send(&d, request("POST", &[], &init_body(asked).to_string())).await;
        assert_eq!(out.status, 200, "{asked}");
        let v = body(&out);
        assert_eq!(v["id"], 1);
        assert_eq!(v["result"]["protocolVersion"], given, "{asked}");
        assert!(v["result"]["capabilities"]["tools"].is_object());
        assert_eq!(v["result"]["serverInfo"]["name"], "sendrook");
        assert_eq!(out.client.as_deref(), Some(CLIENT));
    }
}

#[tokio::test]
async fn ac04_b_session_id_is_what_the_generator_returns() {
    let d = dispatcher();
    for want in ["s1", "s2"] {
        let out = send(
            &d,
            request("POST", &[], &init_body("2025-06-18").to_string()),
        )
        .await;
        assert_eq!(header(&out, "mcp-session-id"), Some(want));
    }
}

#[tokio::test]
async fn ac04_c_no_session_is_400_unknown_session_is_404() {
    let d = dispatcher();
    let list = rpc(2, "tools/list", json!({}));
    let headers = [("MCP-Protocol-Version", "2025-06-18")];
    let out = send(&d, request("POST", &headers, &list.to_string())).await;
    assert_eq!(out.status, 400);
    let out = send(&d, request("POST", &[], &list.to_string())).await;
    assert_eq!(out.status, 400);
    let out = in_session(&d, "nobody", "2025-06-18", &list).await;
    assert_eq!(out.status, 404);
}

#[tokio::test]
async fn ac04_d_delete_ends_the_session() {
    let d = dispatcher();
    let s1 = open(&d, "2025-06-18").await;
    let headers = [
        ("Mcp-Session-Id", s1.as_str()),
        ("MCP-Protocol-Version", "2025-06-18"),
    ];
    let out = send(&d, request("DELETE", &headers, "")).await;
    assert_eq!(out.status, 204);
    assert!(out.body.is_empty());
    let out = in_session(&d, &s1, "2025-06-18", &rpc(2, "tools/list", json!({}))).await;
    assert_eq!(out.status, 404);
}

#[tokio::test]
async fn ac04_d_second_delete_of_an_ended_session_is_404() {
    let d = dispatcher();
    let s1 = open(&d, "2025-06-18").await;
    let headers = [
        ("Mcp-Session-Id", s1.as_str()),
        ("MCP-Protocol-Version", "2025-06-18"),
    ];
    let out = send(&d, request("DELETE", &headers, "")).await;
    assert_eq!(out.status, 204);
    let out = send(&d, request("DELETE", &headers, "")).await;
    assert_eq!(out.status, 404);
}

#[tokio::test]
async fn ac04_e_notification_and_response_are_202_without_body() {
    let d = dispatcher();
    let s1 = open(&d, "2025-06-18").await;
    for message in [
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        json!({"jsonrpc": "2.0", "id": 5, "result": {}}),
    ] {
        let out = in_session(&d, &s1, "2025-06-18", &message).await;
        assert_eq!(out.status, 202, "{message}");
        assert!(out.body.is_empty(), "{message}");
    }
}

#[tokio::test]
async fn ac04_f_ping_in_session_is_empty_object() {
    let d = dispatcher();
    let s1 = open(&d, "2025-06-18").await;
    let out = in_session(&d, &s1, "2025-06-18", &rpc(3, "ping", json!({}))).await;
    assert_eq!(out.status, 200);
    let v = body(&out);
    assert_eq!(v["id"], 3);
    assert_eq!(v["result"], json!({}));
}

#[tokio::test]
async fn ac04_g_batch_only_in_a_2025_03_26_session() {
    let d = dispatcher();
    let batch = json!([
        rpc(1, "tools/list", json!({})),
        rpc(2, "tools/list", json!({}))
    ]);
    let old = open(&d, "2025-03-26").await;
    let out = in_session(&d, &old, "2025-03-26", &batch).await;
    assert_eq!(out.status, 200);
    let v = body(&out);
    let ids: Vec<&Value> = v
        .as_array()
        .unwrap()
        .iter()
        .map(|answer| &answer["id"])
        .collect();
    assert_eq!(ids, [&json!(1), &json!(2)]);

    let new = open(&d, "2025-11-25").await;
    let v = body(&in_session(&d, &new, "2025-11-25", &batch).await);
    assert!(v.is_object(), "{v}");
    assert_eq!(v["error"]["code"], -32600);
}

#[tokio::test]
async fn ac04_h_keeps_at_most_32_sessions_dropping_the_oldest() {
    assert_eq!(MAX_SESSIONS, 32);
    let d = dispatcher();
    let mut ids = Vec::new();
    for _ in 0..=MAX_SESSIONS {
        ids.push(open(&d, "2025-06-18").await);
    }
    let list = rpc(2, "tools/list", json!({}));
    let first = in_session(&d, &ids[0], "2025-06-18", &list).await;
    assert_eq!(first.status, 404);
    let last = in_session(&d, &ids[MAX_SESSIONS], "2025-06-18", &list).await;
    assert_eq!(last.status, 200);
    assert!(body(&last)["result"]["tools"].is_array());
}

#[tokio::test]
async fn ac04_i_sessions_belong_to_one_dispatcher() {
    let (d1, d2) = (dispatcher(), dispatcher());
    let s1 = open(&d1, "2025-06-18").await;
    let list = rpc(2, "tools/list", json!({}));
    assert_eq!(in_session(&d1, &s1, "2025-06-18", &list).await.status, 200);
    assert_eq!(in_session(&d2, &s1, "2025-06-18", &list).await.status, 404);
}

#[tokio::test]
async fn ac04_j_unsupported_header_is_400_missing_header_means_2025_03_26() {
    let d = dispatcher();
    let s = open(&d, "2025-11-25").await;
    let out = in_session(&d, &s, "2099-01-01", &call_body(4)).await;
    assert_eq!(out.status, 400);
    let headers = [("Mcp-Session-Id", s.as_str())];
    let out = send(&d, request("POST", &headers, &call_body(5).to_string())).await;
    assert_eq!(out.status, 200);
    let result = &body(&out)["result"];
    assert!(result.get("structuredContent").is_none(), "{result}");
    assert!(result["content"][0]["text"].is_string(), "{result}");
}

#[tokio::test]
async fn ac05_e_structured_content_only_from_2025_06_18() {
    let d = dispatcher();
    let old = open(&d, "2025-03-26").await;
    let result = body(&in_session(&d, &old, "2025-03-26", &call_body(6)).await)["result"].clone();
    assert!(result.get("structuredContent").is_none(), "{result}");
    let text = result["content"][0]["text"].as_str().unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(text).unwrap(),
        json!({"echo": {"a": 1}})
    );

    let new = open(&d, "2025-06-18").await;
    let result = body(&in_session(&d, &new, "2025-06-18", &call_body(7)).await)["result"].clone();
    assert_eq!(result["structuredContent"], json!({"echo": {"a": 1}}));
}

/// Serves `messages`, one per line, and returns the answer lines.
async fn serve(d: &Dispatcher, messages: &[Value]) -> Vec<Value> {
    let input: String = messages.iter().map(|m| format!("{m}\n")).collect();
    let mut out = Vec::new();
    d.serve_lines(input.as_bytes(), &mut out, CancellationToken::new())
        .await
        .unwrap();
    String::from_utf8(out)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

fn script(version: &str) -> Vec<Value> {
    vec![
        init_body(version),
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        rpc(2, "tools/list", json!({})),
        call_body(3),
    ]
}

#[tokio::test]
async fn ac06_c_serve_lines_legacy_is_one_implicit_session() {
    let d = dispatcher();
    let v = serve(&d, &script("2025-06-18")).await;
    assert_eq!(v.len(), 3, "{v:?}");
    assert_eq!(v[0]["result"]["protocolVersion"], "2025-06-18");
    assert!(v[1]["result"]["tools"].is_array());
    assert_eq!(
        v[2]["result"]["structuredContent"],
        json!({"echo": {"a": 1}})
    );

    let mut old = script("2025-03-26");
    old.push(json!([
        rpc(5, "tools/list", json!({})),
        rpc(6, "tools/list", json!({}))
    ]));
    let v = serve(&d, &old).await;
    assert_eq!(v.len(), 4, "{v:?}");
    assert!(
        v[2]["result"].get("structuredContent").is_none(),
        "{}",
        v[2]
    );
    let ids: Vec<&Value> = v[3]
        .as_array()
        .unwrap()
        .iter()
        .map(|answer| &answer["id"])
        .collect();
    assert_eq!(ids, [&json!(5), &json!(6)]);
}
