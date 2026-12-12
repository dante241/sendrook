//! The fixture server of the runner clauses: `GET /customers/<id>` → `{"id":"<id>"}`,
//! `POST /echo` → `{"json", "args", "headers"}` (header names lower-cased), `GET /plain`
//! `ok`, `GET /status/404` 404, `GET /bin` the bytes `00 FF`, `GET /slow` after 1.5 s.
//! Every request is recorded with its arrival time.

#![allow(dead_code)]

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

/// One request as the server read it, with its arrival time.
#[derive(Clone, Debug)]
pub struct Hit {
    pub at: Instant,
    pub method: String,
    pub target: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Hit {
    pub fn path(&self) -> &str {
        self.target.split('?').next().unwrap_or("")
    }

    pub fn json(&self) -> serde_json::Value {
        serde_json::from_slice(&self.body).unwrap_or(serde_json::Value::Null)
    }
}

pub struct Server {
    pub base: String,
    hits: Arc<Mutex<Vec<Hit>>>,
}

impl Server {
    pub fn hits(&self) -> Vec<Hit> {
        self.hits.lock().unwrap().clone()
    }

    pub fn count(&self) -> usize {
        self.hits.lock().unwrap().len()
    }

    pub fn on(&self, path: &str) -> Vec<Hit> {
        self.hits()
            .into_iter()
            .filter(|h| h.path() == path)
            .collect()
    }

    /// Blocks until the server received a request on `path`.
    pub fn wait_for(&self, path: &str) {
        let start = Instant::now();
        while self.on(path).is_empty() {
            assert!(
                start.elapsed() < Duration::from_secs(30),
                "no request on {path}"
            );
            thread::sleep(Duration::from_millis(5));
        }
    }
}

fn read_hit(stream: &mut TcpStream) -> Option<Hit> {
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let head_end = loop {
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return None,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
    };
    let at = Instant::now();
    let head = String::from_utf8_lossy(&buf[..head_end]).into_owned();
    let mut lines = head.lines();
    let mut first = lines.next().unwrap_or("").split_whitespace();
    let method = first.next().unwrap_or("").to_string();
    let target = first.next().unwrap_or("").to_string();
    let headers: Vec<(String, String)> = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.trim().to_lowercase(), v.trim().to_string()))
        .collect();
    let length = headers
        .iter()
        .find(|(k, _)| k == "content-length")
        .and_then(|(_, v)| v.parse::<usize>().ok())
        .unwrap_or(0);
    while buf.len() < head_end + length {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
    }
    let body = buf[head_end..].to_vec();
    Some(Hit {
        at,
        method,
        target,
        headers,
        body,
    })
}

fn reply(status: &str, content_type: &str, body: &[u8]) -> Vec<u8> {
    let mut out = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )
    .into_bytes();
    out.extend_from_slice(body);
    out
}

fn route(hit: &Hit) -> Vec<u8> {
    let json = "application/json";
    match (hit.method.as_str(), hit.path()) {
        ("GET", p) if p.starts_with("/customers/") => {
            let id = &p["/customers/".len()..];
            reply(
                "200 OK",
                json,
                serde_json::json!({ "id": id }).to_string().as_bytes(),
            )
        }
        ("POST", "/echo") => {
            let args: serde_json::Map<String, serde_json::Value> = hit
                .target
                .split_once('?')
                .map(|(_, q)| q)
                .unwrap_or("")
                .split('&')
                .filter_map(|p| p.split_once('='))
                .map(|(k, v)| (k.to_string(), v.into()))
                .collect();
            let headers: serde_json::Map<String, serde_json::Value> = hit
                .headers
                .iter()
                .map(|(k, v)| (k.clone(), v.as_str().into()))
                .collect();
            let body = serde_json::json!({ "json": hit.json(), "args": args, "headers": headers });
            reply("200 OK", json, body.to_string().as_bytes())
        }
        ("GET", "/plain") => reply("200 OK", "text/plain", b"ok"),
        ("GET", "/bin") => reply("200 OK", "application/octet-stream", &[0x00, 0xFF]),
        ("GET", "/slow") => {
            thread::sleep(Duration::from_millis(1500));
            reply("200 OK", "text/plain", b"ok")
        }
        _ => reply("404 Not Found", "text/plain", b""),
    }
}

/// The fixture server on `127.0.0.1:<port>`.
pub fn shop_server() -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let hits = Arc::new(Mutex::new(Vec::new()));
    let rec = hits.clone();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let rec = rec.clone();
            thread::spawn(move || {
                let Some(hit) = read_hit(&mut stream) else {
                    return;
                };
                rec.lock().unwrap().push(hit.clone());
                let _ = stream.write_all(&route(&hit));
                let _ = stream.flush();
            });
        }
    });
    Server { base, hits }
}
