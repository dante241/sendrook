//! Local fixture server of the automation suites (127.0.0.1 only), self-contained so other
//! test binaries can load it with `#[path]`: `GET /ok` → 200 `{"ok":true}`, `GET
//! /status/<n>` → `<n>`, `GET /slow` → 200 after 1.2 s, anything else 404. Routes match
//! the path without its query; every request (path + query) is recorded before the reply.

#![allow(dead_code)]

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

/// Delay of `/slow`.
pub const SLOW: Duration = Duration::from_millis(1200);

pub struct Server {
    /// `http://127.0.0.1:<port>`.
    pub base: String,
    hits: Arc<Mutex<Vec<String>>>,
}

impl Server {
    /// Request targets (path + query) in arrival order.
    pub fn hits(&self) -> Vec<String> {
        self.hits.lock().unwrap().clone()
    }

    pub fn count(&self) -> usize {
        self.hits.lock().unwrap().len()
    }

    /// Requests received on `path` (query ignored).
    pub fn count_path(&self, path: &str) -> usize {
        self.hits().iter().filter(|t| path_of(t) == path).count()
    }

    /// Blocks until a request on `path` arrived (up to 10 s).
    pub fn wait_path(&self, path: &str) {
        let start = Instant::now();
        while self.count_path(path) == 0 {
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "no request on {path}"
            );
            thread::sleep(Duration::from_millis(5));
        }
    }
}

pub fn path_of(target: &str) -> &str {
    target.split('?').next().unwrap_or("")
}

/// `(status, body, delay)` of the reply to `target`.
fn route(target: &str) -> (u16, &'static str, Duration) {
    let path = path_of(target);
    if let Some(n) = path.strip_prefix("/status/") {
        return (
            n.parse().unwrap_or(500),
            r#"{"status":true}"#,
            Duration::ZERO,
        );
    }
    match path {
        "/ok" => (200, r#"{"ok":true}"#, Duration::ZERO),
        "/slow" => (200, r#"{"ok":true}"#, SLOW),
        _ => (404, "{}", Duration::ZERO),
    }
}

/// Reads the request head (bodies are not used by the fixture) and returns its target.
fn read_target(stream: &mut TcpStream) -> Option<String> {
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .ok()?;
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return None,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
    }
    let head = String::from_utf8_lossy(&buf);
    let line = head.lines().next()?;
    line.split_whitespace().nth(1).map(str::to_owned)
}

/// Starts the server on a free port.
pub fn serve() -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let hits = Arc::new(Mutex::new(Vec::new()));
    let recorded = hits.clone();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let hits = recorded.clone();
            thread::spawn(move || {
                let Some(target) = read_target(&mut stream) else {
                    return;
                };
                hits.lock().unwrap().push(target.clone());
                let (status, body, delay) = route(&target);
                if !delay.is_zero() {
                    thread::sleep(delay);
                }
                let reply = format!(
                    "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(reply.as_bytes());
                let _ = stream.flush();
            });
        }
    });
    Server {
        base: format!("http://{addr}"),
        hits,
    }
}
