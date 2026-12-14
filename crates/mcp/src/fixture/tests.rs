use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::{http, stdio_script};

const WAIT: Duration = Duration::from_secs(5);

/// `files-mcp.mjs` driven with raw JSON lines.
struct Script {
    child: Child,
    stdin: ChildStdin,
    stdout: Receiver<Value>,
    stderr: Receiver<String>,
}

impl Script {
    fn spawn(args: &[&str]) -> Script {
        let mut child = Command::new("node")
            .arg(stdio_script())
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("node runs files-mcp.mjs");
        let stdin = child.stdin.take().expect("stdin");
        let stdout = {
            let (send, receive) = mpsc::channel();
            let reader = BufReader::new(child.stdout.take().expect("stdout"));
            thread::spawn(move || {
                for line in reader.lines().map_while(Result::ok) {
                    let value = serde_json::from_str(&line).expect("stdout line is JSON");
                    if send.send(value).is_err() {
                        return;
                    }
                }
            });
            receive
        };
        let stderr = {
            let (send, receive) = mpsc::channel();
            let reader = BufReader::new(child.stderr.take().expect("stderr"));
            thread::spawn(move || {
                for line in reader.lines().map_while(Result::ok) {
                    if send.send(line).is_err() {
                        return;
                    }
                }
            });
            receive
        };
        let script = Script {
            child,
            stdin,
            stdout,
            stderr,
        };
        assert_eq!(script.stderr_line(), "files-mcp ready");
        script
    }

    fn send(&mut self, message: Value) {
        writeln!(self.stdin, "{message}").expect("write stdin");
    }

    fn receive(&self) -> Value {
        self.stdout.recv_timeout(WAIT).expect("a stdout line")
    }

    fn request(&mut self, id: i64, method: &str, params: Value) -> Value {
        self.send(json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        let answer = self.receive();
        assert_eq!(answer["id"], id, "{answer}");
        answer
    }

    fn stderr_line(&self) -> String {
        self.stderr.recv_timeout(WAIT).expect("a stderr line")
    }
}

impl Drop for Script {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn meta() -> Value {
    json!({"io.modelcontextprotocol/protocolVersion": "2026-07-28"})
}

fn names(tools: &Value) -> Vec<&str> {
    tools
        .as_array()
        .expect("tools")
        .iter()
        .map(|tool| tool["name"].as_str().expect("name"))
        .collect()
}

#[test]
fn stdio_legacy_handshake_then_ping_and_sampling_from_the_server() {
    let mut script = Script::spawn(&["--era", "legacy"]);
    let probe = script.request(1, "server/discover", json!({}));
    assert_eq!(probe["error"]["code"], -32601);
    let init = script.request(
        2,
        "initialize",
        json!({"protocolVersion": "2025-11-25", "capabilities": {}}),
    );
    assert_eq!(
        init["result"],
        json!({"protocolVersion": "2025-11-25", "serverInfo": {"name": "files-mcp", "version": "1.0.0"},
               "capabilities": {"tools": {}, "resources": {}, "prompts": {}}})
    );

    script.send(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
    let ping = script.receive();
    assert_eq!(
        (ping["id"].as_str(), ping["method"].as_str()),
        (Some("s1"), Some("ping"))
    );
    let sampling = script.receive();
    assert_eq!(
        (sampling["id"].as_str(), sampling["method"].as_str()),
        (Some("s2"), Some("sampling/createMessage"))
    );
    script.send(json!({"jsonrpc": "2.0", "id": "s1", "result": {}}));
    script.send(json!({"jsonrpc": "2.0", "id": "s2", "error": {"code": -32601, "message": "no"}}));
    assert_eq!(script.stderr_line(), "client answered s1 {}");
    assert!(
        script
            .stderr_line()
            .starts_with("client answered s2 {\"code\":-32601")
    );
}

#[test]
fn stdio_lists_two_pages_and_answers_tools_resources_prompts() {
    let mut script = Script::spawn(&["--era", "legacy"]);
    let first = script.request(1, "tools/list", json!({}));
    assert_eq!(
        names(&first["result"]["tools"]),
        ["read_file", "search_files", "write_file", "list_dir"]
    );
    assert_eq!(first["result"]["nextCursor"], "p2");
    assert_eq!(
        first["result"]["tools"][0]["annotations"]["readOnlyHint"],
        true
    );
    assert_eq!(
        first["result"]["tools"][2]["annotations"]["destructiveHint"],
        true
    );
    assert_eq!(
        first["result"]["tools"][1]["inputSchema"],
        json!({"type": "object", "properties": {"pattern": {"type": "string"}, "contains": {"type": "string"},
               "limit": {"type": "integer", "default": 20}}, "required": ["pattern"]})
    );
    let second = script.request(2, "tools/list", json!({"cursor": "p2"}));
    assert_eq!(names(&second["result"]["tools"]), ["echo_env", "slow"]);
    assert!(second["result"].get("nextCursor").is_none());

    let found = script.request(
        3,
        "tools/call",
        json!({"name": "search_files", "arguments": {"pattern": "*.yaml"}}),
    );
    assert_eq!(
        found["result"],
        json!({"content": [{"type": "text", "text": "environments/dev.env.yaml\nenvironments/prod.env.yaml"}],
               "isError": false})
    );
    let empty = script.request(
        4,
        "tools/call",
        json!({"name": "search_files", "arguments": {"pattern": ""}}),
    );
    assert_eq!(empty["result"]["isError"], true);
    assert_eq!(empty["result"]["content"][0]["text"], "pattern is empty");
    let unknown = script.request(5, "tools/call", json!({"name": "nope", "arguments": {}}));
    assert_eq!(
        unknown["error"],
        json!({"code": -32602, "message": "Unknown tool"})
    );
    let env = script.request(
        6,
        "tools/call",
        json!({"name": "echo_env", "arguments": {"name": "SENDROOK_NOT_SET"}}),
    );
    assert_eq!(env["result"]["content"][0]["text"], "<unset>");

    let resources = script.request(7, "resources/list", json!({}));
    assert_eq!(
        resources["result"]["resources"].as_array().map(Vec::len),
        Some(3)
    );
    let readme = script.request(
        8,
        "resources/read",
        json!({"uri": "file:///fixtures/readme.md"}),
    );
    assert!(
        readme["result"]["contents"][0]["text"]
            .as_str()
            .expect("text")
            .contains("# Fixtures")
    );
    let logo = script.request(
        9,
        "resources/read",
        json!({"uri": "file:///fixtures/logo.png"}),
    );
    assert!(logo["result"]["contents"][0]["blob"].is_string());

    let prompts = script.request(10, "prompts/list", json!({}));
    assert_eq!(
        names(&prompts["result"]["prompts"]),
        ["summarize", "review"]
    );
    let summary = script.request(
        11,
        "prompts/get",
        json!({"name": "summarize", "arguments": {"topic": "Sendrook"}}),
    );
    assert_eq!(
        summary["result"]["messages"][0]["content"]["text"],
        "Summarize Sendrook"
    );
}

#[test]
fn stdio_modern_needs_the_version_meta_and_asks_for_input_on_write() {
    let mut script = Script::spawn(&["--era", "modern"]);
    let bare = script.request(1, "server/discover", json!({}));
    assert_eq!(bare["error"]["code"], -32022);
    let discover = script.request(2, "server/discover", json!({"_meta": meta()}));
    assert_eq!(
        discover["result"],
        json!({"supportedVersions": ["2026-07-28"], "serverInfo": {"name": "files-mcp", "version": "1.0.0"},
               "capabilities": {"tools": {}, "resources": {}, "prompts": {}}})
    );
    let write = script.request(
        3,
        "tools/call",
        json!({"name": "write_file", "arguments": {}, "_meta": meta()}),
    );
    assert_eq!(
        write["result"],
        json!({"resultType": "input_required", "inputRequests": {"confirm": {"method": "elicitation/create"}}})
    );
}

#[test]
fn stdio_slow_reports_progress_and_stops_on_cancel() {
    let mut script = Script::spawn(&["--era", "legacy"]);
    script.send(json!({"jsonrpc": "2.0", "id": 7, "method": "tools/call",
                       "params": {"name": "slow", "arguments": {}, "_meta": {"progressToken": "p-7"}}}));
    let progress = script.receive();
    assert_eq!(progress["method"], "notifications/progress");
    assert_eq!(progress["params"]["progressToken"], "p-7");
    script.send(
        json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": 7}}),
    );
    assert_eq!(script.stderr_line(), "cancelled 7");
    // Lines already in flight may still be progress; then the ping answer, and nothing after.
    script.send(json!({"jsonrpc": "2.0", "id": 8, "method": "ping"}));
    loop {
        let line = script.receive();
        if line["id"] == 8 {
            break;
        }
        assert_eq!(line["method"], "notifications/progress", "{line}");
    }
    assert!(
        script
            .stdout
            .recv_timeout(Duration::from_millis(600))
            .is_err(),
        "progress stopped"
    );
}

#[test]
fn stdio_probe_variants_and_version_override() {
    let mut rejecting = Script::spawn(&["--era", "legacy-32602"]);
    assert_eq!(
        rejecting.request(1, "server/discover", json!({}))["error"]["code"],
        -32602
    );
    assert!(rejecting.request(2, "initialize", json!({}))["result"].is_object());

    let mut silent = Script::spawn(&["--era", "legacy-silent"]);
    silent.send(json!({"jsonrpc": "2.0", "id": 1, "method": "server/discover", "params": {}}));
    // The probe gets no answer: the next line answers the ping sent after it.
    assert_eq!(silent.request(2, "ping", json!({}))["result"], json!({}));

    let mut old = Script::spawn(&["--era", "legacy", "--version", "2024-11-05"]);
    assert_eq!(
        old.request(1, "initialize", json!({}))["result"]["protocolVersion"],
        "2024-11-05"
    );
}

#[test]
fn stdio_endless_pages_never_end() {
    let mut script = Script::spawn(&["--era", "legacy", "--endless-pages"]);
    let mut cursor = Value::Null;
    let mut seen = Vec::new();
    for id in 1..=3 {
        let page = script.request(id, "tools/list", json!({"cursor": cursor}));
        seen.extend(
            names(&page["result"]["tools"])
                .into_iter()
                .map(str::to_owned),
        );
        cursor = page["result"]["nextCursor"].clone();
        assert!(cursor.is_string());
    }
    assert_eq!(seen, ["t1", "t2", "t3"]);
}

/// A raw HTTP/1.1 exchange: status, lowercase headers, body.
fn exchange(
    base: &str,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &str,
) -> (u16, Vec<(String, String)>, String) {
    let addr = base.strip_prefix("http://").expect("http base");
    let mut stream = TcpStream::connect(addr).expect("connect");
    let mut request = format!(
        "{method} {path} HTTP/1.1\r\nhost: {addr}\r\ncontent-length: {}\r\n",
        body.len()
    );
    for (name, value) in headers {
        request.push_str(&format!("{name}: {value}\r\n"));
    }
    request.push_str(&format!("\r\n{body}"));
    stream.write_all(request.as_bytes()).expect("write request");
    stream.shutdown(Shutdown::Write).expect("shutdown write");
    let mut raw = String::new();
    stream.read_to_string(&mut raw).expect("read response");
    let (head, body) = raw.split_once("\r\n\r\n").expect("response head");
    let mut lines = head.lines();
    let status = lines
        .next()
        .and_then(|line| line.split(' ').nth(1))
        .and_then(|code| code.parse().ok())
        .expect("status");
    let headers = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim().to_owned()))
        .collect();
    (status, headers, body.to_owned())
}

fn header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.as_str())
}

/// `data:` payloads of an SSE body.
fn events(body: &str) -> Vec<Value> {
    body.lines()
        .filter_map(|line| line.strip_prefix("data: "))
        .map(|data| serde_json::from_str(data).expect("event data is JSON"))
        .collect()
}

fn rpc(id: i64, method: &str, params: Value) -> String {
    json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}).to_string()
}

#[test]
fn http_modern_answers_json_and_streams_search_files_and_records_requests() {
    let fixture = http();
    let base = &fixture.base_url;
    assert_eq!(exchange(base, "GET", "/mcp", &[], "").0, 405);
    assert_eq!(
        exchange(
            base,
            "POST",
            "/mcp-401",
            &[],
            &rpc(1, "server/discover", json!({}))
        )
        .0,
        401
    );

    let (status, headers, body) = exchange(
        base,
        "POST",
        "/mcp",
        &[],
        &rpc(1, "server/discover", json!({"_meta": meta()})),
    );
    assert_eq!(
        (status, header(&headers, "content-type")),
        (200, Some("application/json"))
    );
    let discover: Value = serde_json::from_str(&body).expect("json");
    assert_eq!(
        discover["result"]["supportedVersions"],
        json!(["2026-07-28"])
    );
    let (_, _, bare) = exchange(base, "POST", "/mcp", &[], &rpc(2, "tools/list", json!({})));
    assert_eq!(
        serde_json::from_str::<Value>(&bare).expect("json")["error"]["code"],
        -32022
    );

    let call = rpc(
        3,
        "tools/call",
        json!({"name": "search_files", "arguments": {"pattern": "*"}, "_meta": meta()}),
    );
    let (status, headers, body) =
        exchange(base, "POST", "/mcp", &[("mcp-method", "tools/call")], &call);
    assert_eq!(
        (status, header(&headers, "content-type")),
        (200, Some("text/event-stream"))
    );
    let events = events(&body);
    assert_eq!(events.len(), 2);
    assert_eq!(events[0]["method"], "notifications/progress");
    assert_eq!(events[1]["id"], 3);
    assert_eq!(
        events[1]["result"]["content"][0]["text"],
        "environments/dev.env.yaml\nenvironments/prod.env.yaml"
    );

    let recorded = fixture.requests();
    assert_eq!(recorded.len(), 5);
    let last = recorded.last().expect("recorded");
    assert_eq!(
        (last.method.as_str(), last.path.as_str(), last.body.as_str()),
        ("POST", "/mcp", call.as_str())
    );
    assert_eq!(last.header("Mcp-Method"), Some("tools/call"));
}

#[test]
fn http_modern_slow_stops_streaming_on_cancel() {
    let fixture = http();
    let base = fixture.base_url.clone();
    let call = rpc(
        9,
        "tools/call",
        json!({"name": "slow", "_meta": {"io.modelcontextprotocol/protocolVersion": "2026-07-28", "progressToken": 9}}),
    );
    let started = Instant::now();
    let slow = thread::spawn(move || exchange(&base, "POST", "/mcp", &[], &call));
    thread::sleep(Duration::from_millis(500));
    let cancel =
        json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": 9}})
            .to_string();
    assert_eq!(
        exchange(&fixture.base_url, "POST", "/mcp", &[], &cancel).0,
        202
    );
    let (status, _, body) = slow.join().expect("slow call");
    assert!(started.elapsed() < Duration::from_secs(2));
    assert_eq!(status, 200);
    let events = events(&body);
    assert!(!events.is_empty());
    assert!(
        events
            .iter()
            .all(|event| event["method"] == "notifications/progress")
    );
}

#[test]
fn http_legacy_hands_out_session_s1_and_pings_inside_tools_list() {
    let fixture = http();
    let base = &fixture.base_url;
    assert_eq!(
        exchange(
            base,
            "POST",
            "/legacy",
            &[],
            &rpc(1, "server/discover", json!({}))
        )
        .0,
        400
    );
    let (status, headers, body) = exchange(
        base,
        "POST",
        "/legacy",
        &[],
        &rpc(2, "initialize", json!({})),
    );
    assert_eq!(
        (status, header(&headers, "mcp-session-id")),
        (200, Some("s-1"))
    );
    assert_eq!(
        serde_json::from_str::<Value>(&body).expect("json")["result"]["protocolVersion"],
        "2025-11-25"
    );

    let initialized = json!({"jsonrpc": "2.0", "method": "notifications/initialized"}).to_string();
    assert_eq!(
        exchange(
            base,
            "POST",
            "/legacy",
            &[("Mcp-Session-Id", "s-1")],
            &initialized
        )
        .0,
        202
    );
    assert_eq!(
        exchange(
            base,
            "POST",
            "/legacy",
            &[],
            &rpc(3, "tools/list", json!({}))
        )
        .0,
        400
    );
    assert_eq!(
        exchange(
            base,
            "POST",
            "/legacy",
            &[("Mcp-Session-Id", "s-9")],
            &rpc(3, "tools/list", json!({}))
        )
        .0,
        400
    );

    let (status, headers, body) = exchange(
        base,
        "POST",
        "/legacy",
        &[("Mcp-Session-Id", "s-1")],
        &rpc(4, "tools/list", json!({})),
    );
    assert_eq!(
        (status, header(&headers, "content-type")),
        (200, Some("text/event-stream"))
    );
    let events = events(&body);
    assert_eq!(
        events[0],
        json!({"jsonrpc": "2.0", "id": "h1", "method": "ping"})
    );
    assert_eq!(names(&events[1]["result"]["tools"]).len(), 4);
    let pong = json!({"jsonrpc": "2.0", "id": "h1", "result": {}}).to_string();
    assert_eq!(
        exchange(base, "POST", "/legacy", &[("Mcp-Session-Id", "s-1")], &pong).0,
        202
    );

    assert_eq!(
        exchange(base, "DELETE", "/legacy", &[("Mcp-Session-Id", "s-1")], "").0,
        204
    );
    assert_eq!(exchange(base, "DELETE", "/legacy-expire", &[], "").0, 204);
}

#[test]
fn http_legacy_expire_answers_404_once_then_serves_s2() {
    let fixture = http();
    let base = &fixture.base_url;
    let (_, headers, _) = exchange(
        base,
        "POST",
        "/legacy-expire",
        &[],
        &rpc(1, "initialize", json!({})),
    );
    assert_eq!(header(&headers, "mcp-session-id"), Some("s-1"));
    let list = rpc(2, "tools/list", json!({"cursor": "p2"}));
    assert_eq!(
        exchange(
            base,
            "POST",
            "/legacy-expire",
            &[("Mcp-Session-Id", "s-1")],
            &list
        )
        .0,
        404
    );
    assert_eq!(
        exchange(
            base,
            "POST",
            "/legacy-expire",
            &[("Mcp-Session-Id", "s-1")],
            &list
        )
        .0,
        404
    );
    let (_, headers, _) = exchange(
        base,
        "POST",
        "/legacy-expire",
        &[],
        &rpc(3, "initialize", json!({})),
    );
    assert_eq!(header(&headers, "mcp-session-id"), Some("s-2"));
    let (status, _, body) = exchange(
        base,
        "POST",
        "/legacy-expire",
        &[("Mcp-Session-Id", "s-2")],
        &list,
    );
    assert_eq!(status, 200);
    assert_eq!(
        names(&serde_json::from_str::<Value>(&body).expect("json")["result"]["tools"]),
        ["echo_env", "slow"]
    );
}
