//! `sendrook send` on `kind: grpc|mcp` requests (text and `--format json`, exit codes,
//! `--trust`) and `sendrook run` skipping them, black-box through the binary.
//!
//! Fixture: the `rpc-api` workspace of the CLI acceptance suite (gRPC fixture server,
//! MCP stdio script and MCP HTTP fixture), shared as is, not copied.
//!
//! CLI contract: text = each message as pretty JSON, then the line `<NAME> (<code>)`;
//! MCP = `result_json`, then the line `isError: <bool>`; exit 0 = OK / `is_error false`,
//! 1 = status ≠ 0, `is_error true`, setup error.

use std::process::Output;

use sendrook_model::{McpSpec, McpTransport, RequestKind};
use serde_json::Value;

/// The `rpc-api` workspace, shared with the acceptance suite.
#[path = "../acceptance_m5a/m7b/support.rs"]
mod rpc;

use rpc::{
    CHAT_FILE, Fixture, LOCAL_TOOLS_FILE, REMOTE_TOOLS_FILE, SAY_HELLO_FILE, SAY_HELLO_STREAM_FILE,
    grpc_request, request, search_call, stderr, stdio_request, stdout,
};

fn json(out: &Output) -> Value {
    serde_json::from_str(&stdout(out))
        .unwrap_or_else(|e| panic!("{e}: {}\nstderr: {}", stdout(out), stderr(out)))
}

/// Index of the first stdout line equal (trimmed) to `line`.
fn line_at(text: &str, line: &str) -> Option<usize> {
    text.lines().position(|l| l.trim() == line)
}

/// A `SayHello` request with message `{"name":"fail"}` (fixture: status 3).
fn write_fail(fx: &Fixture) -> &'static str {
    let file = "collections/rpc/greeter-fail.req.yaml";
    let r = grpc_request(
        "Greeter fail",
        "helloworld.Greeter/SayHello",
        r#"{"name":"fail"}"#,
    );
    fx.write_request(file, &r);
    file
}

#[test]
fn ac17_a_unary_text_prints_pretty_reply_then_status_line() {
    let fx = Fixture::new();
    let out = fx.send(SAY_HELLO_FILE, &[]);
    let text = stdout(&out);
    assert_eq!(out.status.code(), Some(0), "{text}\n{}", stderr(&out));
    let reply = text
        .find(r#""message": "Hello Sendrook""#)
        .unwrap_or_else(|| panic!("no pretty reply: {text}"));
    let status = line_at(&text, "OK (0)").unwrap_or_else(|| panic!("no status: {text}"));
    let reply_line = text[..reply].lines().count();
    assert!(reply_line <= status, "status line before the reply: {text}");
}

#[test]
fn ac17_b_unary_json_document() {
    let fx = Fixture::new();
    let out = fx.send(SAY_HELLO_FILE, &["--format", "json"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let doc = json(&out);
    assert_eq!(doc["schema"], "sendrook.grpc/1", "{doc}");
    assert_eq!(doc["status"]["code"], 0, "{doc}");
    assert_eq!(doc["status"]["name"], "OK", "{doc}");
    let messages = doc["messages"].as_array().expect("messages array");
    assert_eq!(messages.len(), 1, "{doc}");
    assert!(messages[0].to_string().contains("Hello Sendrook"), "{doc}");
    assert!(doc["trailers"].is_array(), "{doc}");
    assert!(doc["trailers"].to_string().contains("x-served-by"), "{doc}");
}

#[test]
fn ac17_c_server_stream_prints_three_messages_in_order_then_status() {
    let fx = Fixture::new();
    let out = fx.send(SAY_HELLO_STREAM_FILE, &[]);
    let text = stdout(&out);
    assert_eq!(out.status.code(), Some(0), "{text}\n{}", stderr(&out));
    let at: Vec<usize> = (1..=3)
        .map(|i| {
            text.find(&format!("Hello Sendrook ({i})"))
                .unwrap_or_else(|| panic!("no message {i}: {text}"))
        })
        .collect();
    assert!(at[0] < at[1] && at[1] < at[2], "{text}");
    let status = line_at(&text, "OK (0)").unwrap_or_else(|| panic!("no status: {text}"));
    assert!(text[..at[2]].lines().count() <= status, "{text}");

    let out = fx.send(SAY_HELLO_STREAM_FILE, &["--format", "json"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let doc = json(&out);
    let messages = doc["messages"].as_array().expect("messages array");
    assert_eq!(messages.len(), 3, "{doc}");
    for (i, m) in messages.iter().enumerate() {
        let want = format!("Hello Sendrook ({})", i + 1);
        assert!(m.to_string().contains(&want), "{doc}");
    }
}

#[test]
fn ac17_d_error_status_exits_1_with_invalid_argument() {
    let fx = Fixture::new();
    let file = write_fail(&fx);
    let out = fx.send(file, &[]);
    assert_eq!(out.status.code(), Some(1), "{}", stdout(&out));
    // Text status line `<NAME> (<code>)`: the fixture answers status 3.
    let all = format!("{}\n{}", stdout(&out), stderr(&out));
    assert!(line_at(&all, "INVALID_ARGUMENT (3)").is_some(), "{all}");

    let out = fx.send(file, &["--format", "json"]);
    assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
    let doc = json(&out);
    assert_eq!(doc["schema"], "sendrook.grpc/1", "{doc}");
    assert_eq!(doc["status"]["code"], 3, "{doc}");
    assert_eq!(doc["status"]["name"], "INVALID_ARGUMENT", "{doc}");
}

#[test]
fn ac17_e_bidi_with_empty_message_sends_nothing_and_ends_ok() {
    let fx = Fixture::new();
    let out = fx.send(CHAT_FILE, &[]);
    let text = stdout(&out);
    assert_eq!(out.status.code(), Some(0), "{text}\n{}", stderr(&out));
    assert!(line_at(&text, "OK (0)").is_some(), "{text}");
    assert!(!text.contains("Hello"), "{text}");

    let out = fx.send(CHAT_FILE, &["--format", "json"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let doc = json(&out);
    assert_eq!(doc["messages"].as_array().map(Vec::len), Some(0), "{doc}");
    assert_eq!(doc["status"]["name"], "OK", "{doc}");
    let chat: Vec<_> = (fx.grpc.calls().into_iter())
        .filter(|c| c.path.ends_with("/Chat"))
        .collect();
    assert!(!chat.is_empty(), "Chat never called");
    assert!(chat.iter().all(|c| c.messages.is_empty()), "sent a message");
}

#[test]
fn ac17_f_stdio_mcp_in_an_untrusted_copy_needs_trust() {
    let fx = Fixture::new();
    let (_tmp, copy) = fx.untrusted_copy();
    let out = fx.send_in(&copy, LOCAL_TOOLS_FILE, &[]);
    assert_eq!(out.status.code(), Some(1), "{}", stdout(&out));
    assert!(
        stderr(&out).contains("workspace.trust_required"),
        "{}",
        stderr(&out)
    );

    let out = fx.send_in(&copy, LOCAL_TOOLS_FILE, &["--trust"]);
    let text = stdout(&out);
    assert_eq!(out.status.code(), Some(0), "{text}\n{}", stderr(&out));
    let found = text
        .find("environments/dev.env.yaml")
        .unwrap_or_else(|| panic!("no result_json: {text}"));
    let flag = line_at(&text, "isError: false").unwrap_or_else(|| panic!("{text}"));
    assert!(text[..found].lines().count() <= flag, "{text}");
}

#[test]
fn ac17_g_mcp_json_document() {
    let fx = Fixture::new();
    let out = fx.send(LOCAL_TOOLS_FILE, &["--format", "json"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let doc = json(&out);
    assert_eq!(doc["schema"], "sendrook.mcp/1", "{doc}");
    assert_eq!(doc["server"]["name"], "files-mcp", "{doc}");
    assert_eq!(doc["call"]["name"], "search_files", "{doc}");
    assert_eq!(doc["is_error"], false, "{doc}");
    assert!(doc["result"].is_object(), "{doc}");
    assert!(
        doc["result"]
            .to_string()
            .contains("environments/dev.env.yaml"),
        "{doc}"
    );
}

#[test]
fn ac17_h_tool_error_exits_1() {
    let fx = Fixture::new();
    let file = "collections/rpc/empty-pattern.req.yaml";
    let mut r = stdio_request("Empty pattern", "--era legacy");
    r.mcp.as_mut().unwrap().call = Some(search_call(r#"{"pattern": ""}"#));
    fx.write_request(file, &r);

    let out = fx.send(file, &[]);
    let text = stdout(&out);
    assert_eq!(out.status.code(), Some(1), "{text}\n{}", stderr(&out));
    assert!(line_at(&text, "isError: true").is_some(), "{text}");

    let out = fx.send(file, &["--format", "json"]);
    assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
    let doc = json(&out);
    assert_eq!(doc["schema"], "sendrook.mcp/1", "{doc}");
    assert_eq!(doc["is_error"], true, "{doc}");
}

#[test]
fn ac17_h_mcp_without_call_exits_1_with_call_missing() {
    let fx = Fixture::new();
    let file = "collections/rpc/no-call.req.yaml";
    let mut r = request("No call", RequestKind::Mcp, "");
    r.mcp = Some(McpSpec {
        transport: McpTransport::stdio(format!(
            "node \"{}\" --era legacy",
            sendrook_mcp::fixture::stdio_script().display()
        )),
        call: None,
        extra: Default::default(),
    });
    fx.write_request(file, &r);
    let out = fx.send(file, &[]);
    assert_eq!(out.status.code(), Some(1), "{}", stdout(&out));
    assert!(
        stderr(&out).contains("mcp.call_missing"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn ac17_i_http_mcp_runs_without_trust() {
    let fx = Fixture::new();
    let (_tmp, copy) = fx.untrusted_copy();
    let out = fx.send_in(&copy, REMOTE_TOOLS_FILE, &[]);
    let text = stdout(&out);
    assert_eq!(out.status.code(), Some(0), "{text}\n{}", stderr(&out));
    assert!(text.contains("environments/dev.env.yaml"), "{text}");
    assert!(line_at(&text, "isError: false").is_some(), "{text}");
    assert!(!fx.mcp.requests().is_empty(), "MCP HTTP fixture never hit");
}

#[test]
fn ac17_j_run_skips_every_grpc_and_mcp_request() {
    let fx = Fixture::new();
    let out = fx
        .sendrook()
        .current_dir(&fx.root)
        .arg("run")
        .arg(fx.root.join("collections/rpc"))
        .args(["--env", "Local", "--format", "json"])
        .output()
        .unwrap();
    let doc = json(&out);
    // The `rpc-api` collection `RPC` holds 5 gRPC and 4 MCP requests ("Fixture chung").
    assert_eq!(doc["totals"]["skipped"], 9, "{doc}");
    let mut kinds: Vec<String> = (doc["iterations"].as_array().expect("iterations").iter())
        .flat_map(|it| it["items"].as_array().cloned().unwrap_or_default())
        .flat_map(|item| {
            let mut diags = item["warnings"].as_array().cloned().unwrap_or_default();
            diags.extend(item["error"].as_object().map(|e| Value::Object(e.clone())));
            diags
        })
        .filter(|d| d["code"] == "run.kind_skipped")
        .map(|d| d["args"]["kind"].as_str().unwrap_or_default().to_string())
        .collect();
    kinds.sort();
    let mut want = vec!["grpc".to_string(); 5];
    want.extend(vec!["mcp".to_string(); 4]);
    assert_eq!(kinds, want, "{doc}");
    assert!(fx.grpc.calls().is_empty(), "a gRPC call was sent");
    assert!(fx.mcp.requests().is_empty(), "an MCP request was sent");
}
