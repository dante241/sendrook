//! Saved response examples through the engine (AC-12, AC-13): `example_save` writes
//! `<request>.<name>.example.{yaml,body}` beside the request from a response snapshot,
//! leaving sensitive headers out; examples list, rename, delete and open as a view;
//! request rename/move/delete/undo/duplicate carry their examples; body paths stay
//! inside the workspace; external example file changes reach the watcher.
//! Local servers only (127.0.0.1:0).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use flate2::Compression;
use flate2::write::GzEncoder;
use sendrook_engine::{CancellationToken, Engine, EngineError};
use sendrook_model::{
    Example, ExampleBody, Id, NewItem, ParentRef, RequestEdit, ResponseRef, ResponseSource,
    TextMode, WorkspaceEvent, WorkspaceTemplate, from_yaml,
};
use tempfile::TempDir;
use tokio::sync::broadcast::Receiver;
use tokio::time::{Instant, sleep, timeout};

const USERS: &str = "collections/users";
const SENSITIVE: [&str; 6] = [
    "set-cookie",
    "authorization",
    "proxy-authorization",
    "cookie",
    "x-api-key",
    "api-key",
];
/// External changes must show up within this long.
const BUDGET: Duration = Duration::from_secs(10);

// ---------- local server ----------

/// Serves `response` to every connection: reads the request head, writes, closes.
fn serve(response: Vec<u8>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else {
                return;
            };
            read_head(&mut stream);
            let _ = stream.write_all(&response);
            let _ = stream.flush();
        }
    });
    base
}

fn read_head(stream: &mut TcpStream) {
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
    }
}

/// A `200 OK` with `headers` (name, value) and `body` sent as is.
fn http_ok(headers: &[(&str, &str)], body: &[u8]) -> Vec<u8> {
    let mut head = String::from("HTTP/1.1 200 OK\r\nConnection: close\r\n");
    for (k, v) in headers {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str(&format!("Content-Length: {}\r\n\r\n", body.len()));
    let mut out = head.into_bytes();
    out.extend_from_slice(body);
    out
}

const JSON_BODY: &str = r#"{"users":[{"id":1,"name":"Ánh"}]}"#;

fn json_ok() -> Vec<u8> {
    http_ok(
        &[("Content-Type", "application/json")],
        JSON_BODY.as_bytes(),
    )
}

fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut enc = GzEncoder::new(Vec::new(), Compression::default());
    enc.write_all(bytes).unwrap();
    enc.finish().unwrap()
}

// ---------- workspace ----------

/// A workspace (collection "Users" holding request "List users" pointing at `url`)
/// open in an engine.
struct Ws {
    dir: TempDir,
    engine: Engine,
    collection: Id,
    request: Id,
}

impl Ws {
    async fn new(url: &str) -> Ws {
        let dir = tempfile::tempdir().unwrap();
        let engine = Engine::new(sendrook_engine::SharedOptions::new(
            sendrook_test_support::memory_stores(),
        ))
        .unwrap();
        engine
            .create_workspace(dir.path(), "ws", WorkspaceTemplate::Empty)
            .await
            .unwrap();
        let (collection, _) = engine
            .create_item(ParentRef::Workspace, NewItem::Collection, "Users", None)
            .await
            .unwrap();
        let (request, _) = engine
            .create_item(
                ParentRef::Collection(collection),
                NewItem::Request,
                "List users",
                None,
            )
            .await
            .unwrap();
        engine
            .edit_request(request, RequestEdit::Url(url.into()))
            .await
            .unwrap();
        engine.save_request(request).await.unwrap();
        Ws {
            dir,
            engine,
            collection,
            request,
        }
    }

    fn root(&self) -> &Path {
        self.dir.path()
    }

    fn file(&self, rel: &str) -> PathBuf {
        self.root().join(rel)
    }

    /// Sends the request in a fresh tab; returns the response's snapshot id.
    async fn snapshot(&self) -> Id {
        self.snapshot_of(self.request).await
    }

    async fn snapshot_of(&self, request: Id) -> Id {
        let tab = Id::new().to_string();
        match self
            .engine
            .send_for_tab(&tab, request, Default::default(), CancellationToken::new())
            .await
        {
            Ok(Some(view)) => view.snapshot_id,
            Ok(None) => panic!("unexpected cancel"),
            Err(e) => panic!("unexpected error {}: {e}", e.code()),
        }
    }

    /// Sends the request and saves the response as example `name`.
    async fn save(&self, name: &str) -> Id {
        let snapshot = self.snapshot().await;
        self.engine
            .example_save(
                self.request,
                ResponseRef::Snapshot { id: snapshot },
                name.into(),
                false,
            )
            .await
            .unwrap()
            .summary
            .id
    }

    async fn reopen(&self) -> Vec<(String, BTreeMap<String, String>)> {
        self.engine
            .open_workspace(self.root())
            .await
            .unwrap()
            .warnings
            .into_iter()
            .map(|w| (w.code, w.args))
            .collect()
    }

    async fn names(&self, request: Id) -> Vec<String> {
        self.engine
            .example_list(request)
            .await
            .unwrap()
            .into_iter()
            .map(|e| e.name)
            .collect()
    }
}

fn err<T>(r: Result<T, EngineError>) -> EngineError {
    match r {
        Ok(_) => panic!("expected an error"),
        Err(e) => e,
    }
}

fn read_example(path: &Path) -> Example {
    from_yaml(&fs::read_to_string(path).unwrap()).unwrap()
}

fn body_path(e: &Example) -> &str {
    let ExampleBody::File { path } = &e.response.body;
    path
}

/// Every file under `root` (relative path → bytes).
fn files(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                let rel = path.strip_prefix(root).unwrap().to_path_buf();
                out.insert(rel, fs::read(&path).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

/// Files under `root` whose name ends with `.example.yaml` or `.example.body`.
fn example_files(root: &Path) -> BTreeSet<PathBuf> {
    files(root)
        .into_keys()
        .filter(|p| {
            let s = p.to_string_lossy();
            s.ends_with(".example.yaml") || s.ends_with(".example.body")
        })
        .collect()
}

/// The whole text of view `view`, as raw display lines.
async fn view_text(engine: &Engine, view: &str) -> String {
    let page = engine
        .response_text(view, TextMode::Raw, 0, 1000)
        .await
        .unwrap();
    page.lines.join("\n")
}

/// Waits until `check` holds (polled), up to [`BUDGET`].
async fn eventually<F, Fut>(mut check: F) -> bool
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = bool>,
{
    let deadline = Instant::now() + BUDGET;
    while Instant::now() < deadline {
        if check().await {
            return true;
        }
        sleep(Duration::from_millis(100)).await;
    }
    false
}

/// Whether an event arrives on `rx` within [`BUDGET`].
async fn got_event(rx: &mut Receiver<WorkspaceEvent>) -> bool {
    matches!(timeout(BUDGET, rx.recv()).await, Ok(Ok(_)))
}

// ---------- AC-12.a ----------

#[tokio::test]
async fn ac_12_a_save_writes_yaml_and_decoded_body_beside_the_request() {
    let body = JSON_BODY.as_bytes();
    let base = serve(http_ok(
        &[
            ("Content-Type", "application/json"),
            ("Content-Encoding", "gzip"),
        ],
        &gzip(body),
    ));
    let ws = Ws::new(&format!("{base}/users")).await;
    let snapshot = ws.snapshot().await;

    let saved = ws
        .engine
        .example_save(
            ws.request,
            ResponseRef::Snapshot { id: snapshot },
            "Success".into(),
            false,
        )
        .await
        .unwrap();

    assert!(ws.file(&format!("{USERS}/list-users.req.yaml")).is_file());
    let yaml = ws.file(&format!("{USERS}/list-users.success.example.yaml"));
    let body_file = ws.file(&format!("{USERS}/list-users.success.example.body"));
    assert!(yaml.is_file(), "example YAML beside the request");
    assert_eq!(
        fs::read(&body_file).unwrap(),
        body,
        "body file = decoded response bytes"
    );

    let example = read_example(&yaml);
    assert_eq!(example.id, saved.summary.id);
    assert_eq!(example.request_id, ws.request);
    assert_eq!(example.name, "Success");
    assert_eq!(example.response.status, 200);
    assert_eq!(
        body_path(&example),
        format!("{USERS}/list-users.success.example.body")
    );
    assert_eq!(saved.summary.request_id, ws.request);
    assert_eq!(saved.summary.name, "Success");
    assert_eq!(saved.summary.status, 200);
}

// ---------- AC-12.c ----------

fn sensitive_response() -> Vec<u8> {
    http_ok(
        &[
            ("Content-Type", "application/json"),
            ("set-cookie", "s=1"),
            ("AUTHORIZATION", "Bearer abc"),
            ("Proxy-Authorization", "Basic xyz"),
            ("cookie", "c=2"),
            ("X-Api-Key", "k1"),
            ("API-KEY", "k2"),
            ("X-Keep", "kept"),
        ],
        JSON_BODY.as_bytes(),
    )
}

#[tokio::test]
async fn ac_12_c_sensitive_headers_are_stripped_and_listed() {
    let base = serve(sensitive_response());
    let ws = Ws::new(&format!("{base}/users")).await;
    let snapshot = ws.snapshot().await;

    let saved = ws
        .engine
        .example_save(
            ws.request,
            ResponseRef::Snapshot { id: snapshot },
            "Strip".into(),
            false,
        )
        .await
        .unwrap();

    let stripped: BTreeSet<String> = saved
        .stripped_headers
        .iter()
        .map(|h| h.to_ascii_lowercase())
        .collect();
    assert_eq!(
        stripped,
        SENSITIVE
            .iter()
            .map(|s| s.to_string())
            .collect::<BTreeSet<_>>()
    );
    let example = read_example(&ws.file(&format!("{USERS}/list-users.strip.example.yaml")));
    let names: Vec<String> = example
        .response
        .headers
        .iter()
        .map(|(k, _)| k.to_ascii_lowercase())
        .collect();
    for h in SENSITIVE {
        assert!(!names.contains(&h.to_string()), "{h} kept: {names:?}");
    }
    assert!(names.contains(&"x-keep".to_string()), "{names:?}");
}

#[tokio::test]
async fn ac_12_c_keep_sensitive_keeps_every_header() {
    let base = serve(sensitive_response());
    let ws = Ws::new(&format!("{base}/users")).await;
    let snapshot = ws.snapshot().await;

    let saved = ws
        .engine
        .example_save(
            ws.request,
            ResponseRef::Snapshot { id: snapshot },
            "Keep".into(),
            true,
        )
        .await
        .unwrap();

    assert!(saved.stripped_headers.is_empty());
    let example = read_example(&ws.file(&format!("{USERS}/list-users.keep.example.yaml")));
    let names: Vec<String> = example
        .response
        .headers
        .iter()
        .map(|(k, _)| k.to_ascii_lowercase())
        .collect();
    for h in SENSITIVE {
        assert!(names.contains(&h.to_string()), "{h} dropped: {names:?}");
    }
}

// ---------- AC-12.e ----------

/// AC-12.e: an empty or blank example name is refused before anything is written.
#[tokio::test]
async fn ac_12_e_blank_name_is_invalid_and_writes_nothing() {
    let base = serve(json_ok());
    let ws = Ws::new(&format!("{base}/users")).await;
    let snapshot = ws.snapshot().await;
    for name in ["", "   ", "\t\n"] {
        let e = err(ws
            .engine
            .example_save(
                ws.request,
                ResponseRef::Snapshot { id: snapshot },
                name.into(),
                false,
            )
            .await);
        assert_eq!(e.code(), "example.invalid_name", "{name:?}");
    }
    assert!(ws.names(ws.request).await.is_empty());
    assert!(example_files(ws.root()).is_empty());
}

/// AC-12.e through the engine: a second name with the same slug gets the `-2` files.
#[tokio::test]
async fn ac_12_e_same_slug_through_the_engine_gets_dash_2() {
    let base = serve(json_ok());
    let ws = Ws::new(&format!("{base}/users")).await;
    ws.save("Success").await;
    ws.save("SUCCESS!").await;
    for rel in [
        "list-users.success.example.yaml",
        "list-users.success.example.body",
        "list-users.success-2.example.yaml",
        "list-users.success-2.example.body",
    ] {
        assert!(ws.file(&format!("{USERS}/{rel}")).is_file(), "{rel}");
    }
}

// ---------- AC-12.f ----------

#[tokio::test]
async fn ac_12_f_read_only_workspace_refuses_save() {
    let base = serve(json_ok());
    let ws = Ws::new(&format!("{base}/users")).await;
    let manifest = fs::read_to_string(ws.file("sendrook.yaml")).unwrap();
    let newer = manifest
        .lines()
        .map(|l| {
            if l.starts_with("format_version:") {
                "format_version: 999".to_string()
            } else {
                l.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    fs::write(ws.file("sendrook.yaml"), format!("{newer}\n")).unwrap();
    ws.reopen().await;
    let snapshot = ws.snapshot().await;

    let e = err(ws
        .engine
        .example_save(
            ws.request,
            ResponseRef::Snapshot { id: snapshot },
            "Success".into(),
            false,
        )
        .await);
    assert_eq!(e.code(), "workspace.read_only");
    assert!(example_files(ws.root()).is_empty());
}

#[cfg(unix)]
#[tokio::test]
async fn ac_12_f_failed_body_write_leaves_no_example() {
    use std::os::unix::fs::PermissionsExt;
    let base = serve(json_ok());
    let ws = Ws::new(&format!("{base}/users")).await;
    // A request directory that takes no new file makes writing the body fail (an
    // unknown entry at the body path would only move the example to the next slug).
    let dir = ws.file(USERS);
    let snapshot = ws.snapshot().await;
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o555)).unwrap();
    if tempfile::tempfile_in(&dir).is_ok() {
        // Privileged user: permissions cannot make the write fail.
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
        return;
    }

    let r = ws
        .engine
        .example_save(
            ws.request,
            ResponseRef::Snapshot { id: snapshot },
            "Success".into(),
            false,
        )
        .await;
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(r.is_err(), "body write failure is reported");
    assert!(
        !ws.file(&format!("{USERS}/list-users.success.example.yaml"))
            .exists()
    );
    assert!(
        example_files(ws.root())
            .iter()
            .all(|p| !p.to_string_lossy().ends_with(".example.yaml")),
        "no example YAML written"
    );
    assert!(ws.engine.example_list(ws.request).await.unwrap().is_empty());
}

// ---------- AC-12.h ----------

#[tokio::test]
async fn ac_12_h_spilled_response_is_saved_in_full() {
    let body: Vec<u8> = (0..11 * 1024 * 1024)
        .map(|i| b'a' + (i % 26) as u8)
        .collect();
    let base = serve(http_ok(
        &[("Content-Type", "application/octet-stream")],
        &body,
    ));
    let ws = Ws::new(&format!("{base}/large")).await;
    ws.save("Large").await;
    let saved = fs::read(ws.file(&format!("{USERS}/list-users.large.example.body"))).unwrap();
    assert_eq!(saved.len(), body.len());
    assert!(saved == body, "body file equals the response bytes");
}

// ---------- AC-13.a ----------

#[tokio::test]
async fn ac_13_a_list_is_sorted_by_name() {
    let base = serve(json_ok());
    let ws = Ws::new(&format!("{base}/users")).await;
    ws.save("Zeta").await;
    ws.save("Alpha").await;
    ws.save("Mid").await;
    assert_eq!(ws.names(ws.request).await, vec!["Alpha", "Mid", "Zeta"]);
}

#[tokio::test]
async fn ac_13_a_rename_moves_files_and_keeps_id() {
    let base = serve(json_ok());
    let ws = Ws::new(&format!("{base}/users")).await;
    let id = ws.save("Success").await;
    let old_body = fs::read(ws.file(&format!("{USERS}/list-users.success.example.body"))).unwrap();

    let renamed = ws
        .engine
        .example_rename(id, "Created".into())
        .await
        .unwrap();

    assert_eq!(renamed.id, id);
    assert_eq!(renamed.name, "Created");
    let yaml = ws.file(&format!("{USERS}/list-users.created.example.yaml"));
    let body = ws.file(&format!("{USERS}/list-users.created.example.body"));
    assert!(yaml.is_file() && body.is_file());
    assert!(
        !ws.file(&format!("{USERS}/list-users.success.example.yaml"))
            .exists()
    );
    assert!(
        !ws.file(&format!("{USERS}/list-users.success.example.body"))
            .exists()
    );
    assert_eq!(fs::read(&body).unwrap(), old_body);
    let example = read_example(&yaml);
    assert_eq!(example.id, id);
    assert_eq!(example.name, "Created");
    assert_eq!(
        body_path(&example),
        format!("{USERS}/list-users.created.example.body")
    );
    assert_eq!(ws.names(ws.request).await, vec!["Created"]);
}

// ---------- AC-13.b ----------

#[tokio::test]
async fn ac_13_b_request_rename_and_move_carry_examples() {
    let base = serve(json_ok());
    let ws = Ws::new(&format!("{base}/users")).await;
    let id = ws.save("Success").await;

    ws.engine
        .rename_item(ws.request, "All users")
        .await
        .unwrap();
    let yaml = ws.file(&format!("{USERS}/all-users.success.example.yaml"));
    let body = ws.file(&format!("{USERS}/all-users.success.example.body"));
    assert!(
        yaml.is_file() && body.is_file(),
        "sidecars follow the rename"
    );
    assert!(
        !ws.file(&format!("{USERS}/list-users.success.example.yaml"))
            .exists()
    );
    assert_eq!(
        body_path(&read_example(&yaml)),
        format!("{USERS}/all-users.success.example.body")
    );

    let (folder, _) = ws
        .engine
        .create_item(
            ParentRef::Collection(ws.collection),
            NewItem::Folder,
            "Admin",
            None,
        )
        .await
        .unwrap();
    ws.engine
        .move_items(&[ws.request], ParentRef::Folder(folder), 0)
        .await
        .unwrap();
    let request_dir = ws.engine.item_file(ws.request).unwrap();
    let request_dir = request_dir.parent().unwrap();
    let moved_yaml = request_dir.join("all-users.success.example.yaml");
    let moved_body = request_dir.join("all-users.success.example.body");
    assert_ne!(moved_yaml.parent(), yaml.parent());
    assert!(moved_yaml.is_file() && moved_body.is_file());
    assert!(!yaml.exists() && !body.exists());
    let rel_body = moved_body
        .canonicalize()
        .unwrap()
        .strip_prefix(ws.root().canonicalize().unwrap())
        .unwrap()
        .to_string_lossy()
        .replace('\\', "/");
    assert_eq!(body_path(&read_example(&moved_yaml)), rel_body);

    let view = ws.engine.example_open("view", id).await.unwrap();
    assert_eq!(view.status, 200);
    assert_eq!(view_text(&ws.engine, "view").await, JSON_BODY);
}

// ---------- AC-13.c ----------

#[tokio::test]
async fn ac_13_c_delete_removes_sidecars_and_undo_restores_them_byte_identical() {
    let base = serve(json_ok());
    let ws = Ws::new(&format!("{base}/users")).await;
    let id = ws.save("Success").await;
    let before = files(ws.root());

    let receipt = ws.engine.delete_items(&[ws.request]).await.unwrap();
    assert!(
        !ws.file(&format!("{USERS}/list-users.success.example.yaml"))
            .exists()
    );
    assert!(
        !ws.file(&format!("{USERS}/list-users.success.example.body"))
            .exists()
    );

    ws.engine.restore_deleted(receipt.undo).await.unwrap();
    assert_eq!(
        files(ws.root()),
        before,
        "request, example and body restored"
    );
    let list = ws.engine.example_list(ws.request).await.unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].id, id);
}

#[tokio::test]
async fn ac_13_c_folder_delete_with_example_undo_restores_byte_identical() {
    let base = serve(json_ok());
    let ws = Ws::new(&format!("{base}/users")).await;
    let (folder, _) = ws
        .engine
        .create_item(
            ParentRef::Collection(ws.collection),
            NewItem::Folder,
            "Admin",
            None,
        )
        .await
        .unwrap();
    ws.engine
        .move_items(&[ws.request], ParentRef::Folder(folder), 0)
        .await
        .unwrap();
    let id = ws.save("Success").await;
    let before = files(ws.root());
    let dir = ws.file(&format!("{USERS}/admin"));
    assert!(dir.join("list-users.success.example.body").is_file());

    let receipt = ws.engine.delete_items(&[folder]).await.unwrap();
    assert!(!dir.exists(), "the emptied folder directory is removed");

    ws.engine.restore_deleted(receipt.undo).await.unwrap();
    assert_eq!(files(ws.root()), before, "folder, request, example, body");
    let list = ws.engine.example_list(ws.request).await.unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].id, id);
    ws.engine.example_open("view", id).await.unwrap();
    assert_eq!(view_text(&ws.engine, "view").await, JSON_BODY);
}

/// A body that cannot be moved back fails the undo without losing it: the body
/// stays stashed and the same undo, retried, finishes the restore.
#[cfg(unix)]
#[tokio::test]
async fn ac_13_c_failed_body_restore_keeps_undo_and_retry_succeeds() {
    use std::os::unix::fs::PermissionsExt;
    let base = serve(json_ok());
    let ws = Ws::new(&format!("{base}/users")).await;
    let id = ws.save("Success").await;
    let before = files(ws.root());
    let receipt = ws.engine.delete_items(&[ws.request]).await.unwrap();
    let stash = ws.file(".sendrook/undo");
    let stashed = || fs::read_dir(&stash).unwrap().count();
    assert_eq!(stashed(), 1);

    // Nothing can leave the stash directory.
    fs::set_permissions(&stash, fs::Permissions::from_mode(0o555)).unwrap();
    if tempfile::tempfile_in(&stash).is_ok() {
        // Privileged user: permissions cannot make the move fail.
        fs::set_permissions(&stash, fs::Permissions::from_mode(0o755)).unwrap();
        return;
    }
    let failed = ws.engine.restore_deleted(receipt.undo).await;
    fs::set_permissions(&stash, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(failed.is_err(), "the body could not be moved back");
    assert_eq!(stashed(), 1, "the body is still stashed");

    ws.engine.restore_deleted(receipt.undo).await.unwrap();
    assert_eq!(
        files(ws.root()),
        before,
        "request, example and body restored"
    );
    assert_eq!(stashed(), 0);
    ws.engine.example_open("view", id).await.unwrap();
    assert_eq!(view_text(&ws.engine, "view").await, JSON_BODY);
    let e = err(ws.engine.restore_deleted(receipt.undo).await);
    assert_eq!(e.code(), "engine.undo_expired");
}

// ---------- AC-13.d ----------

#[tokio::test]
async fn ac_13_d_duplicate_copies_examples_under_new_ids() {
    let base = serve(json_ok());
    let ws = Ws::new(&format!("{base}/users")).await;
    let original = ws.save("Success").await;

    let (copy, _) = ws
        .engine
        .duplicate_item(ws.request, "List users copy")
        .await
        .unwrap();

    let copies = ws.engine.example_list(copy).await.unwrap();
    assert_eq!(copies.len(), 1);
    assert_ne!(copies[0].id, original);
    assert_eq!(copies[0].request_id, copy);
    assert_eq!(copies[0].name, "Success");
    let originals = ws.engine.example_list(ws.request).await.unwrap();
    assert_eq!(originals.len(), 1);
    assert_eq!(originals[0].id, original);

    let yamls: Vec<Example> = example_files(ws.root())
        .iter()
        .filter(|p| p.to_string_lossy().ends_with(".example.yaml"))
        .map(|p| read_example(&ws.root().join(p)))
        .collect();
    assert_eq!(yamls.len(), 2);
    let src = yamls.iter().find(|e| e.id == original).unwrap();
    let dup = yamls.iter().find(|e| e.id == copies[0].id).unwrap();
    assert_ne!(
        body_path(src),
        body_path(dup),
        "body copied to its own file"
    );
    assert_eq!(
        fs::read(ws.root().join(body_path(dup))).unwrap(),
        fs::read(ws.root().join(body_path(src))).unwrap()
    );
}

/// D16: an example file is never written before its body. A body that cannot be
/// copied fails the duplicate and leaves the workspace as it was.
#[cfg(unix)]
#[tokio::test]
async fn ac_13_d_duplicate_whose_body_copy_fails_writes_no_copy() {
    use std::os::unix::fs::PermissionsExt;
    let base = serve(json_ok());
    let ws = Ws::new(&format!("{base}/users")).await;
    ws.save("Success").await;
    let before = files(ws.root());
    let body = ws.file(&format!("{USERS}/list-users.success.example.body"));
    fs::set_permissions(&body, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::File::open(&body).is_ok() {
        // Privileged user: permissions cannot make the copy fail.
        return;
    }

    let result = ws
        .engine
        .duplicate_item(ws.request, "List users copy")
        .await;
    fs::set_permissions(&body, fs::Permissions::from_mode(0o644)).unwrap();
    assert!(result.is_err(), "the body copy failed");
    assert_eq!(files(ws.root()), before, "no request copy, no example YAML");
    let tree = ws.engine.tree().await.unwrap();
    assert!(!format!("{tree:?}").contains("List users copy"));
}

// ---------- AC-13.e ----------

#[tokio::test]
async fn ac_13_e_delete_example_removes_both_files() {
    let base = serve(json_ok());
    let ws = Ws::new(&format!("{base}/users")).await;
    let id = ws.save("Success").await;

    ws.engine.example_delete(id).await.unwrap();
    assert!(example_files(ws.root()).is_empty());
    assert!(ws.engine.example_list(ws.request).await.unwrap().is_empty());
}

#[tokio::test]
async fn ac_13_e_unknown_example_is_not_found() {
    let base = serve(json_ok());
    let ws = Ws::new(&format!("{base}/users")).await;
    ws.save("Success").await;
    let before = files(ws.root());
    let e = err(ws.engine.example_delete(Id::new()).await);
    assert_eq!(e.code(), "example.not_found");
    assert_eq!(files(ws.root()), before);
}

/// An example body that cannot be moved back fails `restore_example` without
/// losing it: the example's undo stays retryable and the retry brings the body.
#[cfg(unix)]
#[tokio::test]
async fn ac_13_e_failed_example_body_restore_keeps_undo_and_retry_succeeds() {
    use std::os::unix::fs::PermissionsExt;
    let base = serve(json_ok());
    let ws = Ws::new(&format!("{base}/users")).await;
    let id = ws.save("Success").await;
    let before = files(ws.root());
    let receipt = ws.engine.example_delete(id).await.unwrap();
    let stash = ws.file(".sendrook/undo");
    let stashed = || fs::read_dir(&stash).unwrap().count();
    assert_eq!(stashed(), 1);

    // Nothing can leave the stash directory.
    fs::set_permissions(&stash, fs::Permissions::from_mode(0o555)).unwrap();
    if tempfile::tempfile_in(&stash).is_ok() {
        // Privileged user: permissions cannot make the move fail.
        fs::set_permissions(&stash, fs::Permissions::from_mode(0o755)).unwrap();
        return;
    }
    let failed = ws.engine.restore_example(receipt.undo).await;
    fs::set_permissions(&stash, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(failed.is_err(), "the body could not be moved back");
    assert_eq!(stashed(), 1, "the body is still stashed");

    let summary = ws.engine.restore_example(receipt.undo).await.unwrap();
    assert_eq!(summary.id, id);
    assert_eq!(files(ws.root()), before, "example and body restored");
    assert_eq!(stashed(), 0);
    ws.engine.example_open("view", id).await.unwrap();
    assert_eq!(view_text(&ws.engine, "view").await, JSON_BODY);
}

// ---------- AC-13.f ----------

#[tokio::test]
async fn ac_13_f_orphan_is_warned_and_kept_missing_body_is_asset_missing() {
    let base = serve(json_ok());
    let ws = Ws::new(&format!("{base}/users")).await;
    let id = ws.save("Success").await;
    let yaml = ws.file(&format!("{USERS}/list-users.success.example.yaml"));
    let orphan = ws.file(&format!("{USERS}/ghost.lost.example.yaml"));
    let text = fs::read_to_string(&yaml)
        .unwrap()
        .replace(&ws.request.to_string(), &Id::new().to_string())
        .replace(&id.to_string(), &Id::new().to_string());
    fs::write(&orphan, text).unwrap();
    fs::remove_file(ws.file(&format!("{USERS}/list-users.success.example.body"))).unwrap();

    let warnings = ws.reopen().await;
    assert!(
        warnings
            .iter()
            .any(|(code, args)| code == "workspace.example_orphan"
                && args
                    .get("path")
                    .is_some_and(|p| p.ends_with("ghost.lost.example.yaml"))),
        "{warnings:?}"
    );
    assert!(
        warnings
            .iter()
            .any(|(code, args)| code == "workspace.example_asset_missing"
                && args.contains_key("path")),
        "{warnings:?}"
    );
    assert!(orphan.is_file(), "orphan left on disk");

    let e = err(ws.engine.example_open("view", id).await);
    assert_eq!(e.code(), "example.asset_missing");
}

#[tokio::test]
async fn ac_13_f_save_and_rename_never_overwrite_orphan_files() {
    let base = serve(json_ok());
    let ws = Ws::new(&format!("{base}/users")).await;
    let id = ws.save("Success").await;
    // Turn the saved example into an orphan (owned by an unknown request).
    let yaml = ws.file(&format!("{USERS}/list-users.success.example.yaml"));
    let body = ws.file(&format!("{USERS}/list-users.success.example.body"));
    let text = fs::read_to_string(&yaml)
        .unwrap()
        .replace(&ws.request.to_string(), &Id::new().to_string())
        .replace(&id.to_string(), &Id::new().to_string());
    fs::write(&yaml, &text).unwrap();
    let orphan_body = fs::read(&body).unwrap();
    ws.reopen().await;

    let saved = ws.save("Success").await;
    let renamed = ws.save("Other").await;
    ws.engine
        .example_rename(renamed, "Success".into())
        .await
        .unwrap();
    assert_eq!(fs::read_to_string(&yaml).unwrap(), text, "orphan YAML kept");
    assert_eq!(fs::read(&body).unwrap(), orphan_body, "orphan body kept");
    for (id, slug) in [(saved, "success-2"), (renamed, "success-3")] {
        let e = read_example(&ws.file(&format!("{USERS}/list-users.{slug}.example.yaml")));
        assert_eq!(e.id, id);
        assert_eq!(
            body_path(&e),
            format!("{USERS}/list-users.{slug}.example.body")
        );
        ws.engine.example_open("view", id).await.unwrap();
        assert_eq!(view_text(&ws.engine, "view").await, JSON_BODY);
    }
}

// ---------- AC-13.g ----------

/// Points the body of example `id` (saved as "Success") at `path`, then reopens.
async fn point_body_at(ws: &Ws, path: &str) {
    let yaml = ws.file(&format!("{USERS}/list-users.success.example.yaml"));
    let text = fs::read_to_string(&yaml).unwrap();
    let line = text
        .lines()
        .find(|l| l.trim_start().starts_with("path:"))
        .unwrap();
    let indent = &line[..line.len() - line.trim_start().len()];
    fs::write(&yaml, text.replace(line, &format!("{indent}path: {path}"))).unwrap();
    ws.reopen().await;
}

#[tokio::test]
async fn ac_13_g_body_path_outside_root_is_refused() {
    let base = serve(json_ok());
    let ws = Ws::new(&format!("{base}/users")).await;
    let id = ws.save("Success").await;
    point_body_at(&ws, "../../etc/passwd").await;
    let e = err(ws.engine.example_open("view", id).await);
    assert_eq!(e.code(), "workspace.path_outside");
}

#[tokio::test]
async fn ac_13_g_existing_file_outside_root_is_not_read() {
    let base = serve(json_ok());
    let ws = Ws::new(&format!("{base}/users")).await;
    let id = ws.save("Success").await;
    let outside = tempfile::tempdir().unwrap();
    fs::write(outside.path().join("secret.txt"), b"top secret").unwrap();
    // Enough `../` to climb to the filesystem root from any workspace root, then down
    // into `outside` by its folder names (no drive prefix, no root).
    let down: Vec<_> = outside
        .path()
        .canonicalize()
        .unwrap()
        .components()
        .filter_map(|c| match c {
            std::path::Component::Normal(name) => Some(name.to_str().unwrap().to_owned()),
            _ => None,
        })
        .collect();
    let rel = format!("{}{}/secret.txt", "../".repeat(64), down.join("/"));
    point_body_at(&ws, &rel).await;
    let e = err(ws.engine.example_open("view", id).await);
    assert_eq!(e.code(), "workspace.path_outside");
}

/// AR-86: the path is checked after resolving symlinks.
#[cfg(unix)]
#[tokio::test]
async fn ac_13_g_symlinked_body_outside_root_is_refused() {
    let base = serve(json_ok());
    let ws = Ws::new(&format!("{base}/users")).await;
    let id = ws.save("Success").await;
    let outside = tempfile::tempdir().unwrap();
    let secret = outside.path().join("secret.txt");
    fs::write(&secret, b"top secret").unwrap();
    let body = ws.file(&format!("{USERS}/list-users.success.example.body"));
    fs::remove_file(&body).unwrap();
    std::os::unix::fs::symlink(&secret, &body).unwrap();
    ws.reopen().await;
    let e = err(ws.engine.example_open("view", id).await);
    assert_eq!(e.code(), "workspace.path_outside");
}

// ---------- AC-13.h ----------

#[tokio::test]
async fn ac_13_h_external_example_changes_reach_watcher_and_list() {
    let base = serve(json_ok());
    let ws = Ws::new(&format!("{base}/users")).await;
    let id = ws.save("Success").await;
    let mut rx = ws.engine.subscribe();
    // Let the platform watcher settle before touching files.
    sleep(Duration::from_millis(300)).await;

    let yaml = ws.file(&format!("{USERS}/list-users.success.example.yaml"));
    let added = ws.file(&format!("{USERS}/list-users.external.example.yaml"));
    fs::copy(
        ws.file(&format!("{USERS}/list-users.success.example.body")),
        ws.file(&format!("{USERS}/list-users.external.example.body")),
    )
    .unwrap();
    let text = fs::read_to_string(&yaml)
        .unwrap()
        .replace(&id.to_string(), &Id::new().to_string())
        .replace("name: Success", "name: External")
        .replace("success.example.body", "external.example.body");
    fs::write(&added, &text).unwrap();
    assert!(
        got_event(&mut rx).await,
        "added example file raises an event"
    );
    assert!(
        eventually(|| async { ws.names(ws.request).await.contains(&"External".into()) }).await,
        "added example listed"
    );

    fs::write(&added, text.replace("name: External", "name: Edited")).unwrap();
    assert!(
        eventually(|| async { ws.names(ws.request).await.contains(&"Edited".into()) }).await,
        "edited example listed"
    );

    fs::remove_file(&added).unwrap();
    assert!(
        eventually(|| async { !ws.names(ws.request).await.contains(&"Edited".into()) }).await,
        "deleted example gone from the list"
    );
}

// ---------- AC-13.j ----------

#[tokio::test]
async fn ac_13_j_open_installs_example_view() {
    let base = serve(json_ok());
    let ws = Ws::new(&format!("{base}/users")).await;
    let id = ws.save("Success").await;
    let view_id = Id::new().to_string();

    let view = ws.engine.example_open(&view_id, id).await.unwrap();
    assert_eq!(view.source, ResponseSource::Example { example_id: id });
    assert!(view.sent.is_none());
    assert!(view.timing.is_none());
    assert_eq!(view.status, 200);
    assert_eq!(view.body.len, JSON_BODY.len() as u64);
    assert_eq!(view_text(&ws.engine, &view_id).await, JSON_BODY);

    ws.engine.close_response(&view_id);
    assert!(
        ws.engine
            .response_text(&view_id, TextMode::Raw, 0, 10)
            .await
            .is_err(),
        "closed view no longer readable"
    );
    // The example's files are not touched by closing its view.
    assert!(
        ws.file(&format!("{USERS}/list-users.success.example.body"))
            .is_file()
    );
}
