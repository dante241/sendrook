//! T15: `sendrook import` and `sendrook export` end to end — AC-13.a–f. Expected
//! outputs are computed in process through the engine (`import_preview_paths`,
//! `export_snippet`, `export_items`) and the CLI's translator.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::process::Output;
use std::sync::Arc;
use std::task::{Context, Poll, Wake};
use std::time::Duration;

use assert_cmd::Command;
use sendrook_engine::Engine;
use sendrook_engine::i18n::Translator;
use sendrook_model::{
    EnvironmentSelection, ExportFormat, Extra, Id, ImportBatch, ImportFormat, ImportItemKind,
    ImportSource, ParentRef, SnippetLang, TreeNode, Variable, WorkspaceTemplate,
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
        concat!(env!("CARGO_TARGET_TMPDIR"), "/cli-data-interop_cli"),
    );
    for var in ["LC_ALL", "LC_MESSAGES", "LANG", "LANGUAGE"] {
        cmd.env_remove(var);
    }
    // Never the OS keychain: an import holding secrets would write to it.
    cmd.env("SENDROOK_SECRET_STORE", "none");
    cmd.timeout(Duration::from_secs(60));
    cmd
}

fn run(args: &[&str]) -> Output {
    sendrook().args(args).output().unwrap()
}

fn stdout_of(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr_of(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn assert_exit(out: &Output, code: i32) {
    assert_eq!(
        out.status.code(),
        Some(code),
        "stdout: {}\nstderr: {}",
        stdout_of(out),
        stderr_of(out)
    );
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/interop")
        .join(name)
}

fn shop_file() -> PathBuf {
    fixture("shop.postman_collection.json")
}

fn broken_file() -> PathBuf {
    fixture("broken.postman_collection.json")
}

fn s(p: &Path) -> &str {
    p.to_str().unwrap()
}

/// `text` with exactly one trailing newline.
fn one_newline(text: &str) -> String {
    format!("{}\n", text.trim_end_matches('\n'))
}

/// Every file under `dir` with its bytes, recursively.
fn snapshot(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            out.extend(snapshot(&path));
        } else {
            let bytes = fs::read(&path).unwrap();
            out.insert(path, bytes);
        }
    }
    out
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

/// A new empty workspace.
fn empty_workspace() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    block_on(engine.create_workspace(dir.path(), "Target", WorkspaceTemplate::Empty)).unwrap();
    dir
}

/// The import batch of `file` as the engine computes it, in a throwaway workspace.
fn preview_of(file: &Path) -> ImportBatch {
    let dir = empty_workspace();
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    block_on(engine.open_workspace(dir.path())).unwrap();
    block_on(engine.import_preview_paths(vec![file.to_path_buf()])).unwrap()
}

/// The single source of `file`'s import batch.
fn source_of(file: &Path) -> ImportSource {
    let mut batch = preview_of(file);
    assert_eq!(batch.sources.len(), 1, "{batch:?}");
    batch.sources.remove(0)
}

fn counts(source: &ImportSource) -> BTreeMap<String, String> {
    let kind = |k: ImportItemKind| source.items.iter().filter(|i| i.kind == k).count();
    let format = match source.format {
        Some(ImportFormat::PostmanCollection) => "postman_collection",
        other => panic!("fixture format {other:?}"),
    };
    [
        ("name", source.name.clone()),
        ("format", format.to_owned()),
        ("collections", kind(ImportItemKind::Collection).to_string()),
        (
            "folders",
            source
                .items
                .iter()
                .map(|i| i.folders)
                .sum::<u32>()
                .to_string(),
        ),
        (
            "requests",
            source
                .items
                .iter()
                .map(|i| i.requests)
                .sum::<u32>()
                .to_string(),
        ),
        (
            "environments",
            kind(ImportItemKind::Environment).to_string(),
        ),
        ("examples", source.examples.to_string()),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v))
    .collect()
}

/// The CLI's line for the one source `file` in `lang`.
fn summary(lang: &str, file: &Path) -> String {
    Translator::new(lang).message("cli-import-source", &counts(&source_of(file)))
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

/// Workspace holding the imported "Shop API" fixture and environment `Dev`
/// (`host = dev.test`); no environment is active.
struct Shop {
    dir: tempfile::TempDir,
    list_orders: PathBuf,
    collection_dir: PathBuf,
}

fn shop() -> Shop {
    let dir = tempfile::tempdir().unwrap();
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    block_on(engine.create_workspace(dir.path(), "Shop", WorkspaceTemplate::Empty)).unwrap();
    let batch = block_on(engine.import_preview_paths(vec![shop_file()])).unwrap();
    let keys = batch
        .sources
        .iter()
        .flat_map(|s| &s.items)
        .map(|i| i.key.clone());
    let revision = block_on(engine.environments()).unwrap().revision;
    block_on(engine.import_commit(batch.id, ParentRef::Workspace, keys.collect(), revision))
        .unwrap();

    let revision = block_on(engine.environments()).unwrap().revision;
    let snap = block_on(engine.create_environment("Dev".into(), revision)).unwrap();
    let mut dev = snap
        .environments
        .iter()
        .find(|e| e.name == "Dev")
        .cloned()
        .unwrap();
    dev.variables = vec![var("host", "dev.test")];
    block_on(engine.save_environment(dev, snap.revision)).unwrap();

    let tree = block_on(engine.tree()).unwrap();
    let id_of = |name: &str| -> Id {
        find_node(&tree.nodes, name)
            .unwrap_or_else(|| panic!("no {name} in {tree:?}"))
            .id
    };
    let list_orders = engine.item_file(id_of("List orders")).unwrap();
    let collection_dir = engine
        .item_file(id_of("Shop API"))
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf();
    Shop {
        dir,
        list_orders,
        collection_dir,
    }
}

/// `export_snippet` of the request in `file` with `env` (`--env` resolution as
/// `send`: by name or id, else the active environment), from a fresh engine.
fn engine_snippet(file: &Path, lang: SnippetLang, env: Option<&str>) -> sendrook_model::Snippet {
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    let id = engine.open_item_path(file).unwrap();
    let env = match env {
        Some(name) => EnvironmentSelection::Id(engine.find_environment_blocking(name).unwrap()),
        None => EnvironmentSelection::Active,
    };
    block_on(engine.export_snippet(id, lang, env)).unwrap()
}

/// `export_items(Postman)` of the collection or folder in `dir`, from a fresh engine.
fn engine_postman(dir: &Path) -> sendrook_model::Exported {
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    let id = engine.open_item_path(dir).unwrap();
    block_on(engine.export_items(id, ExportFormat::Postman)).unwrap()
}

// ---------- AC-13.a ----------

#[test]
fn ac_13_a_import_exits_0() {
    let ws = empty_workspace();
    let out = run(&["import", s(&shop_file()), "--workspace", s(ws.path())]);
    assert_exit(&out, 0);
}

#[test]
fn ac_13_a_import_writes_collection_into_workspace() {
    let ws = empty_workspace();
    let out = run(&["import", s(&shop_file()), "--workspace", s(ws.path())]);
    assert_exit(&out, 0);
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    let snap = block_on(engine.open_workspace(ws.path())).unwrap();
    assert!(
        snap.tree.nodes.iter().any(|n| n.name == "Shop API"),
        "{:?}",
        snap.tree.nodes
    );
}

#[test]
fn ac_13_a_import_stdout_is_one_count_line() {
    let ws = empty_workspace();
    let out = run(&["import", s(&shop_file()), "--workspace", s(ws.path())]);
    assert_exit(&out, 0);
    assert_eq!(stdout_of(&out), one_newline(&summary("en", &shop_file())));
}

#[test]
fn ac_13_a_import_count_line_follows_lang() {
    let ws = empty_workspace();
    let out = run(&[
        "import",
        s(&shop_file()),
        "--workspace",
        s(ws.path()),
        "--lang",
        "vi",
    ]);
    assert_exit(&out, 0);
    let vi = summary("vi", &shop_file());
    assert_ne!(
        vi,
        summary("en", &shop_file()),
        "vi and en count lines differ"
    );
    assert_eq!(stdout_of(&out), one_newline(&vi));
}

#[test]
fn ac_13_a_import_warnings_translated_on_stderr() {
    let preview = source_of(&shop_file());
    assert!(!preview.warnings.is_empty(), "fixture has import warnings");
    let ws = empty_workspace();
    let out = run(&["import", s(&shop_file()), "--workspace", s(ws.path())]);
    assert_exit(&out, 0);
    let err = stderr_of(&out);
    let t = Translator::new("en");
    for w in &preview.warnings {
        let line = t.diagnostic(w);
        assert!(err.contains(&line), "{line:?} in {err}");
    }
}

#[test]
fn ac_13_a_import_warnings_in_vietnamese_with_lang_vi() {
    let preview = source_of(&shop_file());
    assert!(!preview.warnings.is_empty(), "fixture has import warnings");
    let ws = empty_workspace();
    let out = run(&[
        "import",
        s(&shop_file()),
        "--workspace",
        s(ws.path()),
        "--lang",
        "vi",
    ]);
    assert_exit(&out, 0);
    let err = stderr_of(&out);
    let (vi, en) = (Translator::new("vi"), Translator::new("en"));
    for w in &preview.warnings {
        let line = vi.diagnostic(w);
        assert_ne!(line, en.diagnostic(w), "vi and en warnings differ");
        assert!(err.contains(&line), "{line:?} in {err}");
    }
}

// ---------- AC-13.b ----------

#[test]
fn ac_13_b_dry_run_exits_0() {
    let ws = empty_workspace();
    let out = run(&[
        "import",
        s(&shop_file()),
        "--workspace",
        s(ws.path()),
        "--dry-run",
    ]);
    assert_exit(&out, 0);
}

#[test]
fn ac_13_b_dry_run_prints_counts() {
    let ws = empty_workspace();
    let out = run(&[
        "import",
        s(&shop_file()),
        "--workspace",
        s(ws.path()),
        "--dry-run",
    ]);
    assert_exit(&out, 0);
    let line = summary("en", &shop_file());
    assert!(
        stdout_of(&out).contains(&line),
        "{line:?} in {}",
        stdout_of(&out)
    );
}

#[test]
fn ac_13_b_dry_run_changes_no_file() {
    let ws = empty_workspace();
    let before = snapshot(ws.path());
    let out = run(&[
        "import",
        s(&shop_file()),
        "--workspace",
        s(ws.path()),
        "--dry-run",
    ]);
    assert_exit(&out, 0);
    assert_eq!(snapshot(ws.path()), before);
}

// ---------- AC-13.c ----------

#[test]
fn ac_13_c_broken_json_exits_1() {
    let ws = empty_workspace();
    let out = run(&["import", s(&broken_file()), "--workspace", s(ws.path())]);
    assert_exit(&out, 1);
}

#[test]
fn ac_13_c_broken_json_prints_translated_import_json_with_line() {
    let e = source_of(&broken_file()).error.expect("a source error");
    assert_eq!(e.code, "import.json");
    assert!(e.detail.contains_key("line"), "{:?}", e.detail);
    for lang in ["en", "vi"] {
        let ws = empty_workspace();
        let out = run(&[
            "import",
            s(&broken_file()),
            "--workspace",
            s(ws.path()),
            "--lang",
            lang,
        ]);
        assert_exit(&out, 1);
        let expected = Translator::new(lang).error(&e.code, &e.detail);
        let err = stderr_of(&out);
        assert!(err.contains(&expected), "{lang}: {expected:?} in {err}");
    }
}

#[test]
fn ac_13_c_broken_json_writes_nothing() {
    let ws = empty_workspace();
    let before = snapshot(ws.path());
    let out = run(&["import", s(&broken_file()), "--workspace", s(ws.path())]);
    assert_exit(&out, 1);
    assert_eq!(snapshot(ws.path()), before);
}

#[test]
fn ac_13_c_workspace_flag_not_a_workspace_exits_1() {
    let dir = tempfile::tempdir().unwrap();
    let out = run(&["import", s(&shop_file()), "--workspace", s(dir.path())]);
    assert_exit(&out, 1);
}

// ---------- AC-13.d ----------

#[test]
fn ac_13_d_snippet_stdout_is_engine_snippet_active_env() {
    let shop = shop();
    let out = run(&["export", s(&shop.list_orders), "--as", "python-requests"]);
    assert_exit(&out, 0);
    let snippet = engine_snippet(&shop.list_orders, SnippetLang::PythonRequests, None);
    assert_eq!(stdout_of(&out), one_newline(&snippet.text));
}

#[test]
fn ac_13_d_snippet_stdout_is_engine_snippet_with_env() {
    let shop = shop();
    let with_dev = engine_snippet(&shop.list_orders, SnippetLang::PythonRequests, Some("Dev"));
    let active = engine_snippet(&shop.list_orders, SnippetLang::PythonRequests, None);
    assert_ne!(with_dev.text, active.text, "Dev changes the snippet");
    let out = run(&[
        "export",
        s(&shop.list_orders),
        "--as",
        "python-requests",
        "--env",
        "Dev",
    ]);
    assert_exit(&out, 0);
    assert_eq!(stdout_of(&out), one_newline(&with_dev.text));
}

#[test]
fn ac_13_d_snippet_stdout_ends_with_exactly_one_newline() {
    let shop = shop();
    let out = run(&["export", s(&shop.list_orders), "--as", "python-requests"]);
    assert_exit(&out, 0);
    let stdout = stdout_of(&out);
    assert!(stdout.ends_with('\n'), "{stdout:?}");
    assert!(!stdout.ends_with("\n\n"), "{stdout:?}");
}

#[test]
fn ac_13_d_snippet_warnings_on_stderr() {
    let shop = shop();
    let snippet = engine_snippet(&shop.list_orders, SnippetLang::PythonRequests, None);
    assert!(
        !snippet.warnings.is_empty(),
        "List orders has a masked header"
    );
    let out = run(&["export", s(&shop.list_orders), "--as", "python-requests"]);
    assert_exit(&out, 0);
    let err = stderr_of(&out);
    let t = Translator::new("en");
    for w in &snippet.warnings {
        let line = t.diagnostic(w);
        assert!(err.contains(&line), "{line:?} in {err}");
    }
    assert!(!stdout_of(&out).contains(&t.diagnostic(&snippet.warnings[0])));
}

// ---------- AC-13.e ----------

#[test]
fn ac_13_e_postman_written_to_output_file() {
    let shop = shop();
    let out_dir = tempfile::tempdir().unwrap();
    let file = out_dir.path().join("out.json");
    let out = run(&[
        "export",
        s(&shop.collection_dir),
        "--as",
        "postman",
        "-o",
        s(&file),
    ]);
    assert_exit(&out, 0);
    let exported = engine_postman(&shop.collection_dir);
    assert_eq!(fs::read_to_string(&file).unwrap(), exported.text);
}

#[test]
fn ac_13_e_postman_without_output_goes_to_stdout() {
    let shop = shop();
    let out = run(&["export", s(&shop.collection_dir), "--as", "postman"]);
    assert_exit(&out, 0);
    let exported = engine_postman(&shop.collection_dir);
    assert_eq!(stdout_of(&out).trim_end(), exported.text.trim_end());
}

#[test]
fn ac_13_e_postman_to_stdout_writes_no_file_in_workspace() {
    let shop = shop();
    let before: BTreeSet<PathBuf> = snapshot(shop.dir.path()).into_keys().collect();
    let out = run(&["export", s(&shop.collection_dir), "--as", "postman"]);
    assert_exit(&out, 0);
    let after: BTreeSet<PathBuf> = snapshot(shop.dir.path()).into_keys().collect();
    assert_eq!(after, before);
}

// ---------- AC-13.f ----------

#[test]
fn ac_13_f_unknown_format_exits_2() {
    let shop = shop();
    // Control: the same command with a valid format succeeds, so exit 2 is the format.
    assert_exit(&run(&["export", s(&shop.list_orders), "--as", "curl"]), 0);
    let out = run(&["export", s(&shop.list_orders), "--as", "cobol"]);
    assert_exit(&out, 2);
}

#[test]
fn ac_13_f_unknown_format_lists_15_valid_values() {
    let shop = shop();
    let out = run(&["export", s(&shop.list_orders), "--as", "cobol"]);
    assert_exit(&out, 2);
    let err = stderr_of(&out);
    let ids: Vec<&str> = SnippetLang::ALL
        .iter()
        .map(|l| l.id())
        .chain(["postman", "har", "openapi3"])
        .collect();
    assert_eq!(ids.len(), 15);
    for id in ids {
        assert!(err.contains(id), "{id} in {err}");
    }
}

#[test]
fn ac_13_f_postman_on_request_file_exits_1_not_a_container() {
    let shop = shop();
    let out = run(&["export", s(&shop.list_orders), "--as", "postman"]);
    assert_exit(&out, 1);
    let expected = Translator::new("en").error("export.not_a_container", &BTreeMap::new());
    let err = stderr_of(&out);
    assert!(err.contains(&expected), "{expected:?} in {err}");
}

#[test]
fn import_writes_secrets_to_the_store_sendrook_secret_store_picks() {
    let ws = empty_workspace();
    let tmp = tempfile::tempdir().unwrap();
    let env = tmp.path().join("dev.postman_environment.json");
    let doc = r#"{"name":"dev","_postman_variable_scope":"environment",
        "values":[{"key":"token","value":"s3cr3t-tok","type":"secret","enabled":true}]}"#;
    fs::write(&env, doc).unwrap();
    let out = sendrook()
        .env("SENDROOK_SECRET_STORE", "file")
        .env("SENDROOK_SECRETS_PASSPHRASE", "pw")
        .args(["import", s(&env), "--workspace", s(ws.path())])
        .output()
        .unwrap();
    assert_exit(&out, 0);
    let age = ws.path().join(".sendrook").join("secrets.age");
    let sealed = fs::read(&age).unwrap_or_else(|e| panic!("{}: {e}", age.display()));
    let plain = String::from_utf8_lossy(&sealed);
    assert!(!plain.contains("s3cr3t-tok"), "the age file is encrypted");
}
