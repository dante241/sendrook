//! Phase acceptance suite for the CLI: language selection (`--lang`, `LC_ALL`,
//! `LANG`), no hard-coded human text in print calls, `sendrook init`.
//! Tests are named after the acceptance clause code.

use std::collections::BTreeMap;
use std::fs;
use std::future::Future;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::task::{Context, Poll, Wake};

use assert_cmd::Command;
use sendrook_engine::Engine;
use sendrook_model::{Auth, Body, Extra, Id, Request, RequestSettings, to_yaml};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// `id = value` messages of one `.ftl` file (continuation lines joined).
fn ftl(lang: &str, file: &str) -> BTreeMap<String, String> {
    let text = fs::read_to_string(repo().join("locales").join(lang).join(file)).unwrap();
    let mut out: BTreeMap<String, String> = BTreeMap::new();
    let mut current = None;
    for line in text.lines() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with(' ') || line.starts_with('\t') {
            if let Some(id) = &current
                && let Some(v) = out.get_mut(id)
            {
                v.push(' ');
                v.push_str(line.trim());
            }
            continue;
        }
        if let Some((id, value)) = line.split_once('=') {
            out.insert(id.trim().to_string(), value.trim().to_string());
            current = Some(id.trim().to_string());
        }
    }
    out
}

/// Longest literal run of a Fluent value (text between placeables).
fn literal(value: &str) -> String {
    let mut parts = Vec::new();
    let mut depth = 0;
    let mut cur = String::new();
    for c in value.chars() {
        match c {
            '{' => {
                depth += 1;
                parts.push(std::mem::take(&mut cur));
            }
            '}' => depth -= 1,
            _ if depth == 0 => cur.push(c),
            _ => {}
        }
    }
    parts.push(cur);
    parts
        .into_iter()
        .map(|p| p.trim().to_string())
        .max_by_key(|p| p.chars().count())
        .unwrap_or_default()
}

fn connect_sentence(lang: &str) -> String {
    let msgs = ftl(lang, "errors.ftl");
    let value = msgs.get("http-connect").expect("http-connect key");
    let lit = literal(value);
    assert!(!lit.is_empty(), "{lang}: http-connect has literal text");
    lit
}

/// A standalone request file pointing at a port where nothing listens.
fn dead_request(dir: &Path) -> PathBuf {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    drop(listener);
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
        name: "Dead".into(),
        method: "GET".into(),
        url: format!("http://{addr}/"),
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
    let path = dir.join("x.req.yaml");
    fs::write(&path, to_yaml(&req).unwrap()).unwrap();
    path
}

fn sendrook() -> Command {
    let mut cmd = Command::cargo_bin("sendrook").unwrap();
    // Never the machine's user settings (trust, recent workspaces).
    cmd.env(
        "SENDROOK_DATA_DIR",
        concat!(env!("CARGO_TARGET_TMPDIR"), "/cli-data-acceptance_m1"),
    );
    cmd.env_remove("LC_ALL")
        .env_remove("LC_MESSAGES")
        .env_remove("LANG")
        .env_remove("LANGUAGE");
    cmd
}

fn stderr_of(cmd: &mut Command) -> String {
    let out = cmd.output().unwrap();
    assert_eq!(out.status.code(), Some(1), "exit 1 on error");
    String::from_utf8(out.stderr).unwrap()
}

#[test]
fn ac17_f_lang_flag_vi_translates_connect_error() {
    let dir = tempfile::tempdir().unwrap();
    let file = dead_request(dir.path());
    let err = stderr_of(sendrook().arg("send").arg(&file).args(["--lang", "vi"]));
    assert!(err.contains("error[http.connect]:"), "{err}");
    assert!(err.contains(&connect_sentence("vi")), "{err}");
    assert!(!err.contains(&connect_sentence("en")), "{err}");
}

#[test]
fn ac17_f_lang_env_vi_translates_connect_error() {
    let dir = tempfile::tempdir().unwrap();
    let file = dead_request(dir.path());
    let err = stderr_of(sendrook().env("LANG", "vi_VN.UTF-8").arg("send").arg(&file));
    assert!(err.contains("error[http.connect]:"), "{err}");
    assert!(err.contains(&connect_sentence("vi")), "{err}");
}

#[test]
fn ac17_g_unknown_lang_falls_back_to_english() {
    let dir = tempfile::tempdir().unwrap();
    let file = dead_request(dir.path());
    let err = stderr_of(sendrook().arg("send").arg(&file).args(["--lang", "fr"]));
    assert!(err.contains("error[http.connect]:"), "{err}");
    assert!(err.contains(&connect_sentence("en")), "{err}");
}

#[test]
fn ac17_g_lc_all_wins_over_lang() {
    let dir = tempfile::tempdir().unwrap();
    let file = dead_request(dir.path());
    let err = stderr_of(
        sendrook()
            .env("LC_ALL", "en_US.UTF-8")
            .env("LANG", "vi_VN.UTF-8")
            .arg("send")
            .arg(&file),
    );
    assert!(err.contains(&connect_sentence("en")), "{err}");
    let err = stderr_of(
        sendrook()
            .env("LC_ALL", "vi_VN.UTF-8")
            .env("LANG", "en_US.UTF-8")
            .arg("send")
            .arg(&file),
    );
    assert!(err.contains(&connect_sentence("vi")), "{err}");
}

#[test]
fn ac17_g_lang_flag_wins_over_env() {
    let dir = tempfile::tempdir().unwrap();
    let file = dead_request(dir.path());
    let err = stderr_of(
        sendrook()
            .env("LC_ALL", "vi_VN.UTF-8")
            .arg("send")
            .arg(&file)
            .args(["--lang", "en"]),
    );
    assert!(err.contains(&connect_sentence("en")), "{err}");
}

// ---------------------------------------------------------------- no hard-coded text

const PRINT_MACROS: &[&str] = &[
    "println!",
    "eprintln!",
    "print!",
    "eprint!",
    "writeln!",
    "write!",
];
/// Protocol tokens allowed in format strings.
const ALLOWLIST: &[&str] = &["error[", "HTTP/"];

/// First string literal of each print macro call: `(file:line, literal)`.
fn print_literals(src: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    for mac in PRINT_MACROS {
        let mut from = 0;
        while let Some(pos) = src[from..].find(mac) {
            let start = from + pos;
            from = start + mac.len();
            let prev = src[..start].chars().next_back();
            if prev.is_some_and(|c| c.is_alphanumeric() || c == '_') {
                continue;
            }
            let rest = &src[from..];
            let Some(open) = rest.find('(') else { continue };
            // The literal must open before the call's first `)`; `writeln!(out)` has none.
            let args = &rest[open..];
            let Some(q) = args
                .find('"')
                .filter(|q| args.find(')').is_none_or(|p| *q < p))
            else {
                continue;
            };
            let body = &rest[open + q + 1..];
            let mut lit = String::new();
            let mut chars = body.chars();
            while let Some(c) = chars.next() {
                match c {
                    '\\' => {
                        chars.next();
                        lit.push(' ');
                    }
                    '"' => break,
                    _ => lit.push(c),
                }
            }
            let line = src[..start].lines().count();
            out.push((line, lit));
        }
    }
    out
}

/// Literal text left after removing `{…}` placeholders and allowlisted tokens.
fn human_text(lit: &str) -> Option<String> {
    let mut stripped = String::new();
    let mut depth = 0;
    for c in lit.chars() {
        match c {
            '{' => depth += 1,
            '}' => depth -= 1,
            _ if depth == 0 => stripped.push(c),
            _ => {}
        }
    }
    for token in ALLOWLIST {
        stripped = stripped.replace(token, "");
    }
    stripped
        .chars()
        .any(char::is_alphabetic)
        .then(|| stripped.trim().to_string())
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let p = entry.unwrap().path();
        if p.is_dir() {
            rust_files(&p, out);
        } else if p.extension().is_some_and(|e| e == "rs") {
            out.push(p);
        }
    }
}

#[test]
fn ac18_d_cli_prints_no_hardcoded_text() {
    let mut files = Vec::new();
    rust_files(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut files,
    );
    assert!(!files.is_empty());
    let mut violations = Vec::new();
    for f in files {
        let src = fs::read_to_string(&f).unwrap();
        for (line, lit) in print_literals(&src) {
            if let Some(text) = human_text(&lit) {
                violations.push(format!("{}:{line}: {text:?}", f.display()));
            }
        }
    }
    assert!(violations.is_empty(), "{violations:#?}");
}

#[test]
fn ac18_d_scanner_catches_hardcoded_text() {
    let src = "fn f() { eprintln!(\"error[{}]: {}\", c, m); println!(\"cancelled\"); }";
    let found: Vec<_> = print_literals(src)
        .into_iter()
        .filter_map(|(_, l)| human_text(&l))
        .collect();
    assert_eq!(found, vec!["cancelled".to_string()]);
}

// ---------------------------------------------------------------- init

fn block_on<F: Future>(f: F) -> F::Output {
    struct Unpark(std::thread::Thread);
    impl Wake for Unpark {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }
    let waker = Arc::new(Unpark(std::thread::current())).into();
    let mut cx = Context::from_waker(&waker);
    let mut f = std::pin::pin!(f);
    loop {
        if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
        std::thread::park();
    }
}

#[test]
fn ac21_c_init_creates_workspace_that_reopens() {
    let dir = tempfile::tempdir().unwrap();
    let ws = dir.path().join("ws");
    sendrook()
        .arg("init")
        .arg(&ws)
        .args(["--name", "Cli"])
        .assert()
        .success();
    assert!(ws.join("sendrook.yaml").is_file());
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    let snap = block_on(engine.open_workspace(&ws)).unwrap();
    assert_eq!(snap.tree.name, "Cli");
}
