//! The parts of `proto-api` the CLI clauses send, written after `sendrook init proto-api`
//! (a workspace created on this machine is trusted): env `Local`, collection `Protocols`
//! (Bearer `t-plain`) with `Countries`, `Chat stream`, `Live prices`, `Get JSON`. Servers
//! use `std::net` only: the GraphQL server records every request; the WebSocket and SSE
//! listeners count connections. HOME and the data folders point into temp dirs.

#![allow(dead_code)]

use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Output;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use assert_cmd::Command;
use sendrook_model::{
    Auth, BearerAuth, Body, Environment, Extra, Id, KeyValue, MessageFormat, RealtimeSpec, Request,
    RequestKind, RequestSettings, SavedMessage, Variable, to_yaml,
};
use tempfile::TempDir;

pub const COUNTRIES_QUERY: &str = "query Countries($continent: ID!) {\n  continent(code: $continent) {\n    name\n    countries {\n      code\n      name\n      cap\n    }\n  }\n}\n\nsubscription OnPrice { price(symbol: \"BTC\") { value at } }";
pub const CONTINENT_REPLY: &str = r#"{"data":{"continent":{"name":"Asia","countries":[{"code":"VN","name":"Vietnam"},{"code":"JP","name":"Japan"}]}}}"#;

pub const COUNTRIES_FILE: &str = "collections/protocols/countries.req.yaml";
pub const CHAT_FILE: &str = "collections/protocols/chat-stream.req.yaml";
pub const PRICES_FILE: &str = "collections/protocols/live-prices.req.yaml";
pub const GET_JSON_FILE: &str = "collections/protocols/get-json.req.yaml";

/// One request the GraphQL server read.
#[derive(Debug, Clone)]
pub struct Hit {
    pub method: String,
    pub target: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Hit {
    pub fn header(&self, name: &str) -> Option<String> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.clone())
    }
}

fn read_request(stream: &mut impl Read) -> Option<Hit> {
    let mut buf = Vec::new();
    let mut byte = [0u8; 1];
    while !buf.ends_with(b"\r\n\r\n") {
        match stream.read(&mut byte) {
            Ok(0) | Err(_) => return None,
            Ok(_) => buf.push(byte[0]),
        }
    }
    let head = String::from_utf8_lossy(&buf).into_owned();
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap_or("").split_whitespace();
    let method = first.next().unwrap_or("").to_string();
    let target = first.next().unwrap_or("").to_string();
    let headers: Vec<(String, String)> = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.to_string(), v.trim().to_string()))
        .collect();
    let length = headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, v)| v.parse::<usize>().ok())
        .unwrap_or(0);
    let mut body = vec![0u8; length];
    stream.read_exact(&mut body).ok()?;
    Some(Hit {
        method,
        target,
        headers,
        body,
    })
}

pub struct GqlServer {
    pub base: String,
    hits: Arc<Mutex<Vec<Hit>>>,
}

impl GqlServer {
    pub fn hits(&self) -> Vec<Hit> {
        self.hits.lock().unwrap().clone()
    }
}

/// `/graphql` → the continent reply, `/graphql-html` → `<p>no</p>`; records every request.
pub fn graphql_server() -> GqlServer {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let hits: Arc<Mutex<Vec<Hit>>> = Arc::default();
    let rec = hits.clone();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let rec = rec.clone();
            thread::spawn(move || {
                let Some(hit) = read_request(&mut stream) else {
                    return;
                };
                let path = hit.target.split('?').next().unwrap_or("").to_string();
                rec.lock().unwrap().push(hit);
                let (ct, body) = if path == "/graphql-html" {
                    ("text/html", "<p>no</p>")
                } else {
                    ("application/json", CONTINENT_REPLY)
                };
                let reply = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: {ct}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(reply.as_bytes());
                let _ = stream.flush();
            });
        }
    });
    GqlServer { base, hits }
}

/// A listener that only counts connections (then drops them).
pub struct Counter {
    pub host: String,
    count: Arc<AtomicUsize>,
}

impl Counter {
    pub fn count(&self) -> usize {
        self.count.load(Ordering::SeqCst)
    }
}

pub fn counter() -> Counter {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let host = listener.local_addr().unwrap().to_string();
    let count = Arc::new(AtomicUsize::new(0));
    let c = count.clone();
    thread::spawn(move || {
        for stream in listener.incoming() {
            if stream.is_err() {
                return;
            }
            c.fetch_add(1, Ordering::SeqCst);
        }
    });
    Counter { host, count }
}

fn var(key: &str, value: &str) -> Variable {
    Variable {
        key: key.into(),
        value: value.into(),
        enabled: true,
        prompt: false,
        secret: false,
        description: None,
        extra: Extra::new(),
    }
}

fn request(name: &str, kind: RequestKind, method: &str, url: &str) -> Request {
    Request {
        kind,
        realtime: None,
        grpc: None,
        mcp: None,
        graphql_ws: None,
        socketio: None,
        mqtt: None,
        soap: None,
        id: Id::new(),
        name: name.into(),
        method: method.into(),
        url: url.into(),
        params: vec![],
        path_params: vec![],
        headers: vec![],
        disabled_auto_headers: vec![],
        body: Body::None,
        auth: Auth::Inherit,
        settings: RequestSettings::default(),
        description: String::new(),
        scripts: Default::default(),
        extra: Extra::new(),
        assertions: vec![],
    }
}

fn nested(key: &str, value: String) -> String {
    let mut out = format!("{key}:\n");
    for line in value.lines() {
        out.push_str(&format!("  {line}\n"));
    }
    out
}

pub struct Fixture {
    pub tmp: TempDir,
    pub home: TempDir,
    pub root: PathBuf,
    pub gql: GqlServer,
    pub ws: Counter,
    pub sse: Counter,
}

impl Fixture {
    pub fn new() -> Fixture {
        let tmp = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let fx = Fixture {
            root: tmp.path().join("proto-api"),
            tmp,
            home,
            gql: graphql_server(),
            ws: counter(),
            sse: counter(),
        };
        let out = fx
            .sendrook()
            .current_dir(fx.tmp.path())
            .args(["init", "proto-api"])
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", stderr(&out));
        fx.write_files();
        fx
    }

    fn write_files(&self) {
        let dir = self.root.join("collections/protocols");
        fs::create_dir_all(&dir).unwrap();
        let auth = Auth::Bearer(BearerAuth {
            token: "t-plain".into(),
            prefix: None,
            extra: Extra::new(),
        });
        fs::write(
            dir.join("_collection.yaml"),
            format!(
                "id: {}\nname: Protocols\n{}",
                Id::new(),
                nested("auth", to_yaml(&auth).unwrap())
            ),
        )
        .unwrap();

        let mut countries = request(
            "Countries",
            RequestKind::Graphql,
            "POST",
            "{{countriesApi}}/graphql",
        );
        countries.body = Body::Graphql {
            query: COUNTRIES_QUERY.into(),
            variables: "{\"continent\": \"{{continent}}\"}".into(),
            operation_name: Some("Countries".into()),
            extra: Extra::new(),
        };
        let mut chat = request(
            "Chat stream",
            RequestKind::Websocket,
            "GET",
            "ws://{{chatHost}}/ws/chat?room=ops",
        );
        chat.headers = vec![
            KeyValue::new("X-Trace", "t1"),
            KeyValue::new("Sec-WebSocket-Protocol", "chat.v2"),
        ];
        chat.realtime = Some(RealtimeSpec {
            messages: vec![SavedMessage {
                name: "ping".into(),
                format: MessageFormat::Json,
                text: r#"{"type":"ping"}"#.into(),
            }],
            ping_interval_s: None,
            reconnect: None,
            extra: Extra::new(),
        });
        let prices = request(
            "Live prices",
            RequestKind::Sse,
            "GET",
            "http://{{sseHost}}/sse/prices",
        );
        let get_json = request(
            "Get JSON",
            RequestKind::Http,
            "GET",
            "{{countriesApi}}/graphql-html",
        );
        for (file, r) in [
            (COUNTRIES_FILE, countries),
            (CHAT_FILE, chat),
            (PRICES_FILE, prices),
            (GET_JSON_FILE, get_json),
        ] {
            fs::write(self.root.join(file), to_yaml(&r).unwrap()).unwrap();
        }

        let envs = self.root.join("environments");
        fs::create_dir_all(&envs).unwrap();
        let local = Environment {
            id: Id::new(),
            name: "Local".into(),
            color: None,
            variables: vec![
                var("countriesApi", &self.gql.base),
                var("chatHost", &self.ws.host),
                var("sseHost", &self.sse.host),
                var("continent", "AS"),
            ],
            extra: Extra::new(),
        };
        fs::write(envs.join("local.env.yaml"), to_yaml(&local).unwrap()).unwrap();
    }

    pub fn sendrook(&self) -> Command {
        let home = self.home.path();
        let mut cmd = Command::cargo_bin("sendrook").unwrap();
        cmd.env_remove("LC_ALL")
            .env_remove("LC_MESSAGES")
            .env_remove("LANG")
            .env_remove("LANGUAGE")
            .env("SENDROOK_SECRET_STORE", "none")
            .env("HOME", home)
            .env("XDG_DATA_HOME", home.join("data"))
            .env("XDG_CONFIG_HOME", home.join("config"))
            .env("APPDATA", home.join("appdata"))
            .env("LOCALAPPDATA", home.join("localappdata"))
            .env("SENDROOK_DATA_DIR", home.join("sendrook-data"))
            .timeout(Duration::from_secs(60));
        cmd
    }

    /// `sendrook send <file> --env <env> [extra args]`.
    pub fn send(&self, file: &str, env: &str, extra: &[&str]) -> Output {
        self.sendrook()
            .current_dir(&self.root)
            .arg("send")
            .arg(self.path(file))
            .args(["--env", env])
            .args(extra)
            .output()
            .unwrap()
    }

    pub fn path(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }
}

pub fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

pub fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}
