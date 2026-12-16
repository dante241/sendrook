//! `sendrook send` variable flags end to end: `--env`, `--var`, `--env-file`,
//! `--strict`, `.env` + OS env, prompt variables, translated warnings/errors on
//! stderr and translated help. Workspaces are built through the engine API; a
//! localhost server (127.0.0.1:0, std threads) records every request head and
//! answers `200` with the request path as body. Tests carry the clause code.

use std::collections::{BTreeMap, BTreeSet};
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
use sendrook_engine::i18n::Translator;
use sendrook_engine::{CancellationToken, Engine, ExecutionResult};
use sendrook_model::{
    EnvironmentSelection, Extra, Id, KeyValue, NewItem, ParentRef, RequestEdit, SendContext,
    Variable, WorkspaceTemplate,
};

// ---------- helpers ----------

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

fn sendrook() -> Command {
    let mut cmd = Command::cargo_bin("sendrook").unwrap();
    // Never the machine's user settings (trust, recent workspaces).
    cmd.env(
        "SENDROOK_DATA_DIR",
        concat!(env!("CARGO_TARGET_TMPDIR"), "/cli-data-vars_cli"),
    );
    for var in ["LC_ALL", "LC_MESSAGES", "LANG", "LANGUAGE"] {
        cmd.env_remove(var);
    }
    cmd.timeout(Duration::from_secs(60));
    cmd
}

fn stderr_of(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn assert_exit(out: &Output, code: i32) {
    assert_eq!(
        out.status.code(),
        Some(code),
        "stdout: {:?}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        stderr_of(out)
    );
}

/// Value of message `key` in `locales/<lang>/<file>` (continuation lines joined).
fn ftl_value(lang: &str, file: &str, key: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../locales")
        .join(lang)
        .join(file);
    let source = fs::read_to_string(path).unwrap();
    let mut lines = source.lines().skip_while(|line| {
        line.starts_with(' ') || line.split_once('=').is_none_or(|(id, _)| id.trim() != key)
    });
    let first = lines
        .next()
        .unwrap_or_else(|| panic!("{lang}/{file} lacks {key}"));
    let mut value = first.split_once('=').unwrap().1.trim().to_owned();
    for line in lines.take_while(|l| l.starts_with(' ') && !l.trim().is_empty()) {
        value.push(' ');
        value.push_str(line.trim());
    }
    value
}

/// The CLI's own translation of error `code` with `args` in `lang`.
fn translated(lang: &str, code: &str, args: &[(&str, &str)]) -> String {
    let args: BTreeMap<String, String> = args
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
    Translator::new(lang).error(code, &args)
}

/// Static text of the translation of `code` in `lang`: rendered with a marker
/// for each arg in `args`, split on the markers (and Fluent isolation marks).
fn static_fragments(lang: &str, code: &str, args: &[&str]) -> Vec<String> {
    let marked: Vec<(&str, &str)> = args.iter().map(|k| (*k, "\u{1}")).collect();
    let fragments: Vec<String> = translated(lang, code, &marked)
        .split(['\u{1}', '\u{2068}', '\u{2069}'])
        .map(|f| f.trim().to_owned())
        .filter(|f| !f.is_empty())
        .collect();
    assert!(!fragments.is_empty(), "{code} has static text");
    fragments
}

/// Every file under `dir`, recursively.
fn files(dir: &Path) -> BTreeSet<PathBuf> {
    let mut out = BTreeSet::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            out.extend(files(&path));
        } else {
            out.insert(path);
        }
    }
    out
}

fn squash(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

// ---------- recording server ----------

struct Server {
    base: String,
    heads: Arc<Mutex<Vec<String>>>,
}

impl Server {
    fn start() -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let heads = Arc::new(Mutex::new(Vec::new()));
        let store = Arc::clone(&heads);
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
                    let head = String::from_utf8_lossy(&got).into_owned();
                    let path = head.split_whitespace().nth(1).unwrap_or("/").to_owned();
                    store.lock().unwrap().push(head);
                    let reply = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{path}",
                        path.len()
                    );
                    let _ = s.write_all(reply.as_bytes());
                });
            }
        });
        Server { base, heads }
    }

    fn heads(&self) -> Vec<String> {
        self.heads.lock().unwrap().clone()
    }

    fn count(&self) -> usize {
        self.heads().len()
    }

    fn paths(&self) -> Vec<String> {
        self.heads()
            .iter()
            .map(|h| h.split_whitespace().nth(1).unwrap_or_default().to_owned())
            .collect()
    }
}

// ---------- workspace fixture ----------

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

fn prompt(key: &str, default: &str) -> Variable {
    Variable {
        prompt: true,
        ..var(key, default)
    }
}

/// Workspace with collection `Api`, globals `base` (the server) and `who=global`.
struct Ws {
    dir: tempfile::TempDir,
    engine: Engine,
    collection: Id,
    srv: Server,
}

impl Ws {
    fn new() -> Ws {
        let dir = tempfile::tempdir().unwrap();
        let engine = Engine::new(sendrook_engine::SharedOptions::new(
            sendrook_test_support::memory_stores(),
        ))
        .unwrap();
        block_on(engine.create_workspace(dir.path(), "Vars", WorkspaceTemplate::Empty)).unwrap();
        let (collection, _) =
            block_on(engine.create_item(ParentRef::Workspace, NewItem::Collection, "Api", None))
                .unwrap();
        let ws = Ws {
            dir,
            engine,
            collection,
            srv: Server::start(),
        };
        ws.globals(vec![var("who", "global")]);
        ws
    }

    fn root(&self) -> &Path {
        self.dir.path()
    }

    fn revision(&self) -> u64 {
        block_on(self.engine.environments()).unwrap().revision
    }

    /// Sets globals to `base` plus `extra`.
    fn globals(&self, extra: Vec<Variable>) {
        let mut vars = vec![var("base", &self.srv.base)];
        vars.extend(extra);
        block_on(self.engine.set_globals(vars, self.revision())).unwrap();
    }

    /// Adds environment `name` with `vars`; returns its id.
    fn env(&self, name: &str, vars: Vec<Variable>) -> Id {
        let snap = block_on(
            self.engine
                .create_environment(name.to_owned(), self.revision()),
        )
        .unwrap();
        let mut env = snap
            .environments
            .iter()
            .find(|e| e.name == name)
            .cloned()
            .unwrap();
        env.variables = vars;
        let id = env.id;
        block_on(self.engine.save_environment(env, snap.revision)).unwrap();
        id
    }

    /// Saved request `name` in `Api`; returns its file.
    fn request(&self, name: &str, url: &str, headers: &[(&str, &str)]) -> PathBuf {
        self.saved(name, url, headers).1
    }

    /// Saved request `name` in `Api`; returns its id and file.
    fn saved(&self, name: &str, url: &str, headers: &[(&str, &str)]) -> (Id, PathBuf) {
        let (id, _) = block_on(self.engine.create_item(
            ParentRef::Collection(self.collection),
            NewItem::Request,
            name,
            None,
        ))
        .unwrap();
        block_on(self.engine.edit_request(id, RequestEdit::Url(url.into()))).unwrap();
        if !headers.is_empty() {
            let rows = headers
                .iter()
                .map(|(k, v)| KeyValue {
                    key: (*k).into(),
                    value: (*v).into(),
                    enabled: true,
                    description: None,
                    extra: Extra::new(),
                })
                .collect();
            block_on(self.engine.edit_request(id, RequestEdit::Headers(rows))).unwrap();
        }
        block_on(self.engine.save_request(id)).unwrap();
        (id, self.engine.item_file(id).unwrap())
    }

    fn send(&self, file: &Path, args: &[&str]) -> Output {
        sendrook()
            .arg("send")
            .arg(file)
            .args(args)
            .output()
            .unwrap()
    }
}

// ---------- AC-14.a ----------

#[test]
fn ac14_a_process_env_reads_dotenv_then_child_os_env_dotenv_wins() {
    let ws = Ws::new();
    fs::write(ws.root().join(".env"), "API_KEY=k1\nSR_M3_BOTH=dotenv\n").unwrap();
    let file = ws.request(
        "Env",
        "{{base}}/{{process.env.API_KEY}}/{{process.env.SR_M3_X}}/{{process.env.SR_M3_BOTH}}",
        &[],
    );
    assert!(std::env::var_os("SR_M3_X").is_none());
    let out = sendrook()
        .env("SR_M3_X", "os1")
        .env("SR_M3_BOTH", "os")
        .arg("send")
        .arg(&file)
        .output()
        .unwrap();
    assert_exit(&out, 0);
    assert_eq!(ws.srv.paths(), ["/k1/os1/dotenv"]);
}

// ---------- AC-15.h ----------

#[test]
fn ac15_h_prompt_without_var_exits_1_naming_key_before_network() {
    let ws = Ws::new();
    ws.env("Dev", vec![prompt("otp", "000")]);
    let file = ws.request("Otp", "{{base}}/otp/{{otp}}", &[]);
    let out = ws.send(&file, &["--env", "Dev"]);
    assert_exit(&out, 1);
    let err = stderr_of(&out);
    assert!(err.contains("otp"), "{err}");
    let expected = translated("en", "template.prompt_required", &[("keys", "otp")]);
    assert!(err.contains(&expected), "{expected:?} in {err}");
    assert_eq!(ws.srv.count(), 0);
}

#[test]
fn ac15_h_prompt_answered_by_var_is_sent() {
    let ws = Ws::new();
    ws.env("Dev", vec![prompt("otp", "000")]);
    let file = ws.request("Otp", "{{base}}/otp/{{otp}}", &[]);
    let out = ws.send(&file, &["--env", "Dev", "--var", "otp=1"]);
    assert_exit(&out, 0);
    assert_eq!(ws.srv.paths(), ["/otp/1"]);
}

// ---------- AC-16.a ----------

#[test]
fn ac16_a_env_applies_last_var_wins_stdout_is_body_bytes() {
    let ws = Ws::new();
    ws.env("Dev", vec![var("who", "dev"), var("id", "devid")]);
    let file = ws.request("Get", "{{base}}/{{who}}/{{id}}", &[]);
    let out = ws.send(&file, &["--env", "Dev", "--var", "id=42", "--var", "id=43"]);
    assert_exit(&out, 0);
    assert_eq!(ws.srv.paths(), ["/dev/43"]);
    assert_eq!(out.stdout, b"/dev/43");
}

// ---------- AC-16.b ----------

#[test]
fn ac16_b_var_splits_on_first_equals() {
    let ws = Ws::new();
    let file = ws.request("K", "{{base}}/k-{{k}}-end", &[]);
    assert_exit(&ws.send(&file, &["--var", "k=a=b"]), 0);
    assert_eq!(ws.srv.paths(), ["/k-a=b-end"]);
}

#[test]
fn ac16_b_var_with_empty_value_is_empty() {
    let ws = Ws::new();
    let file = ws.request("K", "{{base}}/k-{{k}}-end", &[]);
    assert_exit(&ws.send(&file, &["--var", "k="]), 0);
    assert_eq!(ws.srv.paths(), ["/k--end"]);
}

#[test]
fn ac16_b_var_without_key_or_equals_is_clap_error_exit_2() {
    let ws = Ws::new();
    let file = ws.request("K", "{{base}}/k-{{k}}-end", &[]);
    for bad in ["=v", "k"] {
        assert_exit(&ws.send(&file, &["--var", bad]), 2);
    }
    assert_eq!(ws.srv.count(), 0);
}

// ---------- AC-16.c ----------

#[test]
fn ac16_c_env_by_ulid() {
    let ws = Ws::new();
    let dev = ws.env("Dev", vec![var("who", "dev")]);
    ws.env("Prod", vec![var("who", "prod")]);
    let file = ws.request("Get", "{{base}}/{{who}}", &[]);
    assert_exit(&ws.send(&file, &["--env", &dev.to_string()]), 0);
    assert_eq!(ws.srv.paths(), ["/dev"]);
}

#[test]
fn ac16_c_unknown_env_is_translated_env_not_found_exit_1() {
    let ws = Ws::new();
    ws.env("Dev", vec![var("who", "dev")]);
    let file = ws.request("Get", "{{base}}/{{who}}", &[]);
    let out = ws.send(&file, &["--env", "Nope"]);
    assert_exit(&out, 1);
    let err = stderr_of(&out);
    let expected = translated("en", "env.not_found", &[("name", "Nope")]);
    assert!(err.contains(&expected), "{expected:?} in {err}");
    assert_eq!(ws.srv.count(), 0);
}

#[test]
fn ac16_c_two_hand_written_envs_named_dev_are_ambiguous_exit_1() {
    let ws = Ws::new();
    let before = files(ws.root());
    let dev = ws.env("Dev", vec![var("who", "dev")]);
    let id = dev.to_string();
    let written: Vec<PathBuf> = files(ws.root())
        .difference(&before)
        .filter(|p| fs::read_to_string(p).is_ok_and(|t| t.contains(&id)))
        .cloned()
        .collect();
    assert_eq!(written.len(), 1, "one new file holds the env: {written:?}");
    let original = &written[0];
    let name = original.file_name().unwrap().to_string_lossy();
    let copy = original.with_file_name(format!("copy-{name}"));
    let text = fs::read_to_string(original).unwrap();
    fs::write(&copy, text.replace(&id, &Id::new().to_string())).unwrap();
    let file = ws.request("Get", "{{base}}/{{who}}", &[]);
    let out = ws.send(&file, &["--env", "Dev"]);
    assert_exit(&out, 1);
    let err = stderr_of(&out);
    let expected = translated("en", "env.ambiguous", &[("name", "Dev")]);
    assert!(err.contains(&expected), "{expected:?} in {err}");
    assert_eq!(ws.srv.count(), 0);
}

// ---------- AC-16.d ----------

#[test]
fn ac16_d_env_file_overrides_environment() {
    let ws = Ws::new();
    ws.env("Dev", vec![var("host", "dev.local")]);
    let ci = ws.root().join("ci.env");
    fs::write(&ci, "host=ci.local\n").unwrap();
    let file = ws.request("Get", "{{base}}/{{host}}", &[]);
    let out = ws.send(&file, &["--env", "Dev", "--env-file", ci.to_str().unwrap()]);
    assert_exit(&out, 0);
    assert_eq!(ws.srv.paths(), ["/ci.local"]);
}

#[test]
fn ac16_d_var_beats_env_file() {
    let ws = Ws::new();
    ws.env("Dev", vec![var("host", "dev.local")]);
    let ci = ws.root().join("ci.env");
    fs::write(&ci, "host=ci.local\n").unwrap();
    let file = ws.request("Get", "{{base}}/{{host}}", &[]);
    let args = [
        "--env",
        "Dev",
        "--env-file",
        ci.to_str().unwrap(),
        "--var",
        "host=cli.local",
    ];
    assert_exit(&ws.send(&file, &args), 0);
    assert_eq!(ws.srv.paths(), ["/cli.local"]);
}

#[test]
fn ac16_d_missing_env_file_is_env_file_invalid_exit_1() {
    let ws = Ws::new();
    let file = ws.request("Get", "{{base}}/{{who}}", &[]);
    let missing = ws.root().join("absent-ci.env");
    let out = ws.send(&file, &["--env-file", missing.to_str().unwrap()]);
    assert_exit(&out, 1);
    let err = stderr_of(&out);
    assert!(err.contains("absent-ci.env"), "names the path: {err}");
    for f in static_fragments("en", "vars.env_file_invalid", &["path"]) {
        assert!(err.contains(&f), "{f:?} in {err}");
    }
    assert_eq!(ws.srv.count(), 0);
}

#[test]
fn ac16_d_broken_env_file_line_is_env_file_invalid_exit_1() {
    let ws = Ws::new();
    let ci = ws.root().join("broken-ci.env");
    fs::write(&ci, "host=ok\nnot a dotenv line\n").unwrap();
    let file = ws.request("Get", "{{base}}/{{who}}", &[]);
    let out = ws.send(&file, &["--env-file", ci.to_str().unwrap()]);
    assert_exit(&out, 1);
    let err = stderr_of(&out);
    assert!(err.contains("broken-ci.env"), "names the path: {err}");
    for f in static_fragments("en", "vars.env_file_invalid", &["path", "line"]) {
        assert!(err.contains(&f), "{f:?} in {err}");
    }
    assert_eq!(ws.srv.count(), 0);
}

// ---------- AC-16.e ----------

#[test]
fn ac16_e_undefined_var_warns_one_line_en_default_vi_with_lang_and_sends() {
    let ws = Ws::new();
    let file = ws.request("Get", "{{base}}/{{who}}", &[("X-M", "{{missing}}")]);
    let mut lines = vec![];
    for args in [&[][..], &["--lang", "vi"][..]] {
        let out = ws.send(&file, args);
        assert_exit(&out, 0);
        assert_eq!(out.stdout, b"/global", "{args:?}: stdout is only the body");
        let err = stderr_of(&out);
        let warning: Vec<&str> = err.lines().filter(|l| !l.trim().is_empty()).collect();
        assert_eq!(warning.len(), 1, "{args:?}: one warning line: {err:?}");
        assert!(warning[0].contains("missing"), "{args:?}: {err}");
        lines.push(warning[0].to_owned());
    }
    assert_ne!(lines[0], lines[1], "vi warning is not the en text");
    assert_eq!(ws.srv.count(), 2, "both sends reached the server");
}

// ---------- AC-16.f ----------

#[test]
fn ac16_f_strict_undefined_in_main_request_fails_before_network() {
    let ws = Ws::new();
    let file = ws.request("Get", "{{base}}/{{who}}", &[("X-M", "{{missing}}")]);
    let out = ws.send(&file, &["--strict"]);
    assert_exit(&out, 1);
    let err = stderr_of(&out);
    assert!(err.contains("template.strict"), "{err}");
    assert_eq!(ws.srv.count(), 0);
}

#[test]
fn ac16_f_strict_undefined_in_missing_dependency_fails_before_network() {
    let ws = Ws::new();
    ws.request("Dep", "{{base}}/dep", &[("X-M", "{{missing}}")]);
    let file = ws.request(
        "Main",
        "{{base}}/main",
        &[("X-T", "{{response(\"Dep\", \"missing\").body}}")],
    );
    let out = ws.send(&file, &["--strict"]);
    assert_exit(&out, 1);
    let err = stderr_of(&out);
    assert!(err.contains("template.strict"), "{err}");
    assert_eq!(ws.srv.count(), 0, "neither Dep nor Main was sent");
}

/// A malformed `response(...)` (unknown selector) is a warning, so `--strict`
/// stops before any request.
#[test]
fn ac16_f_strict_malformed_response_fails_before_network() {
    let ws = Ws::new();
    ws.request("Dep", "{{base}}/dep", &[]);
    let file = ws.request(
        "Main",
        "{{base}}/main",
        &[("X-T", "{{response(\"Dep\").token}}")],
    );
    let out = ws.send(&file, &["--strict"]);
    assert_exit(&out, 1);
    let err = stderr_of(&out);
    assert!(err.contains("template.strict"), "{err}");
    assert_eq!(ws.srv.count(), 0, "neither Dep nor Main was sent");
}

/// AC-16.a with a chain: the dependency is sent first, stdout holds only the
/// main response body bytes.
#[test]
fn ac16_a_stdout_is_only_main_body_when_a_dependency_was_sent() {
    let ws = Ws::new();
    ws.request("Dep", "{{base}}/dep", &[]);
    let file = ws.request(
        "Main",
        "{{base}}/main",
        &[("X-T", "{{response(\"Dep\", \"missing\").body}}")],
    );
    let out = ws.send(&file, &[]);
    assert_exit(&out, 0);
    assert_eq!(ws.srv.paths(), ["/dep", "/main"]);
    assert!(
        ws.srv.heads()[1].to_ascii_lowercase().contains("x-t: /dep"),
        "{:?}",
        ws.srv.heads()
    );
    assert_eq!(out.stdout, b"/main");
}

/// AC-16.f + D16: a warning known only after the dependency answered (text
/// body + JSONPath) fails `--strict` before the main request is sent.
#[test]
fn ac16_f_strict_warning_after_dependency_fails_before_main_request() {
    let ws = Ws::new();
    ws.request("Dep", "{{base}}/dep", &[]);
    let file = ws.request(
        "Main",
        "{{base}}/main",
        &[("X-T", "{{response(\"Dep\", \"missing\").body.token}}")],
    );
    let out = ws.send(&file, &["--strict"]);
    assert_exit(&out, 1);
    let err = stderr_of(&out);
    assert!(err.contains("template.strict"), "{err}");
    assert!(out.stdout.is_empty(), "no body printed");
    assert_eq!(ws.srv.paths(), ["/dep"], "Main not sent");
}

// ---------- AC-16.g ----------

#[test]
fn ac16_g_without_env_flag_uses_active_env() {
    let ws = Ws::new();
    let dev = ws.env("Dev", vec![var("who", "dev")]);
    block_on(ws.engine.select_environment(Some(dev))).unwrap();
    let file = ws.request("Get", "{{base}}/{{who}}", &[]);
    assert_exit(&ws.send(&file, &[]), 0);
    assert_eq!(ws.srv.paths(), ["/dev"]);
}

#[test]
fn ac16_g_without_env_flag_or_active_env_uses_no_env() {
    let ws = Ws::new();
    ws.env("Dev", vec![var("who", "dev")]);
    let file = ws.request("Get", "{{base}}/{{who}}", &[]);
    assert_exit(&ws.send(&file, &[]), 0);
    assert_eq!(ws.srv.paths(), ["/global"]);
}

// ---------- AC-16.h ----------

fn assert_help(lang: &str, args: &[&str]) {
    let out = sendrook().args(args).output().unwrap();
    assert_exit(&out, 0);
    let help = squash(&String::from_utf8_lossy(&out.stdout));
    for (flag, key) in [
        ("--env ", "cli-send-env"),
        ("--var ", "cli-send-var"),
        ("--env-file ", "cli-send-env-file"),
        ("--strict ", "cli-send-strict"),
    ] {
        let text = squash(&ftl_value(lang, "cli.ftl", key));
        assert!(help.contains(flag), "{lang}: help lacks {flag}: {help}");
        assert!(
            help.contains(&text),
            "{lang}: help lacks {key} {text:?}: {help}"
        );
    }
}

#[test]
fn ac16_h_send_help_lists_variable_flags_in_english() {
    assert_help("en", &["send", "--help"]);
}

#[test]
fn ac16_h_send_help_lists_variable_flags_in_vietnamese() {
    assert_help("vi", &["send", "--lang", "vi", "--help"]);
}

// ---------- AC-17.a ----------

const SECRETS: [&str; 5] = ["s3cr3t-1", "s3cr3t-2", "s3cr3t-3", "s3cr3t-4", "s3cr3t-5"];

/// `s3cr3t-1` env `Dev`, `-2` global, `-3` `.env`, `-4` `--var c`, `-5` prompt
/// answer `otp`; plus an undefined `{{missing}}` so a warning is produced.
/// Returns the workspace, request id, request file and `Dev` id.
fn secret_ws() -> (Ws, Id, PathBuf, Id) {
    let ws = Ws::new();
    ws.globals(vec![var("who", "global"), var("b", "s3cr3t-2")]);
    let dev = ws.env("Dev", vec![var("a", "s3cr3t-1"), prompt("otp", "000")]);
    fs::write(ws.root().join(".env"), "SR_SECRET=s3cr3t-3\n").unwrap();
    let (id, file) = ws.saved(
        "Secret",
        "{{base}}/{{a}}/{{b}}/{{process.env.SR_SECRET}}/{{c}}/{{otp}}",
        &[("X-M", "{{missing}}")],
    );
    (ws, id, file, dev)
}

/// Runs the same send in-process through `Engine::execute`; returns every
/// `Diagnostic` message/arg or `EngineError` Display/arg text it produced.
fn engine_texts(ws: &Ws, id: Id, dev: Id, answer: bool, strict: bool) -> String {
    let ctx = SendContext {
        environment: EnvironmentSelection::Id(dev),
        overrides: BTreeMap::from([("c".to_owned(), "s3cr3t-4".to_owned())]),
        prompt_answers: if answer {
            BTreeMap::from([("otp".to_owned(), "s3cr3t-5".to_owned())])
        } else {
            BTreeMap::new()
        },
        strict,
        ..SendContext::default()
    };
    let mut texts = vec![];
    match block_on(ws.engine.execute(id, ctx, CancellationToken::new())) {
        Ok(ExecutionResult::Completed { warnings, .. }) => {
            assert!(!warnings.is_empty(), "engine warned about {{{{missing}}}}");
            for d in warnings {
                texts.push(d.message);
                texts.extend(d.args.into_values());
            }
        }
        Ok(ExecutionResult::Cancelled) => panic!("not cancelled"),
        Err(e) => {
            texts.push(e.to_string());
            texts.extend(e.args().into_values());
        }
    }
    texts.join("\n")
}

const SECRET_ARGS: [&str; 6] = [
    "--env",
    "Dev",
    "--var",
    "c=s3cr3t-4",
    "--var",
    "otp=s3cr3t-5",
];

fn assert_no_secret(label: &str, text: &str) {
    for s in SECRETS {
        assert!(!text.contains(s), "{label} leaks {s}: {text}");
    }
}

#[test]
fn ac17_a_warning_stderr_has_no_variable_values() {
    let (ws, id, file, dev) = secret_ws();
    assert_no_secret("engine warning", &engine_texts(&ws, id, dev, true, false));
    let out = ws.send(&file, &SECRET_ARGS);
    assert_exit(&out, 0);
    let err = stderr_of(&out);
    assert!(err.contains("missing"), "a warning was printed: {err}");
    assert_no_secret("stderr", &err);
    let wire = "/s3cr3t-1/s3cr3t-2/s3cr3t-3/s3cr3t-4/s3cr3t-5";
    assert_eq!(ws.srv.paths(), [wire, wire], "values did reach the wire");
}

#[test]
fn ac17_a_strict_stderr_has_missing_but_no_variable_values() {
    let (ws, id, file, dev) = secret_ws();
    assert_no_secret("engine strict", &engine_texts(&ws, id, dev, true, true));
    for lang in ["en", "vi"] {
        let mut args = SECRET_ARGS.to_vec();
        args.extend(["--strict", "--lang", lang]);
        let out = ws.send(&file, &args);
        assert_exit(&out, 1);
        let err = stderr_of(&out);
        assert!(err.contains("missing"), "{lang}: {err}");
        assert_no_secret("stderr", &err);
    }
    assert_eq!(ws.srv.count(), 0);
}

#[test]
fn ac17_a_prompt_error_stderr_has_no_variable_values() {
    let (ws, id, file, dev) = secret_ws();
    assert_no_secret("engine prompt", &engine_texts(&ws, id, dev, false, false));
    let out = ws.send(&file, &["--env", "Dev", "--var", "c=s3cr3t-4"]);
    assert_exit(&out, 1);
    let err = stderr_of(&out);
    assert!(err.contains("otp"), "{err}");
    assert_no_secret("stderr", &err);
    assert_eq!(ws.srv.count(), 0);
}
