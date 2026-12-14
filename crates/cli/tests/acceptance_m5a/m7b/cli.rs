//! AC-17: `sendrook send` on gRPC and MCP requests, `sendrook run` skipping them.

use sendrook_model::{McpSpec, McpTransport, RequestKind};
use serde_json::Value;

use super::support::*;

fn json(out: &std::process::Output) -> Value {
    serde_json::from_str(&stdout(out))
        .unwrap_or_else(|e| panic!("{e}: {}\nstderr: {}", stdout(out), stderr(out)))
}

#[test]
fn ac17_a_send_unary_prints_reply_and_status() {
    let fx = Fixture::new();
    let out = fx.send(SAY_HELLO_FILE, &[]);
    let text = stdout(&out);
    assert_eq!(out.status.code(), Some(0), "{text}\n{}", stderr(&out));
    assert!(text.contains(r#""message": "Hello Sendrook""#), "{text}");
    assert!(text.lines().any(|l| l.trim() == "OK (0)"), "{text}");
}

#[test]
fn ac17_b_send_json_document() {
    let fx = Fixture::new();
    let out = fx.send(SAY_HELLO_FILE, &["--format", "json"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let doc = json(&out);
    assert_eq!(doc["schema"], "sendrook.grpc/1");
    assert_eq!(doc["status"]["code"], 0);
    assert_eq!(doc["status"]["name"], "OK");
    assert_eq!(doc["messages"].as_array().unwrap().len(), 1, "{doc}");
    assert!(doc["trailers"].to_string().contains("x-served-by"), "{doc}");
}

#[test]
fn ac17_c_server_stream_prints_three_messages_in_order() {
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
}

#[test]
fn ac17_d_error_status_exits_1() {
    let fx = Fixture::new();
    let file = "collections/rpc/greeter-fail.req.yaml";
    fx.write_request(
        file,
        &grpc_request(
            "Greeter fail",
            "helloworld.Greeter/SayHello",
            r#"{"name":"fail"}"#,
        ),
    );
    let out = fx.send(file, &[]);
    assert_eq!(out.status.code(), Some(1));
    let all = format!("{}{}", stdout(&out), stderr(&out));
    assert!(all.contains("INVALID_ARGUMENT"), "{all}");
    let out = fx.send(file, &["--format", "json"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stdout(&out).contains("INVALID_ARGUMENT"),
        "{}",
        stdout(&out)
    );
}

#[test]
fn ac17_e_bidi_with_empty_message_sends_nothing() {
    let fx = Fixture::new();
    let out = fx.send(CHAT_FILE, &[]);
    let text = stdout(&out);
    assert_eq!(out.status.code(), Some(0), "{text}\n{}", stderr(&out));
    assert!(text.lines().any(|l| l.trim() == "OK (0)"), "{text}");
    assert!(!text.contains("Hello"), "{text}");
    let out = fx.send(CHAT_FILE, &["--format", "json"]);
    assert_eq!(json(&out)["messages"].as_array().unwrap().len(), 0);
}

#[test]
fn ac17_f_stdio_mcp_needs_trust_in_an_unknown_folder() {
    let fx = Fixture::new();
    let (_tmp, copy) = fx.untrusted_copy();
    let out = fx.send_in(&copy, LOCAL_TOOLS_FILE, &[]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("workspace.trust_required"),
        "{}",
        stderr(&out)
    );
    let out = fx.send_in(&copy, LOCAL_TOOLS_FILE, &["--trust"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert!(
        stdout(&out).contains("environments/dev.env.yaml"),
        "{}",
        stdout(&out)
    );
}

#[test]
fn ac17_g_mcp_json_document() {
    let fx = Fixture::new();
    let out = fx.send(LOCAL_TOOLS_FILE, &["--format", "json"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let doc = json(&out);
    assert_eq!(doc["schema"], "sendrook.mcp/1");
    assert_eq!(doc["server"]["name"], "files-mcp");
    assert_eq!(doc["call"]["name"], "search_files");
    assert_eq!(doc["is_error"], false);
}

#[test]
fn ac17_h_tool_error_or_missing_call_exits_1() {
    let fx = Fixture::new();
    let empty = "collections/rpc/empty-pattern.req.yaml";
    let mut r = stdio_request("Empty pattern", "--era legacy");
    r.mcp.as_mut().unwrap().call = Some(search_call(r#"{"pattern": ""}"#));
    fx.write_request(empty, &r);
    let out = fx.send(empty, &[]);
    assert_eq!(out.status.code(), Some(1), "{}", stdout(&out));

    let no_call = "collections/rpc/no-call.req.yaml";
    let mut r = request("No call", RequestKind::Mcp, "");
    r.mcp = Some(McpSpec {
        transport: McpTransport::stdio(format!(
            "node \"{}\" --era legacy",
            sendrook_mcp::fixture::stdio_script().display()
        )),
        call: None,
        extra: Default::default(),
    });
    fx.write_request(no_call, &r);
    let out = fx.send(no_call, &[]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("mcp.call_missing"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn ac17_i_http_mcp_needs_no_trust() {
    let fx = Fixture::new();
    let (_tmp, copy) = fx.untrusted_copy();
    let out = fx.send_in(&copy, REMOTE_TOOLS_FILE, &[]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert!(stdout(&out).contains("environments/dev.env.yaml"));
}

#[test]
fn ac17_j_run_skips_grpc_and_mcp() {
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
    assert_eq!(doc["totals"]["skipped"], 9, "{doc}");
    let mut kinds: Vec<String> = doc["iterations"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|it| it["items"].as_array().unwrap().iter())
        .flat_map(|item| {
            let mut diags: Vec<Value> = item["warnings"].as_array().cloned().unwrap_or_default();
            diags.extend(item["error"].as_object().map(|e| Value::Object(e.clone())));
            diags
        })
        .filter(|d| d["code"] == "run.kind_skipped")
        .map(|d| d["args"]["kind"].as_str().unwrap_or("").to_string())
        .collect();
    kinds.sort();
    let mut want = vec!["grpc".to_string(); 5];
    want.extend(vec!["mcp".to_string(); 4]);
    assert_eq!(kinds, want, "{doc}");
    assert!(fx.grpc.calls().is_empty());
    assert!(fx.mcp.requests().is_empty());
}
