#![cfg(feature = "acceptance")]
//! Phase M3 (env-vars) acceptance suite for the CLI, black-box through the
//! `sendrook` binary: `--env`, `--var`, `--env-file`, `--strict`, `.env` and OS
//! env, prompt variables, translated warnings/errors and help. Workspaces are
//! built with the engine's public API; a localhost server records every raw
//! request it receives. Tests are named after the acceptance clause code.

use std::collections::BTreeMap;
use std::fs;
use std::future::Future;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Output;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Wake};
use std::time::Duration;

use assert_cmd::Command;
use sendrook_engine::Engine;
use sendrook_model::{
    Environment, Extra, Id, KeyValue, NewItem, ParentRef, RequestEdit, Variable, WorkspaceTemplate,
};

// ---------------------------------------------------------------- helpers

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

/// Literal text of the translation of error/warning `code` in `lang`.
fn translated(lang: &str, code: &str) -> String {
    let key = code.replace('.', "-");
    let msgs = ftl(lang, "errors.ftl");
    let value = msgs
        .get(&key)
        .unwrap_or_else(|| panic!("{lang}/errors.ftl lacks {key}"));
    let lit = literal(value);
    assert!(!lit.is_empty(), "{lang}: {key} has literal text");
    lit
}

fn squash(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn sendrook() -> Command {
    let mut cmd = Command::cargo_bin("sendrook").unwrap();
    // Never the machine's user settings (trust, recent workspaces).
    cmd.env(
        "SENDROOK_DATA_DIR",
        concat!(env!("CARGO_TARGET_TMPDIR"), "/cli-data-acceptance_m3"),
    );
    cmd.env_remove("LC_ALL")
        .env_remove("LC_MESSAGES")
        .env_remove("LANG")
        .env_remove("LANGUAGE")
        .timeout(Duration::from_secs(60));
    cmd
}

fn stdout(out: &Output) -> String {
    String::from_utf8(out.stdout.clone()).unwrap()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn code(out: &Output) -> Option<i32> {
    out.status.code()
}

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

// ---------------------------------------------------------------- recording server

/// Localhost server answering `200 text/plain` with the request path as body;
/// keeps the raw head of every request it received.
struct Server {
    base: String,
    hits: Arc<Mutex<Vec<String>>>,
}

impl Server {
    fn start() -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let hits = Arc::new(Mutex::new(Vec::new()));
        let store = Arc::clone(&hits);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut s) = stream else { return };
                let store = Arc::clone(&store);
                std::thread::spawn(move || {
                    let _ = s.set_read_timeout(Some(Duration::from_secs(10)));
                    let mut buf = [0u8; 8192];
                    let mut got = Vec::new();
                    while !got.windows(4).any(|w| w == b"\r\n\r\n") {
                        match s.read(&mut buf) {
                            Ok(0) | Err(_) => return,
                            Ok(n) => got.extend_from_slice(&buf[..n]),
                        }
                    }
                    let head = String::from_utf8_lossy(&got).to_string();
                    let path = head.split_whitespace().nth(1).unwrap_or("/").to_string();
                    store.lock().unwrap().push(head);
                    let out = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{path}",
                        path.len()
                    );
                    let _ = s.write_all(out.as_bytes());
                });
            }
        });
        Server { base, hits }
    }

    fn count(&self) -> usize {
        self.hits.lock().unwrap().len()
    }

    fn heads(&self) -> Vec<String> {
        self.hits.lock().unwrap().clone()
    }

    /// Request paths received, in order.
    fn paths(&self) -> Vec<String> {
        self.heads()
            .iter()
            .map(|h| h.split_whitespace().nth(1).unwrap_or_default().to_string())
            .collect()
    }
}

/// Value of header `name` in raw request head `head`.
fn header_of(head: &str, name: &str) -> Option<String> {
    head.lines().skip(1).find_map(|line| {
        let (k, v) = line.trim_end_matches('\r').split_once(':')?;
        k.eq_ignore_ascii_case(name).then(|| v.trim().to_string())
    })
}

// ---------------------------------------------------------------- workspace fixture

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

fn prompt_var(key: &str, default: &str) -> Variable {
    Variable {
        prompt: true,
        ..var(key, default)
    }
}

fn kv(key: &str, value: &str) -> KeyValue {
    KeyValue {
        key: key.into(),
        value: value.into(),
        enabled: true,
        description: None,
        extra: Extra::new(),
    }
}

/// Workspace with collection `Api`; globals `base` (server) and `who=global`.
struct Fx {
    dir: tempfile::TempDir,
    engine: Engine,
    collection: Id,
    srv: Server,
}

impl Fx {
    fn new() -> Fx {
        let dir = tempfile::tempdir().unwrap();
        let engine = Engine::new(sendrook_engine::SharedOptions::new(
            sendrook_test_support::memory_stores(),
        ))
        .unwrap();
        block_on(engine.create_workspace(dir.path(), "M3 Cli", WorkspaceTemplate::Empty)).unwrap();
        let (collection, _) =
            block_on(engine.create_item(ParentRef::Workspace, NewItem::Collection, "Api", None))
                .unwrap();
        let fx = Fx {
            dir,
            engine,
            collection,
            srv: Server::start(),
        };
        fx.set_globals(vec![var("base", &fx.srv.base), var("who", "global")]);
        fx
    }

    fn root(&self) -> PathBuf {
        self.dir.path().to_path_buf()
    }

    fn revision(&self) -> u64 {
        block_on(self.engine.environments()).unwrap().revision
    }

    fn set_globals(&self, vars: Vec<Variable>) {
        block_on(self.engine.set_globals(vars, self.revision())).unwrap();
    }

    /// Adds environment `name` holding `vars`; returns its id.
    fn env(&self, name: &str, vars: Vec<Variable>) -> Id {
        let snap = block_on(
            self.engine
                .create_environment(name.to_string(), self.revision()),
        )
        .unwrap();
        let mut env: Environment = snap
            .environments
            .iter()
            .find(|e| e.name == name)
            .cloned()
            .expect("created environment in snapshot");
        env.variables = vars;
        let id = env.id;
        block_on(self.engine.save_environment(env, snap.revision)).unwrap();
        id
    }

    /// The `Dev` environment used by most tests: `who=dev`, `id=devid`.
    fn dev(&self) -> Id {
        self.env("Dev", vec![var("who", "dev"), var("id", "devid")])
    }

    /// Saved request `name` in `Api` with `url` and `headers`; returns (id, file).
    fn request(&self, name: &str, url: &str, headers: &[(&str, &str)]) -> (Id, PathBuf) {
        let (id, _) = block_on(self.engine.create_item(
            ParentRef::Collection(self.collection),
            NewItem::Request,
            name,
            None,
        ))
        .unwrap();
        block_on(self.engine.edit_request(id, RequestEdit::Url(url.into()))).unwrap();
        if !headers.is_empty() {
            let rows = headers.iter().map(|(k, v)| kv(k, v)).collect();
            block_on(self.engine.edit_request(id, RequestEdit::Headers(rows))).unwrap();
        }
        block_on(self.engine.save_request(id)).unwrap();
        (id, self.engine.item_file(id).unwrap())
    }

    /// `send <file> <args…>`.
    fn send(&self, file: &Path, args: &[&str]) -> Output {
        sendrook()
            .arg("send")
            .arg(file)
            .args(args)
            .output()
            .unwrap()
    }
}

fn assert_ok(out: &Output) {
    assert_eq!(code(out), Some(0), "stderr: {}", stderr(out));
}

// ---------------------------------------------------------------- AC-14

#[test]
fn ac14_a_dotenv_and_os_env_feed_process_env_dotenv_wins() {
    let fx = Fx::new();
    fs::write(
        fx.root().join(".env"),
        "API_KEY=k1\nSR_M3_BOTH=fromdotenv\n",
    )
    .unwrap();
    let (_, file) = fx.request(
        "Env",
        "{{base}}/{{process.env.API_KEY}}/{{process.env.SR_M3_X}}/{{process.env.SR_M3_BOTH}}",
        &[],
    );
    assert!(
        std::env::var_os("SR_M3_X").is_none(),
        "SR_M3_X must be set only on the child process"
    );
    let out = sendrook()
        .env("SR_M3_X", "os1")
        .env("SR_M3_BOTH", "fromos")
        .arg("send")
        .arg(&file)
        .output()
        .unwrap();
    assert_ok(&out);
    assert_eq!(fx.srv.paths(), vec!["/k1/os1/fromdotenv".to_string()]);
    assert_eq!(stdout(&out), "/k1/os1/fromdotenv");
}

// ---------------------------------------------------------------- AC-15

#[test]
fn ac15_h_prompt_var_needs_cli_var_before_any_network() {
    let fx = Fx::new();
    fx.env("Dev", vec![prompt_var("otp", "000")]);
    let (_, file) = fx.request("Otp", "{{base}}/otp/{{otp}}", &[]);

    let out = fx.send(&file, &["--env", "Dev"]);
    assert_eq!(code(&out), Some(1), "stderr: {}", stderr(&out));
    let err = stderr(&out);
    assert!(err.contains("otp"), "{err}");
    assert!(err.contains("template.prompt_required"), "{err}");
    assert!(
        err.contains(&translated("en", "template.prompt_required")),
        "{err}"
    );
    assert_eq!(fx.srv.count(), 0, "no request reached the server");

    let out = fx.send(&file, &["--env", "Dev", "--var", "otp=1"]);
    assert_ok(&out);
    assert_eq!(fx.srv.paths(), vec!["/otp/1".to_string()]);
}

#[test]
fn ac15_h_prompt_error_is_translated_with_lang_vi() {
    let fx = Fx::new();
    fx.env("Dev", vec![prompt_var("otp", "000")]);
    let (_, file) = fx.request("Otp", "{{base}}/otp/{{otp}}", &[]);
    let out = fx.send(&file, &["--env", "Dev", "--lang", "vi"]);
    assert_eq!(code(&out), Some(1));
    let err = stderr(&out);
    assert!(err.contains("otp"), "{err}");
    assert!(
        err.contains(&translated("vi", "template.prompt_required")),
        "{err}"
    );
    assert_eq!(fx.srv.count(), 0);
}

// ---------------------------------------------------------------- AC-16

#[test]
fn ac16_a_env_applies_last_var_wins_stdout_is_body_bytes() {
    let fx = Fx::new();
    fx.dev();
    let (_, file) = fx.request("Get", "{{base}}/{{who}}/{{id}}", &[]);
    let out = fx.send(&file, &["--env", "Dev", "--var", "id=42", "--var", "id=43"]);
    assert_ok(&out);
    assert_eq!(fx.srv.paths(), vec!["/dev/43".to_string()]);
    assert_eq!(out.stdout, b"/dev/43".to_vec(), "stdout is the body only");
}

#[test]
fn ac16_b_var_split_on_first_equals_and_empty_value() {
    let fx = Fx::new();
    let (_, file) = fx.request("K", "{{base}}/k-{{k}}-end", &[]);
    assert_ok(&fx.send(&file, &["--var", "k=a=b"]));
    assert_ok(&fx.send(&file, &["--var", "k="]));
    assert_eq!(
        fx.srv.paths(),
        vec!["/k-a=b-end".to_string(), "/k--end".to_string()]
    );
}

#[test]
fn ac16_b_var_without_key_or_equals_is_a_usage_error() {
    let fx = Fx::new();
    let (_, file) = fx.request("K", "{{base}}/k-{{k}}-end", &[]);
    for bad in ["=v", "k"] {
        let out = fx.send(&file, &["--var", bad]);
        assert_eq!(code(&out), Some(2), "--var {bad}: {}", stderr(&out));
    }
    assert_eq!(fx.srv.count(), 0);
}

#[test]
fn ac16_c_env_selected_by_ulid() {
    let fx = Fx::new();
    let dev = fx.dev();
    fx.env("Prod", vec![var("who", "prod")]);
    let (_, file) = fx.request("Get", "{{base}}/{{who}}", &[]);
    assert_ok(&fx.send(&file, &["--env", &dev.to_string()]));
    assert_eq!(fx.srv.paths(), vec!["/dev".to_string()]);
}

#[test]
fn ac16_c_unknown_env_is_env_not_found() {
    let fx = Fx::new();
    fx.dev();
    let (_, file) = fx.request("Get", "{{base}}/{{who}}", &[]);
    let out = fx.send(&file, &["--env", "Nope"]);
    assert_eq!(code(&out), Some(1));
    let err = stderr(&out);
    assert!(err.contains("env.not_found"), "{err}");
    assert!(err.contains(&translated("en", "env.not_found")), "{err}");
    assert_eq!(fx.srv.count(), 0);
}

#[test]
fn ac16_c_two_envs_named_dev_are_ambiguous() {
    let fx = Fx::new();
    fx.dev();
    fs::write(
        fx.root().join("environments/dev-2.env.yaml"),
        format!("id: {}\nname: Dev\nvariables: []\n", Id::new()),
    )
    .unwrap();
    let (_, file) = fx.request("Get", "{{base}}/{{who}}", &[]);
    let out = fx.send(&file, &["--env", "Dev"]);
    assert_eq!(code(&out), Some(1));
    let err = stderr(&out);
    assert!(err.contains("env.ambiguous"), "{err}");
    assert!(err.contains(&translated("en", "env.ambiguous")), "{err}");
    assert_eq!(fx.srv.count(), 0);
}

#[test]
fn ac16_d_env_file_overrides_environment_and_loses_to_var() {
    let fx = Fx::new();
    fx.dev();
    let ci = fx.root().join("ci.env");
    fs::write(&ci, "who=ci\nid=fromfile\n").unwrap();
    let (_, file) = fx.request("Get", "{{base}}/{{who}}/{{id}}", &[]);
    let ci = ci.to_str().unwrap();
    assert_ok(&fx.send(&file, &["--env", "Dev", "--env-file", ci]));
    assert_ok(&fx.send(&file, &["--env", "Dev", "--env-file", ci, "--var", "id=v"]));
    assert_eq!(
        fx.srv.paths(),
        vec!["/ci/fromfile".to_string(), "/ci/v".to_string()]
    );
}

#[test]
fn ac16_d_missing_env_file_is_env_file_invalid() {
    let fx = Fx::new();
    let (_, file) = fx.request("Get", "{{base}}/{{who}}", &[]);
    let missing = fx.root().join("nope-ci.env");
    let out = fx.send(&file, &["--env-file", missing.to_str().unwrap()]);
    assert_eq!(code(&out), Some(1));
    let err = stderr(&out);
    assert!(err.contains("vars.env_file_invalid"), "{err}");
    assert!(err.contains("nope-ci.env"), "names the path: {err}");
    assert_eq!(fx.srv.count(), 0);
}

#[test]
fn ac16_d_broken_env_file_line_is_env_file_invalid() {
    let fx = Fx::new();
    let ci = fx.root().join("broken-ci.env");
    fs::write(&ci, "GOOD=1\nthis is not a dotenv line\n").unwrap();
    let (_, file) = fx.request("Get", "{{base}}/{{who}}", &[]);
    let out = fx.send(&file, &["--env-file", ci.to_str().unwrap()]);
    assert_eq!(code(&out), Some(1));
    let err = stderr(&out);
    assert!(err.contains("vars.env_file_invalid"), "{err}");
    assert!(err.contains("broken-ci.env"), "names the path: {err}");
    assert_eq!(fx.srv.count(), 0);
}

#[test]
fn ac16_e_undefined_var_warns_one_translated_line_and_still_sends() {
    let fx = Fx::new();
    let (_, file) = fx.request("Get", "{{base}}/{{who}}", &[("X-M", "{{missing}}")]);
    for lang in ["en", "vi"] {
        let mut args = vec![];
        if lang == "vi" {
            args.extend(["--lang", "vi"]);
        }
        let out = fx.send(&file, &args);
        assert_ok(&out);
        assert_eq!(stdout(&out), "/global", "{lang}: stdout is the body only");
        let err = stderr(&out);
        let lines: Vec<&str> = err.lines().filter(|l| !l.trim().is_empty()).collect();
        assert_eq!(lines.len(), 1, "{lang}: one warning line: {err:?}");
        assert!(lines[0].contains("missing"), "{lang}: {err}");
        assert!(
            lines[0].contains(&translated(lang, "template.undefined")),
            "{lang}: {err}"
        );
    }
    assert_ne!(
        translated("en", "template.undefined"),
        translated("vi", "template.undefined"),
        "en and vi warnings differ"
    );
    assert_eq!(fx.srv.count(), 2);
}

#[test]
fn ac16_f_strict_undefined_fails_before_network() {
    let fx = Fx::new();
    let (_, file) = fx.request("Get", "{{base}}/{{who}}", &[("X-M", "{{missing}}")]);
    let out = fx.send(&file, &["--strict"]);
    assert_eq!(code(&out), Some(1));
    let err = stderr(&out);
    assert!(err.contains("template.strict"), "{err}");
    assert!(err.contains(&translated("en", "template.strict")), "{err}");
    assert_eq!(fx.srv.count(), 0);
}

#[test]
fn ac16_f_strict_undefined_in_missing_dependency_fails_before_network() {
    let fx = Fx::new();
    fx.request("Dep", "{{base}}/dep", &[("X-M", "{{missing}}")]);
    let (_, file) = fx.request(
        "Main",
        "{{base}}/main",
        &[("X-T", "{{response(\"Dep\", \"missing\").body}}")],
    );
    let out = fx.send(&file, &["--strict"]);
    assert_eq!(code(&out), Some(1));
    let err = stderr(&out);
    assert!(err.contains("template.strict"), "{err}");
    assert_eq!(fx.srv.count(), 0, "neither Dep nor Main was sent");
}

#[test]
fn ac16_g_without_env_flag_uses_active_env_of_local_yaml() {
    let fx = Fx::new();
    let dev = fx.dev();
    block_on(fx.engine.select_environment(Some(dev))).unwrap();
    let (_, file) = fx.request("Get", "{{base}}/{{who}}", &[]);
    assert_ok(&fx.send(&file, &[]));
    assert_eq!(fx.srv.paths(), vec!["/dev".to_string()]);
}

#[test]
fn ac16_g_without_env_flag_or_active_env_uses_no_env() {
    let fx = Fx::new();
    fx.dev();
    let (_, file) = fx.request("Get", "{{base}}/{{who}}", &[]);
    assert_ok(&fx.send(&file, &[]));
    assert_eq!(fx.srv.paths(), vec!["/global".to_string()]);
}

fn assert_help_lists_flags(lang: &str, out: &Output) {
    assert_ok(out);
    let help = squash(&stdout(out));
    let msgs = ftl(lang, "cli.ftl");
    for (flag, key) in [
        ("--env", "cli-send-env"),
        ("--var", "cli-send-var"),
        ("--env-file", "cli-send-env-file"),
        ("--strict", "cli-send-strict"),
    ] {
        let text = msgs
            .get(key)
            .unwrap_or_else(|| panic!("{lang}/cli.ftl lacks {key}"));
        assert!(
            help.contains(&format!("{flag} ")),
            "{lang}: help lacks {flag}: {help}"
        );
        assert!(
            help.contains(&squash(text)),
            "{lang}: help lacks {key} text {text:?}: {help}"
        );
    }
}

#[test]
fn ac16_h_send_help_lists_new_flags_in_english() {
    let out = sendrook().args(["send", "--help"]).output().unwrap();
    assert_help_lists_flags("en", &out);
}

#[test]
fn ac16_h_send_help_lists_new_flags_in_vietnamese() {
    let out = sendrook()
        .args(["send", "--lang", "vi", "--help"])
        .output()
        .unwrap();
    assert_help_lists_flags("vi", &out);
    let en = ftl("en", "cli.ftl");
    let vi = ftl("vi", "cli.ftl");
    assert_ne!(en.get("cli-send-env"), vi.get("cli-send-env"));
}

// ---------------------------------------------------------------- AC-17

const SECRETS: [&str; 5] = ["s3cr3t-1", "s3cr3t-2", "s3cr3t-3", "s3cr3t-4", "s3cr3t-5"];

/// Request using secrets from env (`a`), global (`b`), `.env` (`SR_SECRET`),
/// `--var` (`c`) and a prompt variable `otp` with default `s3cr3t-5`, plus an
/// undefined `{{missing}}` so the send produces a warning.
fn secret_fixture() -> (Fx, PathBuf) {
    let fx = Fx::new();
    fx.set_globals(vec![
        var("base", &fx.srv.base),
        var("who", "global"),
        var("b", "s3cr3t-2"),
    ]);
    fx.env(
        "Dev",
        vec![var("a", "s3cr3t-1"), prompt_var("otp", "s3cr3t-5")],
    );
    fs::write(fx.root().join(".env"), "SR_SECRET=s3cr3t-3\n").unwrap();
    let (_, file) = fx.request(
        "Secret",
        "{{base}}/{{a}}/{{b}}/{{process.env.SR_SECRET}}/{{c}}/{{otp}}",
        &[("X-M", "{{missing}}")],
    );
    (fx, file)
}

fn assert_no_secret(label: &str, err: &str) {
    for s in SECRETS {
        assert!(!err.contains(s), "{label}: stderr leaks {s}: {err}");
    }
}

#[test]
fn ac17_a_cli_stderr_never_contains_variable_values() {
    let (fx, file) = secret_fixture();

    // Warnings (non-strict) on a successful send.
    let out = fx.send(
        &file,
        &[
            "--env",
            "Dev",
            "--var",
            "c=s3cr3t-4",
            "--var",
            "otp=s3cr3t-4",
        ],
    );
    assert_ok(&out);
    assert!(!stderr(&out).trim().is_empty(), "a warning was printed");
    assert_no_secret("warning", &stderr(&out));
    let head = &fx.srv.heads()[0];
    assert!(
        head.contains("s3cr3t-1") && head.contains("s3cr3t-4"),
        "values did reach the wire: {head}"
    );
    assert_eq!(header_of(head, "x-m").as_deref(), Some("{{missing}}"));

    // `--strict` error.
    let out = fx.send(
        &file,
        &[
            "--env",
            "Dev",
            "--var",
            "c=s3cr3t-4",
            "--var",
            "otp=s3cr3t-4",
            "--strict",
        ],
    );
    assert_eq!(code(&out), Some(1));
    assert!(stderr(&out).contains("template.strict"));
    assert_no_secret("strict", &stderr(&out));

    // Prompt error: the prompt default must not leak either.
    let out = fx.send(&file, &["--env", "Dev", "--var", "c=s3cr3t-4"]);
    assert_eq!(code(&out), Some(1));
    assert!(stderr(&out).contains("template.prompt_required"));
    assert_no_secret("prompt", &stderr(&out));

    // Vietnamese messages too.
    let out = fx.send(
        &file,
        &[
            "--env",
            "Dev",
            "--var",
            "c=s3cr3t-4",
            "--var",
            "otp=s3cr3t-4",
            "--strict",
            "--lang",
            "vi",
        ],
    );
    assert_eq!(code(&out), Some(1));
    assert_no_secret("strict vi", &stderr(&out));
    assert_eq!(fx.srv.count(), 1, "only the non-strict send hit the server");
}
