//! CLI error language: `--lang` > `LC_ALL` > `LANG` > `en`; errors print as
//! `error[<code>]: <translated sentence>` on stderr with exit code 1.

use std::fs;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::time::Duration;

use assert_cmd::Command;
use sendrook_model::{Auth, Body, Extra, Id, Request, RequestSettings, to_yaml};

/// A standalone request to a port nothing listens on (bound, then released).
fn dead_request(tmp: &Path) -> PathBuf {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    drop(listener);
    let request = Request {
        kind: Default::default(),
        realtime: None,
        grpc: None,
        mcp: None,
        graphql_ws: None,
        socketio: None,
        mqtt: None,
        soap: None,
        id: Id::new(),
        name: "x".into(),
        method: "GET".into(),
        url: format!("http://{addr}/x"),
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
    let file = tmp.join("x.req.yaml");
    fs::write(&file, to_yaml(&request).unwrap()).unwrap();
    file
}

/// Runs `sendrook send <dead request> <args>` with only `env` as locale
/// variables; asserts exit code 1 and returns stderr from the text following
/// `error[http.connect]: `.
fn connect_error(args: &[&str], env: &[(&str, &str)]) -> String {
    let tmp = tempfile::tempdir().unwrap();
    let file = dead_request(tmp.path());
    let mut cmd = Command::cargo_bin("sendrook").unwrap();
    cmd.timeout(Duration::from_secs(30));
    // Never the machine's user settings (trust, recent workspaces).
    cmd.env("SENDROOK_DATA_DIR", tmp.path().join("data-dir"));
    for var in ["LC_ALL", "LC_MESSAGES", "LANG", "LANGUAGE"] {
        cmd.env_remove(var);
    }
    cmd.envs(env.iter().copied())
        .arg("send")
        .arg(&file)
        .args(args);
    let out = cmd.output().unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    assert_eq!(out.status.code(), Some(1), "stderr: {stderr:?}");
    let prefix = "error[http.connect]: ";
    let at = stderr
        .find(prefix)
        .unwrap_or_else(|| panic!("no error[http.connect] line: {stderr:?}"));
    stderr[at + prefix.len()..].to_owned()
}

/// The literal text of message `http-connect` in `locales/<lang>/errors.ftl`, in
/// order: the source value (with continuation lines) outside `{ … }` placeables,
/// one trimmed piece per line.
fn fragments(lang: &str) -> Vec<String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../locales")
        .join(lang)
        .join("errors.ftl");
    let source = fs::read_to_string(path).unwrap();
    let mut lines = source.lines().skip_while(|line| {
        line.split_once('=')
            .is_none_or(|(id, _)| id.trim() != "http-connect" || id.starts_with(' '))
    });
    let Some(first) = lines.next() else {
        panic!("{lang}/errors.ftl has no http-connect");
    };
    let mut value = first.split_once('=').unwrap().1.to_owned();
    for line in lines.take_while(|line| line.starts_with(' ') && !line.trim().starts_with('.')) {
        value.push('\n');
        value.push_str(line);
    }
    let mut parts = Vec::new();
    let mut text = String::new();
    let mut depth = 0;
    for c in value.chars() {
        match c {
            '{' => {
                depth += 1;
                parts.push(std::mem::take(&mut text));
            }
            '}' => depth -= 1,
            _ if depth == 0 => text.push(c),
            _ => {}
        }
    }
    parts.push(text);
    parts
        .iter()
        .flat_map(|part| part.lines())
        .map(str::trim)
        .filter(|piece| !piece.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Asserts `line` is the `http.connect` sentence of `lang` (its literal parts, in order).
fn assert_in(lang: &str, line: &str) {
    let parts = fragments(lang);
    assert!(!parts.is_empty(), "{lang}: http.connect has no text");
    let mut rest = line;
    for part in &parts {
        let at = rest
            .find(part.as_str())
            .unwrap_or_else(|| panic!("{lang}: {part:?} not found in {line:?}"));
        rest = &rest[at + part.len()..];
    }
}

#[test]
fn vi_and_en_sentences_differ() {
    assert_ne!(fragments("vi"), fragments("en"));
}

#[test]
fn lang_flag_vi_prints_the_vietnamese_sentence() {
    assert_in("vi", &connect_error(&["--lang", "vi"], &[]));
}

#[test]
fn lang_env_vi_prints_the_vietnamese_sentence() {
    assert_in("vi", &connect_error(&[], &[("LANG", "vi_VN.UTF-8")]));
}

#[test]
fn unsupported_lang_flag_prints_english() {
    assert_in("en", &connect_error(&["--lang", "fr"], &[]));
}

#[test]
fn no_language_set_prints_english() {
    assert_in("en", &connect_error(&[], &[]));
}

#[test]
fn lc_all_wins_over_lang() {
    let env = [("LC_ALL", "vi_VN.UTF-8"), ("LANG", "en_US.UTF-8")];
    assert_in("vi", &connect_error(&[], &env));
    let env = [("LC_ALL", "en_US.UTF-8"), ("LANG", "vi_VN.UTF-8")];
    assert_in("en", &connect_error(&[], &env));
}

#[test]
fn lang_flag_wins_over_the_environment() {
    let env = [("LC_ALL", "vi_VN.UTF-8"), ("LANG", "vi_VN.UTF-8")];
    assert_in("en", &connect_error(&["--lang", "en"], &env));
    let env = [("LC_ALL", "en_US.UTF-8"), ("LANG", "en_US.UTF-8")];
    assert_in("vi", &connect_error(&["--lang", "vi"], &env));
}
