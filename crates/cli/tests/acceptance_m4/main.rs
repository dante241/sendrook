#![cfg(feature = "acceptance")]
//! Phase M4 (import-export) acceptance suite for the CLI, black-box through the
//! `sendrook` binary: `sendrook import <FILE> --workspace <DIR> [--dry-run]` and
//! `sendrook export <PATH> --as <ID> [--env <NAME>] [-o <FILE>]` (AC-13). Expected
//! snippet/Postman text comes from an in-process engine on the same workspace.
//! Fixtures are the hand-built ones of `crates/import/tests/acceptance_m4/fixtures/`.
//!
//! Run: `cargo test -p sendrook-cli --features acceptance --test acceptance m4::`.

use std::collections::BTreeMap;
use std::fs;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::process::Output;
use std::sync::Arc;
use std::task::{Context, Poll, Wake};
use std::time::Duration;

use assert_cmd::Command;
use sendrook_engine::{Engine, EngineShared, SharedOptions};
use sendrook_model::{
    EnvironmentSelection, ExportFormat, Id, SnippetLang, TreeNode, Variable, WorkspaceTemplate,
};
use sendrook_storage::{MemoryStore, SecretStore};

// ---------------------------------------------------------------- helpers

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn fixture(name: &str) -> PathBuf {
    repo()
        .join("crates/import/tests/acceptance_m4/fixtures")
        .join(name)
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

/// Literal text of message `key` of `file` in `lang`.
fn message(lang: &str, file: &str, key: &str) -> String {
    let msgs = ftl(lang, file);
    let value = msgs
        .get(key)
        .unwrap_or_else(|| panic!("{lang}/{file} lacks {key}"));
    let lit = literal(value);
    assert!(!lit.is_empty(), "{lang}: {key} has literal text");
    lit
}

/// Literal text of the translation of error/warning `code` in `lang`.
fn translated(lang: &str, code: &str) -> String {
    message(lang, "errors.ftl", &code.replace('.', "-"))
}

fn sendrook() -> Command {
    let mut cmd = Command::cargo_bin("sendrook").unwrap();
    // Never the machine's user settings (trust, recent workspaces).
    cmd.env(
        "SENDROOK_DATA_DIR",
        concat!(env!("CARGO_TARGET_TMPDIR"), "/cli-data-acceptance_m4"),
    );
    cmd.env_remove("LC_ALL")
        .env_remove("LC_MESSAGES")
        .env_remove("LANG")
        .env_remove("LANGUAGE")
        .env("SENDROOK_SECRET_STORE", "none")
        .timeout(Duration::from_secs(60));
    cmd
}

fn run(args: &[&str]) -> Output {
    sendrook().args(args).output().unwrap()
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

fn assert_ok(out: &Output) {
    assert_eq!(code(out), Some(0), "stderr: {}", stderr(out));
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

/// Every file under `dir` with its bytes.
fn files(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn walk(dir: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, out);
            } else {
                out.insert(path.clone(), fs::read(&path).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, &mut out);
    out
}

fn engine() -> Engine {
    let store = Arc::new(MemoryStore::default()) as Arc<dyn SecretStore>;
    Engine::with_shared(
        EngineShared::new(SharedOptions {
            secret_store: std::sync::Arc::new(sendrook_storage::OneStore(store)),
            ..SharedOptions::new(sendrook_test_support::memory_stores())
        })
        .unwrap(),
    )
}

/// An empty workspace on disk.
fn empty_workspace() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    block_on(engine().create_workspace(dir.path(), "M4 Cli", WorkspaceTemplate::Empty)).unwrap();
    dir
}

fn import(ws: &Path, file: &str, extra: &[&str]) -> Output {
    let fixture = fixture(file);
    let mut args = vec![
        "import",
        fixture.to_str().unwrap(),
        "--workspace",
        ws.to_str().unwrap(),
    ];
    args.extend_from_slice(extra);
    run(&args)
}

fn find_node<'a>(nodes: &'a [TreeNode], name: &str) -> Option<&'a TreeNode> {
    nodes.iter().find_map(|n| {
        if n.name == name {
            Some(n)
        } else {
            find_node(&n.children, name)
        }
    })
}

/// Workspace with the Shop API collection imported through the CLI and an in-process
/// engine opened on it.
struct Shop {
    /// Keeps the temp workspace alive for the test.
    _dir: tempfile::TempDir,
    engine: Engine,
}

impl Shop {
    fn new() -> Shop {
        let dir = empty_workspace();
        assert_ok(&import(dir.path(), "shop.postman_collection.json", &[]));
        let engine = engine();
        block_on(engine.open_workspace(dir.path())).unwrap();
        Shop { _dir: dir, engine }
    }

    fn id(&self, name: &str) -> Id {
        let tree = block_on(self.engine.tree()).unwrap();
        find_node(&tree.nodes, name)
            .unwrap_or_else(|| panic!("no {name} in the imported tree"))
            .id
    }

    fn file(&self, name: &str) -> PathBuf {
        self.engine.item_file(self.id(name)).unwrap()
    }

    /// Adds environment `Dev` with `baseUrl`; returns its id.
    fn dev(&self) -> Id {
        let snap = block_on(self.engine.environments()).unwrap();
        let snap = block_on(self.engine.create_environment("Dev".into(), snap.revision)).unwrap();
        let mut env = snap
            .environments
            .iter()
            .find(|e| e.name == "Dev")
            .cloned()
            .unwrap();
        env.variables = vec![Variable {
            key: "baseUrl".into(),
            value: "https://dev.cli.test".into(),
            enabled: true,
            prompt: false,
            secret: false,
            description: None,
            extra: Default::default(),
        }];
        let id = env.id;
        block_on(self.engine.save_environment(env, snap.revision)).unwrap();
        id
    }
}

// ---------------------------------------------------------------- AC-13

#[test]
fn ac13_a_import_writes_workspace_prints_counts_and_translated_warnings() {
    let ws = empty_workspace();
    let out = import(ws.path(), "shop.postman_collection.json", &[]);
    assert_ok(&out);
    let text = stdout(&out);
    assert_eq!(
        text.trim_end().lines().count(),
        1,
        "one summary line: {text}"
    );
    assert!(
        text.contains(&message("en", "cli.ftl", "cli-import-source")),
        "{text}"
    );
    for n in ["1", "2", "6"] {
        assert!(text.contains(n), "count {n} missing: {text}");
    }
    let err = stderr(&out);
    assert!(
        err.contains(&translated("en", "import.auth_unsupported")),
        "{err}"
    );

    let engine = engine();
    block_on(engine.open_workspace(ws.path())).unwrap();
    let tree = block_on(engine.tree()).unwrap();
    assert!(find_node(&tree.nodes, "Shop API").is_some());

    let vi_ws = empty_workspace();
    let vi = import(
        vi_ws.path(),
        "shop.postman_collection.json",
        &["--lang", "vi"],
    );
    assert_ok(&vi);
    assert_ne!(stdout(&vi), text, "summary not translated");
    assert!(
        stderr(&vi).contains(&translated("vi", "import.auth_unsupported")),
        "{}",
        stderr(&vi)
    );
}

#[test]
fn ac13_b_dry_run_prints_counts_and_writes_nothing() {
    let ws = empty_workspace();
    let before = files(ws.path());
    let out = import(ws.path(), "shop.postman_collection.json", &["--dry-run"]);
    assert_ok(&out);
    assert!(stdout(&out).contains('6'), "{}", stdout(&out));
    assert_eq!(files(ws.path()), before, "dry run wrote files");
}

#[test]
fn ac13_c_broken_file_and_non_workspace_exit_1() {
    let ws = empty_workspace();
    let tmp = tempfile::tempdir().unwrap();
    let broken = tmp.path().join("broken.json");
    fs::write(&broken, "{\n  \"info\": {\n    \"name\": ,\n  }\n}\n").unwrap();
    let before = files(ws.path());
    let out = run(&[
        "import",
        broken.to_str().unwrap(),
        "--workspace",
        ws.path().to_str().unwrap(),
    ]);
    assert_eq!(code(&out), Some(1), "{}", stderr(&out));
    let err = stderr(&out);
    assert!(err.contains(&translated("en", "import.json")), "{err}");
    assert!(err.contains('3'), "line of the error: {err}");
    assert_eq!(files(ws.path()), before);

    let out = run(&[
        "import",
        fixture("shop.postman_collection.json").to_str().unwrap(),
        "--workspace",
        tmp.path().to_str().unwrap(),
    ]);
    assert_eq!(code(&out), Some(1), "{}", stderr(&out));
}

#[test]
fn ac13_d_snippet_to_stdout_equals_engine_text_plus_one_newline() {
    let shop = Shop::new();
    let dev = shop.dev();
    let list = shop.id("List orders");
    let file = shop.file("List orders");
    let file = file.to_str().unwrap();

    let out = run(&["export", file, "--as", "python-requests"]);
    assert_ok(&out);
    let want = block_on(shop.engine.export_snippet(
        list,
        SnippetLang::PythonRequests,
        EnvironmentSelection::Active,
    ))
    .unwrap();
    assert_eq!(stdout(&out), format!("{}\n", want.text));

    let out = run(&["export", file, "--as", "python-requests", "--env", "Dev"]);
    assert_ok(&out);
    let want = block_on(shop.engine.export_snippet(
        list,
        SnippetLang::PythonRequests,
        EnvironmentSelection::Id(dev),
    ))
    .unwrap();
    assert!(want.text.contains("https://dev.cli.test"), "{}", want.text);
    assert_eq!(stdout(&out), format!("{}\n", want.text));
}

#[test]
fn ac13_e_postman_to_file_or_stdout_equals_engine_export() {
    let shop = Shop::new();
    let collection = shop.id("Shop API");
    let dir = shop.file("Shop API");
    let dir = if dir.is_dir() {
        dir
    } else {
        dir.parent().unwrap().to_path_buf()
    };
    let want = block_on(shop.engine.export_items(collection, ExportFormat::Postman)).unwrap();

    let tmp = tempfile::tempdir().unwrap();
    let out_file = tmp.path().join("out.json");
    let out = run(&[
        "export",
        dir.to_str().unwrap(),
        "--as",
        "postman",
        "-o",
        out_file.to_str().unwrap(),
    ]);
    assert_ok(&out);
    assert_eq!(fs::read_to_string(&out_file).unwrap(), want.text);

    let out = run(&["export", dir.to_str().unwrap(), "--as", "postman"]);
    assert_ok(&out);
    assert_eq!(stdout(&out).trim_end(), want.text.trim_end());
}

#[test]
fn ac13_f_unknown_format_is_usage_error_and_postman_needs_a_container() {
    let shop = Shop::new();
    let file = shop.file("List orders");
    let out = run(&["export", file.to_str().unwrap(), "--as", "cobol"]);
    assert_eq!(code(&out), Some(2), "{}", stderr(&out));
    let err = stderr(&out);
    let mut ids: Vec<&str> = SnippetLang::ALL.into_iter().map(SnippetLang::id).collect();
    ids.push("postman");
    assert_eq!(ids.len(), 13);
    for id in ids {
        assert!(err.contains(id), "{id} not listed: {err}");
    }

    let out = run(&["export", file.to_str().unwrap(), "--as", "postman"]);
    assert_eq!(code(&out), Some(1), "{}", stderr(&out));
    assert!(
        stderr(&out).contains(&translated("en", "export.not_a_container")),
        "{}",
        stderr(&out)
    );
}
