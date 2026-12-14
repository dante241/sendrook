#![cfg(feature = "acceptance")]
//! Acceptance suite of the request history, CLI side: `sendrook send` never records
//! history (AC-02.g).

use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::thread;

use assert_cmd::Command;
use sendrook_model::{Auth, Body, Extra, Id, Request, RequestSettings, to_yaml};

/// A localhost server answering every connection `200 ok`.
fn server() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut buf = [0u8; 4096];
            let _ = stream.read(&mut buf);
            let _ = stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok");
        }
    });
    format!("http://{addr}")
}

fn request_file(dir: &Path, base: &str) -> PathBuf {
    let req = Request {
        kind: Default::default(),
        realtime: None,
        grpc: None,
        mcp: None,
        graphql_ws: None,
        socketio: None,
        mqtt: None,
        soap: None,
        id: Id::new(),
        name: "Ping".into(),
        method: "GET".into(),
        url: format!("{base}/ping"),
        params: vec![],
        path_params: vec![],
        headers: vec![],
        disabled_auto_headers: vec![],
        body: Body::None,
        auth: Auth::Inherit,
        settings: RequestSettings::default(),
        description: String::new(),
        extra: Extra::new(),
        scripts: Default::default(),
        assertions: vec![],
    };
    let path = dir.join("ping.req.yaml");
    fs::write(&path, to_yaml(&req).unwrap()).unwrap();
    path
}

fn history_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            history_files(&path, out);
        } else if path
            .file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with("history.sqlite"))
        {
            out.push(path);
        }
    }
}

#[test]
fn ac02_g_cli_send_creates_no_history() {
    let base = server();
    let work = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let file = request_file(work.path(), &base);
    let out = Command::cargo_bin("sendrook")
        .unwrap()
        .current_dir(work.path())
        .env("HOME", home.path())
        .env("XDG_DATA_HOME", home.path().join("data"))
        .env("XDG_CONFIG_HOME", home.path().join("config"))
        .env("APPDATA", home.path().join("appdata"))
        .env("LOCALAPPDATA", home.path().join("localappdata"))
        .env("SENDROOK_DATA_DIR", home.path().join("sendrook-data"))
        .arg("send")
        .arg(&file)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let mut found = vec![];
    history_files(work.path(), &mut found);
    history_files(home.path(), &mut found);
    assert!(found.is_empty(), "history written by the CLI: {found:?}");
}
