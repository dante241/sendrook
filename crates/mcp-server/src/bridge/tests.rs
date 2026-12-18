//! Tests of the `bridge` module: `bridge_blocking` between line input/output in memory
//! and server A′, with a recording proxy in front of the server where the headers the
//! bridge sends matter.

use std::io::{BufReader, Read, Write};
use std::net::SocketAddr;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use super::bridge_blocking;
use crate::service::tests::{MODERN, TOOLS, free_port, modern_body, server_a};

const WAIT: Duration = Duration::from_secs(5);

/// Input fed line by line from the test; ends when the sender is dropped.
struct Fed {
    rx: mpsc::Receiver<String>,
    buf: Vec<u8>,
    pos: usize,
}

impl Read for Fed {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        if self.pos == self.buf.len() {
            match self.rx.recv() {
                Ok(line) => {
                    self.buf = format!("{line}\n").into_bytes();
                    self.pos = 0;
                }
                Err(_) => return Ok(0),
            }
        }
        let n = out.len().min(self.buf.len() - self.pos);
        out[..n].copy_from_slice(&self.buf[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}

fn fed() -> (mpsc::Sender<String>, BufReader<Fed>) {
    let (tx, rx) = mpsc::channel();
    let input = Fed {
        rx,
        buf: Vec::new(),
        pos: 0,
    };
    (tx, BufReader::new(input))
}

/// Output shared with the test.
#[derive(Clone, Default)]
struct Out(Arc<Mutex<Vec<u8>>>);

impl Write for Out {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Out {
    fn text(&self) -> String {
        String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
    }

    /// Every output line parsed; a line that is not JSON fails the test.
    fn messages(&self) -> Vec<Value> {
        self.text()
            .lines()
            .map(|line| serde_json::from_str(line).expect("each output line is JSON"))
            .collect()
    }

    fn by_id(&self, id: u64) -> Option<Value> {
        self.messages().into_iter().find(|m| m["id"] == json!(id))
    }
}

/// Header lists of the requests a proxy saw, in order.
type Heads = Arc<Mutex<Vec<Vec<(String, String)>>>>;

type Outcome = Result<(), sendrook_engine::EngineError>;

/// Runs `bridge_blocking` on a thread of its own with `input`; the handle yields its result.
fn run(
    port: u16,
    token: &str,
    input: impl std::io::BufRead + Send + 'static,
    out: &Out,
) -> tokio::task::JoinHandle<Outcome> {
    let token = token.to_owned();
    let out = out.clone();
    let thread = std::thread::spawn(move || bridge_blocking(port, &token, input, out));
    tokio::task::spawn_blocking(move || thread.join().unwrap())
}

/// Runs the bridge over `lines` (then end of input) until it returns.
async fn bridge_lines(port: u16, token: &str, lines: &[Vec<u8>]) -> (Outcome, Out) {
    let mut text = Vec::new();
    for line in lines {
        text.extend_from_slice(line);
        text.push(b'\n');
    }
    let out = Out::default();
    let handle = run(port, token, std::io::Cursor::new(text), &out);
    let result = tokio::time::timeout(WAIT, handle)
        .await
        .expect("bridge returns in time")
        .unwrap();
    (result, out)
}

async fn until(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = tokio::time::Instant::now() + WAIT;
    while !done() {
        assert!(tokio::time::Instant::now() < deadline, "{what}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

fn line(value: &Value) -> Vec<u8> {
    serde_json::to_vec(value).unwrap()
}

fn header<'a>(head: &'a [(String, String)], name: &str) -> Option<&'a str> {
    head.iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}

/// A proxy in front of the server at `target` that records the headers of every request
/// and rewrites its `Host` to the server's address.
struct Spy {
    port: u16,
    heads: Heads,
}

impl Spy {
    async fn start(target: SocketAddr) -> Spy {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let heads: Heads = Arc::default();
        let seen = Arc::clone(&heads);
        tokio::spawn(async move {
            while let Ok((client, _)) = listener.accept().await {
                tokio::spawn(relay(client, target, Arc::clone(&seen)));
            }
        });
        Spy { port, heads }
    }

    /// The recorded request whose `Mcp-Method` is `method`.
    fn head(&self, method: &str) -> Vec<(String, String)> {
        self.heads
            .lock()
            .unwrap()
            .iter()
            .find(|h| header(h, "mcp-method") == Some(method))
            .cloned()
            .expect("a request with that Mcp-Method")
    }
}

/// Forwards the requests of `client` one by one to `target` and the answers back.
async fn relay(client: TcpStream, target: SocketAddr, heads: Heads) {
    let upstream = TcpStream::connect(target).await.unwrap();
    let (mut up_read, mut up_write) = upstream.into_split();
    let (mut down_read, mut down_write) = client.into_split();
    let back = tokio::spawn(async move {
        let _ = tokio::io::copy(&mut up_read, &mut down_write).await;
    });
    let mut pending = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        let Some(end) = pending.windows(4).position(|w| w == b"\r\n\r\n") else {
            match down_read.read(&mut chunk).await {
                Ok(0) | Err(_) => break,
                Ok(n) => pending.extend_from_slice(&chunk[..n]),
            }
            continue;
        };
        let head_text = String::from_utf8_lossy(&pending[..end]).into_owned();
        let mut lines = head_text.split("\r\n");
        let start = lines.next().unwrap_or_default().to_owned();
        let head: Vec<(String, String)> = lines
            .filter_map(|l| l.split_once(':'))
            .map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned()))
            .collect();
        let length: usize = header(&head, "content-length")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        while pending.len() < end + 4 + length {
            match down_read.read(&mut chunk).await {
                Ok(0) | Err(_) => {
                    back.abort();
                    return;
                }
                Ok(n) => pending.extend_from_slice(&chunk[..n]),
            }
        }
        let body: Vec<u8> = pending[end + 4..end + 4 + length].to_vec();
        pending.drain(..end + 4 + length);
        let mut out = format!("{start}\r\n");
        for (name, value) in &head {
            if name.eq_ignore_ascii_case("host") {
                out.push_str(&format!("Host: {target}\r\n"));
            } else {
                out.push_str(&format!("{name}: {value}\r\n"));
            }
        }
        out.push_str("\r\n");
        heads.lock().unwrap().push(head);
        if up_write.write_all(out.as_bytes()).await.is_err()
            || up_write.write_all(&body).await.is_err()
        {
            break;
        }
    }
    back.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn ac21_a_modern_lines_get_one_answer_each_with_headers_from_the_body() {
    let a = server_a().await;
    let spy = Spy::start(a.addr).await;
    let list = modern_body(1, "tools/list", json!({}), "probe-client");
    let call = modern_body(
        2,
        "tools/call",
        json!({"name": "list_workspaces", "arguments": {}}),
        "probe-client",
    );
    let (result, out) = bridge_lines(spy.port, &a.token, &[list, call]).await;
    result.unwrap();
    let messages = out.messages();
    assert_eq!(messages.len(), 2, "{}", out.text());
    let listed = out.by_id(1).expect("answer to tools/list");
    let names: Vec<&str> = listed["result"]["tools"]
        .as_array()
        .expect("tools")
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, TOOLS);
    let called = out.by_id(2).expect("answer to tools/call");
    assert!(called.get("error").is_none(), "{called}");
    assert_ne!(called["result"]["isError"], json!(true), "{called}");
    assert_eq!(called["result"]["structuredContent"], json!({"ok": true}));
    let head = spy.head("tools/list");
    assert_eq!(header(&head, "mcp-protocol-version"), Some(MODERN));
    let head = spy.head("tools/call");
    assert_eq!(header(&head, "mcp-protocol-version"), Some(MODERN));
    assert_eq!(header(&head, "mcp-name"), Some("list_workspaces"));
    assert_eq!(
        a.fake.calls(),
        vec![("list_workspaces".to_owned(), "probe-client".to_owned())]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac21_b_legacy_initialize_keeps_the_session_for_later_lines() {
    let a = server_a().await;
    let spy = Spy::start(a.addr).await;
    let initialize = line(
        &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": {"name": "probe-client", "version": "1"},
        }}),
    );
    let initialized = line(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
    let list = line(&json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}}));
    let (result, out) = bridge_lines(spy.port, &a.token, &[initialize, initialized, list]).await;
    result.unwrap();
    assert_eq!(out.messages().len(), 2, "{}", out.text());
    let opened = out.by_id(1).expect("answer to initialize");
    assert_eq!(opened["result"]["protocolVersion"], json!("2025-06-18"));
    let listed = out.by_id(2).expect("answer to tools/list");
    assert!(listed.get("error").is_none(), "{listed}");
    assert_eq!(listed["result"]["tools"].as_array().unwrap().len(), 4);
    let head = spy.head("tools/list");
    assert_eq!(header(&head, "mcp-protocol-version"), Some("2025-06-18"));
    let session = header(&head, "mcp-session-id").expect("session id sent");
    assert_eq!(session.len(), 32, "{session}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac21_c_notification_writes_nothing_and_end_of_input_returns_ok() {
    let a = server_a().await;
    let initialized = line(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
    let list = modern_body(1, "tools/list", json!({}), "probe-client");
    let (result, out) = bridge_lines(a.addr.port(), &a.token, &[initialized, list]).await;
    result.unwrap();
    let messages = out.messages();
    assert_eq!(messages.len(), 1, "{}", out.text());
    assert_eq!(messages[0]["id"], json!(1));
    assert!(out.text().ends_with('\n'));

    let (result, out) = bridge_lines(a.addr.port(), &a.token, &[]).await;
    result.unwrap();
    assert_eq!(out.text(), "");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac21_d_wrong_token_is_token_rejected() {
    let a = server_a().await;
    let list = modern_body(1, "tools/list", json!({}), "probe-client");
    let (result, out) = bridge_lines(a.addr.port(), "x", &[list]).await;
    let error = result.unwrap_err();
    assert_eq!(error.code(), "mcp_server.token_rejected");
    assert_eq!(out.text(), "");
    assert!(a.fake.calls().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac21_d_closed_port_is_app_unreachable_with_the_port() {
    let port = free_port();
    let list = modern_body(1, "tools/list", json!({}), "probe-client");
    let (result, out) = bridge_lines(port, "x", &[list]).await;
    let error = result.unwrap_err();
    assert_eq!(error.code(), "mcp_server.app_unreachable");
    assert_eq!(error.args().get("port"), Some(&port.to_string()));
    assert_eq!(out.text(), "");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac21_e_server_stopped_mid_session_answers_the_next_line_with_internal_error() {
    let a = server_a().await;
    let (tx, input) = fed();
    let out = Out::default();
    let handle = run(a.addr.port(), &a.token, input, &out);
    let first = modern_body(1, "tools/list", json!({}), "probe-client");
    tx.send(String::from_utf8(first).unwrap()).unwrap();
    until("first answer", || out.by_id(1).is_some()).await;
    a.server.stop().await;
    let next = modern_body(2, "tools/list", json!({}), "probe-client");
    tx.send(String::from_utf8(next).unwrap()).unwrap();
    until("answer to the line after the stop", || {
        out.by_id(2).is_some()
    })
    .await;
    drop(tx);
    tokio::time::timeout(WAIT, handle)
        .await
        .expect("bridge returns in time")
        .unwrap()
        .unwrap();
    let answer = out.by_id(2).unwrap();
    assert_eq!(answer["error"]["code"], json!(-32603), "{answer}");
    assert_eq!(
        answer["error"]["data"]["code"],
        json!("mcp_server.app_unreachable"),
        "{answer}"
    );
    assert_eq!(out.messages().len(), 2, "{}", out.text());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac21_f_cancelled_notification_drops_the_request_in_flight() {
    let a = server_a().await;
    let (tx, input) = fed();
    let out = Out::default();
    let handle = run(a.addr.port(), &a.token, input, &out);
    let send = modern_body(
        3,
        "tools/call",
        json!({"name": "send_request", "arguments": {}}),
        "probe-client",
    );
    tx.send(String::from_utf8(send).unwrap()).unwrap();
    until("send_request in flight", || {
        a.fake
            .calls()
            .iter()
            .any(|(tool, _)| tool == "send_request")
    })
    .await;
    assert!(!a.fake.cancelled.load(Ordering::SeqCst));
    let cancel =
        json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": 3}});
    tx.send(cancel.to_string()).unwrap();
    until("the call sees the cancel", || {
        a.fake.cancelled.load(Ordering::SeqCst)
    })
    .await;
    drop(tx);
    tokio::time::timeout(WAIT, handle)
        .await
        .expect("bridge returns in time")
        .unwrap()
        .unwrap();
    assert!(out.by_id(3).is_none(), "{}", out.text());
    assert!(out.messages().is_empty(), "{}", out.text());
}

#[tokio::test(flavor = "multi_thread")]
async fn probe_of_a_port_that_accepts_but_never_answers_is_app_unreachable_in_time() {
    let silent = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = silent.local_addr().unwrap().port();
    let held = tokio::spawn(async move {
        let mut streams = Vec::new();
        while let Ok((stream, _)) = silent.accept().await {
            streams.push(stream);
        }
    });
    let probe = tokio::task::spawn_blocking(move || super::probe_blocking(port, "x"));
    let result = tokio::time::timeout(WAIT, probe)
        .await
        .expect("probe gives up in time")
        .unwrap();
    held.abort();
    let error = result.unwrap_err();
    assert_eq!(error.code(), "mcp_server.app_unreachable");
    assert_eq!(error.args().get("port"), Some(&port.to_string()));
}
