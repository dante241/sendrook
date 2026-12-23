//! Engine behaviour end to end: tree mutations on disk, undo, drafts, send pipeline
//! (path params, cURL, auto headers, AR-86 path guard), settings layers, response
//! store, watcher conflicts, workspace lifecycle, user settings.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use sendrook_engine::{CancellationToken, Engine};
use sendrook_model::{
    Body, ClientCert, ConflictChoice, ConflictKind, EnvironmentSelection, Id, Item, MultipartPart,
    NewItem, NodeKind, ParentRef, PartValue, RawLang, RequestEdit, RequestSettings, SearchQuery,
    SettingsLevel, SettingsTarget, SnippetLang, TextMode, Theme, TreeNode, UserSettings,
    WorkspaceEvent, WorkspaceTemplate,
};
use tempfile::TempDir;

use crate::m1::common::{
    OK, changed, collection, completed, engine, err_args, err_code, file_id, files, folder, kv,
    kv_off, order, pairs, request, request_line, rows, save_workspace, send, serve, serve_static,
    tls, tls_server, wire_headers, workspace, write_file,
};

// ---------------------------------------------------------------- fixtures

/// Workspace: collection "Users" → [folder "Auth" → [request "Keep"], request "Other"].
struct Users {
    dir: TempDir,
    engine: Engine,
    users: Id,
    auth: Id,
    keep: Id,
    other: Id,
}

impl Users {
    fn root(&self) -> &Path {
        self.dir.path()
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.dir.path().join(rel)
    }

    async fn new_request(&self, parent: ParentRef, name: &str) -> Id {
        self.engine
            .create_item(parent, NewItem::Request, name, None)
            .await
            .unwrap()
            .0
    }
}

async fn users() -> Users {
    let dir = tempfile::tempdir().unwrap();
    let keep = request("Keep", "GET", "https://h/keep");
    let other = request("Other", "GET", "https://h/other");
    let (keep_id, other_id) = (keep.id, other.id);
    let auth = folder("Auth", vec![Item::Request(keep)]);
    let auth_id = auth.id;
    let users = collection("Users", vec![Item::Folder(auth), Item::Request(other)]);
    let users_id = users.id;
    save_workspace(dir.path(), &workspace("W", vec![users]));
    let engine = engine();
    engine.open_workspace(dir.path()).await.unwrap();
    Users {
        dir,
        engine,
        users: users_id,
        auth: auth_id,
        keep: keep_id,
        other: other_id,
    }
}

/// Workspace with one collection "C" holding the given requests; opened.
async fn single(reqs: Vec<sendrook_model::Request>) -> (TempDir, Engine, Vec<Id>) {
    let dir = tempfile::tempdir().unwrap();
    let ids = reqs.iter().map(|r| r.id).collect();
    let items = reqs.into_iter().map(Item::Request).collect();
    save_workspace(dir.path(), &workspace("W", vec![collection("C", items)]));
    let engine = engine();
    engine.open_workspace(dir.path()).await.unwrap();
    (dir, engine, ids)
}

fn count_requests(nodes: &[TreeNode]) -> usize {
    nodes
        .iter()
        .map(|n| usize::from(matches!(n.kind, NodeKind::Request)) + count_requests(&n.children))
        .sum()
}

async fn edit(engine: &Engine, id: Id, e: RequestEdit) {
    engine.edit_request(id, e).await.unwrap();
}

// ---------------------------------------------------------------- AC-01 tree ops

#[tokio::test]
async fn ac01_a_create_item_writes_file_with_same_id() {
    let fx = users().await;
    let (id, _tree) = fx
        .engine
        .create_item(
            ParentRef::Collection(fx.users),
            NewItem::Request,
            "Login",
            None,
        )
        .await
        .unwrap();
    let file = fx.path("collections/users/login.req.yaml");
    assert!(file.is_file());
    assert_eq!(file_id(&file), id);
    let draft = fx.engine.request(id).await.unwrap();
    assert_eq!(draft.request.method, "GET");
    assert_eq!(draft.request.url, "");
    assert_eq!(
        dunce::canonicalize(fx.engine.item_file(id).unwrap()).unwrap(),
        dunce::canonicalize(file).unwrap()
    );
}

#[tokio::test]
async fn ac01_b_rename_moves_file_keeps_id() {
    let fx = users().await;
    let id = fx
        .new_request(ParentRef::Collection(fx.users), "Login")
        .await;
    fx.engine.rename_item(id, "Sign in").await.unwrap();
    assert!(!fx.path("collections/users/login.req.yaml").exists());
    let file = fx.path("collections/users/sign-in.req.yaml");
    assert_eq!(file_id(&file), id);
}

#[tokio::test]
async fn ac01_c_duplicate_has_new_id_same_content() {
    let fx = users().await;
    let id = fx
        .new_request(ParentRef::Collection(fx.users), "Sign in")
        .await;
    edit(&fx.engine, id, RequestEdit::Url("https://h/login".into())).await;
    edit(&fx.engine, id, RequestEdit::Headers(vec![kv("X-A", "1")])).await;
    fx.engine.save_request(id).await.unwrap();
    let (dup, _) = fx.engine.duplicate_item(id, "Sign in copy").await.unwrap();
    assert_ne!(dup, id);
    let file = fx.path("collections/users/sign-in-copy.req.yaml");
    assert_eq!(file_id(&file), dup);
    let mut original =
        sendrook_workspace::read_request_file(&fx.path("collections/users/sign-in.req.yaml"))
            .unwrap();
    let copy = sendrook_workspace::read_request_file(&file).unwrap();
    assert_eq!(copy.name, "Sign in copy");
    original.id = copy.id;
    original.name = copy.name.clone();
    assert_eq!(copy, original);
}

#[tokio::test]
async fn ac01_d_move_into_folder_updates_order() {
    let fx = users().await;
    let id = fx
        .new_request(ParentRef::Collection(fx.users), "Sign in")
        .await;
    let (dup, _) = fx.engine.duplicate_item(id, "Sign in copy").await.unwrap();
    fx.engine
        .move_items(&[dup], ParentRef::Folder(fx.auth), 0)
        .await
        .unwrap();
    let moved = fx.path("collections/users/auth/sign-in-copy.req.yaml");
    assert_eq!(file_id(&moved), dup);
    assert!(!fx.path("collections/users/sign-in-copy.req.yaml").exists());
    assert_eq!(
        order(&fx.path("collections/users/auth/_folder.yaml"))[0],
        "sign-in-copy"
    );
}

#[tokio::test]
async fn ac01_e_move_touches_only_item_and_parent_meta() {
    let fx = users().await;
    let id = fx
        .new_request(ParentRef::Collection(fx.users), "Sign in")
        .await;
    let before = files(fx.root());
    fx.engine
        .move_items(&[id], ParentRef::Folder(fx.auth), 0)
        .await
        .unwrap();
    let after = files(fx.root());
    let got: BTreeSet<String> = changed(&before, &after).into_iter().collect();
    let allowed: BTreeSet<String> = [
        "collections/users/sign-in.req.yaml",
        "collections/users/auth/sign-in.req.yaml",
        "collections/users/_collection.yaml",
        "collections/users/auth/_folder.yaml",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    assert!(got.is_subset(&allowed), "unexpected changes: {got:?}");
    assert!(got.contains("collections/users/sign-in.req.yaml"));
    assert!(got.contains("collections/users/auth/sign-in.req.yaml"));
    assert!(got.contains("collections/users/auth/_folder.yaml"));
}

#[tokio::test]
async fn ac01_f_move_folder_into_descendant_rejected() {
    let fx = users().await;
    let (sub, _) = fx
        .engine
        .create_item(ParentRef::Folder(fx.auth), NewItem::Folder, "Sub", None)
        .await
        .unwrap();
    let before = files(fx.root());
    let r = fx
        .engine
        .move_items(&[fx.auth], ParentRef::Folder(sub), 0)
        .await;
    assert_eq!(err_code(r), "engine.invalid_move");
    let r = fx
        .engine
        .move_items(&[fx.auth], ParentRef::Folder(fx.auth), 0)
        .await;
    assert_eq!(err_code(r), "engine.invalid_move");
    assert_eq!(files(fx.root()), before);
}

#[tokio::test]
async fn ac01_g_request_under_workspace_rejected() {
    let fx = users().await;
    let before = files(fx.root());
    let r = fx
        .engine
        .move_items(&[fx.other], ParentRef::Workspace, 0)
        .await;
    assert_eq!(err_code(r), "engine.invalid_move");
    assert_eq!(files(fx.root()), before);
}

#[tokio::test]
async fn ac01_h_reorder_within_folder_changes_only_folder_meta() {
    let fx = users().await;
    let second = fx.new_request(ParentRef::Folder(fx.auth), "Second").await;
    let meta = fx.path("collections/users/auth/_folder.yaml");
    assert_eq!(order(&meta), vec!["keep", "second"]);
    let before = files(fx.root());
    fx.engine
        .move_items(&[second], ParentRef::Folder(fx.auth), 0)
        .await
        .unwrap();
    let after = files(fx.root());
    assert_eq!(
        changed(&before, &after),
        vec!["collections/users/auth/_folder.yaml".to_string()]
    );
    assert_eq!(order(&meta), vec!["second", "keep"]);
    let _ = fx.keep;
}

#[tokio::test]
async fn ac01_i_move_many_keeps_order_at_index() {
    let fx = users().await;
    fx.new_request(ParentRef::Folder(fx.auth), "Tail").await;
    let a = fx
        .new_request(ParentRef::Collection(fx.users), "A req")
        .await;
    let b = fx
        .new_request(ParentRef::Collection(fx.users), "B req")
        .await;
    fx.engine
        .move_items(&[a, b], ParentRef::Folder(fx.auth), 1)
        .await
        .unwrap();
    let o = order(&fx.path("collections/users/auth/_folder.yaml"));
    assert_eq!(o, vec!["keep", "a-req", "b-req", "tail"]);
    assert_eq!(
        file_id(&fx.path("collections/users/auth/a-req.req.yaml")),
        a
    );
    assert_eq!(
        file_id(&fx.path("collections/users/auth/b-req.req.yaml")),
        b
    );
}

// ---------------------------------------------------------------- AC-02 delete / undo

#[tokio::test]
async fn ac02_a_delete_removes_files_and_returns_undo() {
    let fx = users().await;
    let mut ids = vec![];
    for n in ["Ra", "Rb", "Rc"] {
        ids.push(fx.new_request(ParentRef::Collection(fx.users), n).await);
    }
    let receipt = fx.engine.delete_items(&ids).await.unwrap();
    for n in ["ra", "rb", "rc"] {
        assert!(!fx.path(&format!("collections/users/{n}.req.yaml")).exists());
    }
    assert_eq!(count_requests(&receipt.tree.nodes), 2);
}

#[tokio::test]
async fn ac02_b_restore_brings_back_ids_files_and_order() {
    let fx = users().await;
    let mut ids = vec![];
    for n in ["Ra", "Rb", "Rc"] {
        ids.push(fx.new_request(ParentRef::Collection(fx.users), n).await);
    }
    // Delete from the middle of the order so positions matter.
    fx.engine
        .move_items(&[fx.other], ParentRef::Collection(fx.users), 4)
        .await
        .unwrap();
    let meta = fx.path("collections/users/_collection.yaml");
    let order_before = order(&meta);
    let paths_before: BTreeSet<String> = files(fx.root()).into_keys().collect();
    let tree_before = fx.engine.tree().await.unwrap();

    let receipt = fx.engine.delete_items(&ids).await.unwrap();
    let tree = fx.engine.restore_deleted(receipt.undo).await.unwrap();

    for (n, id) in ["ra", "rb", "rc"].iter().zip(&ids) {
        assert_eq!(
            file_id(&fx.path(&format!("collections/users/{n}.req.yaml"))),
            *id
        );
    }
    assert_eq!(order(&meta), order_before);
    let paths_after: BTreeSet<String> = files(fx.root()).into_keys().collect();
    assert_eq!(paths_after, paths_before);
    assert_eq!(format!("{tree:?}"), format!("{tree_before:?}"));
}

#[tokio::test]
async fn ac02_d_undo_expires_after_21_more_deletes() {
    let fx = users().await;
    let first = fx
        .new_request(ParentRef::Collection(fx.users), "First")
        .await;
    let undo = fx.engine.delete_items(&[first]).await.unwrap().undo;
    for i in 0..21 {
        let id = fx
            .new_request(ParentRef::Collection(fx.users), &format!("Tmp {i}"))
            .await;
        fx.engine.delete_items(&[id]).await.unwrap();
    }
    let r = fx.engine.restore_deleted(undo).await;
    assert_eq!(err_code(r), "engine.undo_expired");
}

#[tokio::test]
async fn ac02_e_undo_expires_after_workspace_switch() {
    let fx = users().await;
    let id = fx
        .new_request(ParentRef::Collection(fx.users), "Gone")
        .await;
    let undo = fx.engine.delete_items(&[id]).await.unwrap().undo;
    let other = tempfile::tempdir().unwrap();
    save_workspace(other.path(), &workspace("Other", vec![]));
    fx.engine.open_workspace(other.path()).await.unwrap();
    let r = fx.engine.restore_deleted(undo).await;
    assert_eq!(err_code(r), "engine.undo_expired");
}

// ---------------------------------------------------------------- AC-04 path params on the wire

#[tokio::test]
async fn ac04_a_engine_edit_url_splits_query() {
    let (_dir, engine, ids) = single(vec![request("U", "GET", "https://api.x/users/:id")]).await;
    let draft = engine
        .edit_request(
            ids[0],
            RequestEdit::Url("https://api.x/users/:id?page=2&q=a%20b".into()),
        )
        .await
        .unwrap();
    assert!(draft.dirty);
    assert_eq!(draft.request.url, "https://api.x/users/:id");
    assert_eq!(
        rows(&draft.request.params),
        pairs(&[("page", "2"), ("q", "a b")])
    );
    assert_eq!(rows(&draft.request.path_params), pairs(&[("id", "")]));
}

#[tokio::test]
async fn ac04_c_path_param_substituted_on_wire() {
    let server = serve_static(OK);
    let (_dir, engine, ids) = single(vec![request("U", "GET", "")]).await;
    let id = ids[0];
    edit(
        &engine,
        id,
        RequestEdit::Url(format!("{}/users/:id?page=2&q=a%20b", server.base)),
    )
    .await;
    edit(&engine, id, RequestEdit::Params(vec![kv("page", "3")])).await;
    edit(&engine, id, RequestEdit::PathParams(vec![kv("id", "42")])).await;
    completed(send(&engine, id).await.unwrap());
    assert_eq!(
        request_line(&server.last()),
        "GET /users/42?page=3 HTTP/1.1"
    );
}

#[tokio::test]
async fn ac04_e_disabled_param_not_sent() {
    let server = serve_static(OK);
    let mut r = request("U", "GET", &format!("{}/p", server.base));
    r.params = vec![kv("a", "1"), kv_off("b", "2")];
    let (_dir, engine, ids) = single(vec![r]).await;
    let draft = engine.request(ids[0]).await.unwrap();
    assert_eq!(
        sendrook_model::url::compose_url(&draft.request.url, &draft.request.params),
        format!("{}/p?a=1", server.base),
        "shown URL"
    );
    completed(send(&engine, ids[0]).await.unwrap());
    assert_eq!(request_line(&server.last()), "GET /p?a=1 HTTP/1.1");
}

#[tokio::test]
async fn ac04_g_empty_path_param_sent_verbatim_with_warning() {
    let server = serve_static(OK);
    let (_dir, engine, ids) = single(vec![request("U", "GET", "")]).await;
    let id = ids[0];
    edit(
        &engine,
        id,
        RequestEdit::Url(format!("{}/users/:id", server.base)),
    )
    .await;
    let (_, _, warnings) = completed(send(&engine, id).await.unwrap());
    assert!(request_line(&server.last()).starts_with("GET /users/:id "));
    let w = warnings
        .iter()
        .find(|w| w.code == "request.path_param_empty")
        .expect("path param warning");
    assert_eq!(w.args.get("name").map(String::as_str), Some("id"));
}

// ---------------------------------------------------------------- AC-05 cURL through the engine

const SAMPLE: &str =
    r#"curl 'https://h/p?x=1' -X POST -H 'Content-Type: application/json' --data-raw '{"a":1}' -k"#;

#[tokio::test]
async fn ac05_a_import_curl_fills_draft() {
    let (_dir, engine, ids) = single(vec![request("Keep name", "GET", "https://old")]).await;
    let (draft, _) = engine.import_curl(ids[0], SAMPLE).await.unwrap();
    let r = &draft.request;
    assert_eq!(r.method, "POST");
    assert_eq!(r.url, "https://h/p");
    assert_eq!(rows(&r.params), pairs(&[("x", "1")]));
    assert_eq!(
        rows(&r.headers),
        pairs(&[("Content-Type", "application/json")])
    );
    assert_eq!(r.body, Body::raw(RawLang::Json, r#"{"a":1}"#));
    assert_eq!(r.settings.verify_tls, Some(false));
}

#[tokio::test]
async fn ac05_b_import_keeps_id_and_name() {
    let (_dir, engine, ids) = single(vec![request("Keep name", "GET", "https://old")]).await;
    let (draft, _) = engine.import_curl(ids[0], SAMPLE).await.unwrap();
    assert_eq!(draft.request.id, ids[0]);
    assert_eq!(draft.request.name, "Keep name");
    assert_eq!(engine.request(ids[0]).await.unwrap().request.id, ids[0]);
}

#[tokio::test]
async fn ac05_c_export_curl_roundtrips_through_parse() {
    let (_dir, engine, ids) = single(vec![request("R", "GET", "https://old")]).await;
    engine.import_curl(ids[0], SAMPLE).await.unwrap();
    let text = engine
        .export_snippet(ids[0], SnippetLang::Curl, EnvironmentSelection::Active)
        .await
        .unwrap()
        .text;
    let (back, _) = sendrook_import::curl::parse_request(&text).unwrap();
    assert_eq!(back.method, "POST");
    assert_eq!(back.url, "https://h/p");
    assert_eq!(rows(&back.params), pairs(&[("x", "1")]));
    assert_eq!(
        rows(&back.headers),
        pairs(&[("Content-Type", "application/json")])
    );
    assert_eq!(back.body, Body::raw(RawLang::Json, r#"{"a":1}"#));
}

#[tokio::test]
async fn ac05_d_import_unsupported_option_warns() {
    let (_dir, engine, ids) = single(vec![request("R", "GET", "https://old")]).await;
    let (draft, warnings) = engine
        .import_curl(ids[0], "curl --foo bar https://h")
        .await
        .unwrap();
    assert!(draft.request.url.starts_with("https://h"));
    assert!(
        warnings
            .iter()
            .any(|w| w.code == "import.curl_unsupported_option"
                && w.args.get("option").map(String::as_str) == Some("--foo"))
    );
}

#[tokio::test]
async fn ac05_e_import_rejects_non_curl() {
    let (_dir, engine, ids) = single(vec![request("R", "GET", "https://old")]).await;
    assert_eq!(
        err_code(engine.import_curl(ids[0], "wget x").await),
        "import.curl_not_curl"
    );
    assert_eq!(
        engine.request(ids[0]).await.unwrap().request.url,
        "https://old"
    );
}

// ---------------------------------------------------------------- AC-06 auto headers via engine

#[tokio::test]
async fn ac06_d_engine_auto_headers() {
    let (_dir, engine, ids) = single(vec![request("R", "GET", "http://127.0.0.1:9/x")]).await;
    let rows = engine.auto_headers(ids[0]).await.unwrap();
    let names: Vec<String> = rows.iter().map(|r| r.name.to_ascii_lowercase()).collect();
    for n in ["host", "user-agent", "accept"] {
        assert!(names.contains(&n.to_string()), "{names:?}");
    }
}

#[tokio::test]
async fn ac06_e_disabled_accept_not_sent() {
    let server = serve_static(OK);
    let (_dir, engine, ids) =
        single(vec![request("R", "GET", &format!("{}/x", server.base))]).await;
    edit(
        &engine,
        ids[0],
        RequestEdit::DisabledAutoHeaders(vec!["Accept".into()]),
    )
    .await;
    completed(send(&engine, ids[0]).await.unwrap());
    let wire = wire_headers(&server.last());
    assert!(
        !wire.iter().any(|(k, _)| k.eq_ignore_ascii_case("accept")),
        "{wire:?}"
    );
    let auto = engine.auto_headers(ids[0]).await.unwrap();
    assert!(
        auto.iter()
            .any(|r| r.name.eq_ignore_ascii_case("accept") && r.disabled)
    );
}

#[tokio::test]
async fn ac06_f_engine_user_agent_override_single_line() {
    let server = serve_static(OK);
    let mut r = request("R", "GET", &format!("{}/x", server.base));
    r.headers = vec![kv("user-agent", "x")];
    let (_dir, engine, ids) = single(vec![r]).await;
    let auto = engine.auto_headers(ids[0]).await.unwrap();
    let ua = auto
        .iter()
        .find(|r| r.name.eq_ignore_ascii_case("user-agent"))
        .unwrap();
    assert!(ua.overridden);
    assert!(ua.value.as_deref().unwrap().starts_with("sendrook/"));
    completed(send(&engine, ids[0]).await.unwrap());
    let ua_lines: Vec<_> = wire_headers(&server.last())
        .into_iter()
        .filter(|(k, _)| k.eq_ignore_ascii_case("user-agent"))
        .collect();
    assert_eq!(ua_lines.len(), 1);
    assert_eq!(ua_lines[0].1, "x");
}

// ---------------------------------------------------------------- AC-07 relative paths, format

#[tokio::test]
async fn ac07_e_relative_path_inside_root() {
    let (dir, engine, _) = single(vec![]).await;
    let abs = write_file(&dir.path().join("data/a.png"), b"png");
    let rel = engine.workspace_relative_path(&abs).await.unwrap();
    assert_eq!(rel, "data/a.png");
}

#[tokio::test]
async fn ac07_h_relative_path_outside_root() {
    let (_dir, engine, _) = single(vec![]).await;
    let outside = tempfile::tempdir().unwrap();
    let abs = write_file(&outside.path().join("a.png"), b"png");
    let (code, args) = err_args(engine.workspace_relative_path(&abs).await);
    assert_eq!(code, "workspace.path_outside");
    assert!(args.contains_key("path"), "{args:?}");

    engine
        .set_user_settings_checked(
            UserSettings {
                allow_outside_workspace: true,
                ..Default::default()
            },
            engine.user_settings_snapshot().revision,
        )
        .unwrap();
    let got = engine.workspace_relative_path(&abs).await.unwrap();
    let canonical = dunce::canonicalize(&abs).unwrap();
    assert!(
        Path::new(&got) == abs || Path::new(&got) == canonical,
        "absolute path returned, got {got}"
    );
}

#[tokio::test]
async fn ac07_b_engine_format_body_json() {
    let (_dir, engine, _) = single(vec![]).await;
    let out = engine
        .format_body(
            RawLang::Json,
            r#"{"n":12345678901234567890,"a":[1,2]}"#.into(),
        )
        .await
        .unwrap();
    assert!(out.contains("  \"n\": 12345678901234567890"), "{out}");
}

#[tokio::test]
async fn ac07_g_engine_format_body_invalid_json() {
    let (_dir, engine, _) = single(vec![]).await;
    let (code, args) = err_args(engine.format_body(RawLang::Json, "{\"a\":1,".into()).await);
    assert_eq!(code, "format.json_invalid");
    assert!(args.contains_key("line") && args.contains_key("column"));
}

// ---------------------------------------------------------------- AC-08 settings layers

struct Layers {
    _dir: TempDir,
    engine: Engine,
    folder: Id,
    req: Id,
    base: String,
}

async fn layers(workspace_timeout: Option<u64>) -> Layers {
    let server = serve(|_| {
        std::thread::sleep(Duration::from_secs(1));
        OK.to_vec()
    });
    let dir = tempfile::tempdir().unwrap();
    let req = request("Slow", "GET", &format!("{}/slow", server.base));
    let req_id = req.id;
    let mut f = folder("Auth", vec![Item::Request(req)]);
    f.settings.verify_tls = Some(false);
    let folder_id = f.id;
    let mut ws = workspace("W", vec![collection("C", vec![Item::Folder(f)])]);
    ws.settings.timeout_ms = workspace_timeout;
    save_workspace(dir.path(), &ws);
    let engine = engine();
    engine
        .set_user_settings_checked(
            UserSettings {
                defaults: RequestSettings {
                    timeout_ms: Some(30000),
                    ..Default::default()
                },
                ..Default::default()
            },
            engine.user_settings_snapshot().revision,
        )
        .unwrap();
    engine.open_workspace(dir.path()).await.unwrap();
    Layers {
        _dir: dir,
        engine,
        folder: folder_id,
        req: req_id,
        base: server.base,
    }
}

#[tokio::test]
async fn ac08_a_settings_explain_values_and_sources() {
    let l = layers(Some(5000)).await;
    let e = l
        .engine
        .settings_explain(SettingsTarget::Item(l.req))
        .await
        .unwrap();
    assert_eq!(e.effective.timeout_ms, 5000);
    assert_eq!(e.sources.timeout_ms, SettingsLevel::Workspace);
    assert!(!e.effective.verify_tls);
    assert_eq!(e.sources.verify_tls, SettingsLevel::Folder(l.folder));
    assert!(e.effective.follow_redirects);
    assert_eq!(e.sources.follow_redirects, SettingsLevel::Default);
    assert_eq!(e.effective.max_redirects, 10);
    assert_eq!(e.sources.max_redirects, SettingsLevel::Default);
}

#[tokio::test]
async fn ac08_c_request_override_wins_and_times_out() {
    let l = layers(Some(5000)).await;
    let e = l
        .engine
        .set_settings(
            SettingsTarget::Item(l.req),
            RequestSettings {
                timeout_ms: Some(100),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(e.effective.timeout_ms, 100);
    assert_eq!(e.sources.timeout_ms, SettingsLevel::Request(l.req));
    let started = Instant::now();
    assert_eq!(err_code(send(&l.engine, l.req).await), "http.timeout");
    assert!(started.elapsed() < Duration::from_millis(900));
    let _ = &l.base;
}

#[tokio::test]
async fn ac08_d_clearing_override_restores_inherited() {
    let l = layers(Some(5000)).await;
    l.engine
        .set_settings(
            SettingsTarget::Item(l.req),
            RequestSettings {
                timeout_ms: Some(100),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    let e = l
        .engine
        .set_settings(SettingsTarget::Item(l.req), RequestSettings::default())
        .await
        .unwrap();
    assert_eq!(e.effective.timeout_ms, 5000);
    assert_eq!(e.sources.timeout_ms, SettingsLevel::Workspace);
}

#[tokio::test]
async fn ac08_e_user_layer_when_workspace_unset() {
    let l = layers(None).await;
    let e = l
        .engine
        .settings_explain(SettingsTarget::Item(l.req))
        .await
        .unwrap();
    assert_eq!(e.effective.timeout_ms, 30000);
    assert_eq!(e.sources.timeout_ms, SettingsLevel::User);
}

// ---------------------------------------------------------------- AC-09 / AC-10 response store

fn reply_with(headers: &str, body: &[u8]) -> Vec<u8> {
    let mut out = format!(
        "HTTP/1.1 200 OK\r\nConnection: close\r\n{headers}Content-Length: {}\r\n\r\n",
        body.len()
    )
    .into_bytes();
    out.extend_from_slice(body);
    out
}

#[tokio::test]
async fn ac09_d_response_view_parses_cookies() {
    let reply = reply_with(
        "Content-Type: application/json\r\nSet-Cookie: sid=1; Path=/; HttpOnly\r\nSet-Cookie: theme=dark\r\n",
        br#"{"ok":true}"#,
    );
    let server = serve(move |_| reply.clone());
    let (_dir, engine, ids) = single(vec![request("R", "GET", &format!("{}/", server.base))]).await;
    let view = engine
        .send_for_tab(
            "tab-1",
            ids[0],
            Default::default(),
            CancellationToken::new(),
        )
        .await
        .unwrap()
        .expect("completed");
    let set_cookies = view
        .headers
        .iter()
        .filter(|(k, _)| k.eq_ignore_ascii_case("set-cookie"))
        .count();
    assert_eq!(set_cookies, 2);
    let sid = view.cookies.iter().find(|c| c.name == "sid").unwrap();
    assert_eq!(sid.value, "1");
    assert_eq!(sid.path.as_deref(), Some("/"));
    assert!(sid.http_only);
    assert_eq!(view.body.mime.as_deref(), Some("application/json"));
    assert!(view.body.is_text);
}

/// A JSON array of exactly `target` bytes, one object per line.
pub fn json_of_size(target: usize) -> Vec<u8> {
    let mut s = String::with_capacity(target);
    s.push_str("[\n");
    let mut i = 0u64;
    loop {
        let item = format!("{{\"id\": {i}, \"name\": \"user {i}\"}},\n");
        if s.len() + item.len() + 64 > target {
            break;
        }
        s.push_str(&item);
        i += 1;
    }
    let pad = target - s.len() - "{\"id\": -1, \"name\": \"\"}\n]".len();
    s.push_str(&format!(
        "{{\"id\": -1, \"name\": \"{}\"}}\n]",
        "x".repeat(pad)
    ));
    assert_eq!(s.len(), target);
    s.into_bytes()
}

pub fn json_server(size: usize) -> crate::m1::common::Server {
    let reply = Arc::new(reply_with(
        "Content-Type: application/json\r\n",
        &json_of_size(size),
    ));
    serve(move |_| reply.as_ref().clone())
}

const LIMIT: usize = 2 * 1024 * 1024;

#[tokio::test(flavor = "multi_thread")]
async fn ac10_a_large_body_never_crosses_in_one_payload() {
    let size = 52_428_800;
    let server = json_server(size);
    let (_dir, engine, ids) =
        single(vec![request("Big", "GET", &format!("{}/", server.base))]).await;
    let view = engine
        .send_for_tab("big", ids[0], Default::default(), CancellationToken::new())
        .await
        .unwrap()
        .expect("completed");
    assert_eq!(view.body.len, size as u64);
    assert!(serde_json::to_vec(&view).unwrap().len() <= LIMIT);

    for mode in [TextMode::Raw, TextMode::Pretty] {
        let page = engine.response_text("big", mode, 0, 5000).await.unwrap();
        assert!(page.lines.len() <= 1000);
        assert!(serde_json::to_vec(&page).unwrap().len() <= LIMIT);
    }
    let bytes = engine
        .response_bytes("big", 0, 4 * 1024 * 1024)
        .await
        .unwrap();
    assert_eq!(bytes.len(), 1024 * 1024);
    let hits = engine
        .response_search(
            "big",
            SearchQuery {
                mode: TextMode::Raw,
                pattern: "id".into(),
                regex: false,
                case_sensitive: false,
            },
        )
        .await
        .unwrap();
    assert!(serde_json::to_vec(&hits).unwrap().len() <= LIMIT);
    engine.close_response("big");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_d_search_capped_at_10000_hits() {
    let server = json_server(3 * 1024 * 1024);
    let (_dir, engine, ids) = single(vec![request("R", "GET", &format!("{}/", server.base))]).await;
    engine
        .send_for_tab("t", ids[0], Default::default(), CancellationToken::new())
        .await
        .unwrap()
        .unwrap();
    let hits = engine
        .response_search(
            "t",
            SearchQuery {
                mode: TextMode::Raw,
                pattern: r#""id":\s*\d+"#.into(),
                regex: true,
                case_sensitive: true,
            },
        )
        .await
        .unwrap();
    assert_eq!(hits.len(), 10_000);
    let page = engine
        .response_text("t", TextMode::Raw, 1, 1)
        .await
        .unwrap();
    assert!(page.total_lines > 10_000);
    assert_eq!(page.start, 1);
    assert!(page.lines[0].contains("\"id\": 0"));
}

/// Files of exactly `size` bytes under the temp dir (spill files of this test).
fn spill_files(size: u64) -> usize {
    fn walk(dir: &Path, size: u64, depth: u32) -> usize {
        let Ok(entries) = fs::read_dir(dir) else {
            return 0;
        };
        entries
            .flatten()
            .map(|e| {
                let p = e.path();
                match e.metadata() {
                    Ok(m) if m.is_file() && m.len() == size => 1,
                    Ok(m) if m.is_dir() && depth > 0 => walk(&p, size, depth - 1),
                    _ => 0,
                }
            })
            .sum()
    }
    walk(&std::env::temp_dir(), size, 3)
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_f_close_and_resend_remove_spill_files() {
    let size = 12_582_919;
    let server = json_server(size);
    let (_dir, engine, ids) = single(vec![request("R", "GET", &format!("{}/", server.base))]).await;
    let base = spill_files(size as u64);
    engine
        .send_for_tab(
            "spill",
            ids[0],
            Default::default(),
            CancellationToken::new(),
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(spill_files(size as u64), base + 1);
    engine
        .send_for_tab(
            "spill",
            ids[0],
            Default::default(),
            CancellationToken::new(),
        )
        .await
        .unwrap()
        .unwrap();
    // M2 keeps the previous send for compare (current + previous snapshot per tab),
    // so a resend keeps two bodies and a third send drops the oldest.
    assert_eq!(spill_files(size as u64), base + 2, "previous body kept");
    engine
        .send_for_tab(
            "spill",
            ids[0],
            Default::default(),
            CancellationToken::new(),
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(spill_files(size as u64), base + 2, "oldest body removed");
    engine.close_response("spill");
    assert_eq!(spill_files(size as u64), base);
    assert_eq!(
        err_code(engine.response_text("spill", TextMode::Raw, 0, 10).await),
        "engine.no_response"
    );
}

#[tokio::test]
async fn ac10_g_bad_regex_and_no_response() {
    let server = serve_static(OK);
    let (_dir, engine, ids) = single(vec![request("R", "GET", &format!("{}/", server.base))]).await;
    assert_eq!(
        err_code(engine.response_text("never", TextMode::Raw, 0, 10).await),
        "engine.no_response"
    );
    engine
        .send_for_tab("t", ids[0], Default::default(), CancellationToken::new())
        .await
        .unwrap()
        .unwrap();
    let (code, args) = err_args(
        engine
            .response_search(
                "t",
                SearchQuery {
                    mode: TextMode::Raw,
                    pattern: "(".into(),
                    regex: true,
                    case_sensitive: false,
                },
            )
            .await,
    );
    assert_eq!(code, "engine.bad_regex");
    assert!(args.contains_key("reason"));
}

// ---------------------------------------------------------------- AC-15 watcher + conflicts

async fn watched() -> (TempDir, Engine, Id, PathBuf) {
    let (dir, engine, ids) = single(vec![request("Login", "GET", "https://h/old")]).await;
    let file = dir.path().join("collections/c/login.req.yaml");
    assert!(file.is_file());
    // Let the watcher settle.
    tokio::time::sleep(Duration::from_millis(300)).await;
    (dir, engine, ids[0], file)
}

fn rewrite_url(file: &Path, from: &str, to: &str) {
    let text = fs::read_to_string(file).unwrap();
    assert!(text.contains(from));
    fs::write(file, text.replace(from, to)).unwrap();
}

async fn next_event(
    rx: &mut tokio::sync::broadcast::Receiver<WorkspaceEvent>,
    within: Duration,
) -> Option<WorkspaceEvent> {
    tokio::time::timeout(within, rx.recv())
        .await
        .ok()
        .and_then(Result::ok)
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_a_external_change_emits_event_and_reloads() {
    let (_dir, engine, id, file) = watched().await;
    let mut rx = engine.subscribe();
    let started = Instant::now();
    rewrite_url(&file, "https://h/old", "https://h/new");
    let ev = next_event(&mut rx, Duration::from_secs(2))
        .await
        .expect("event within 2 s");
    assert!(started.elapsed() <= Duration::from_secs(2));
    assert!(ev.changed.contains(&id), "{ev:?}");
    let draft = engine.request(id).await.unwrap();
    assert_eq!(draft.request.url, "https://h/new");
    assert!(draft.conflict.is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_b_change_under_draft_is_conflict_draft_kept() {
    let (_dir, engine, id, file) = watched().await;
    edit(&engine, id, RequestEdit::Name("Mine".into())).await;
    let mut rx = engine.subscribe();
    rewrite_url(&file, "https://h/old", "https://h/new");
    let ev = next_event(&mut rx, Duration::from_secs(2))
        .await
        .expect("event");
    assert!(
        ev.conflicts
            .iter()
            .any(|(c, k)| *c == id && *k == ConflictKind::ChangedOnDisk)
    );
    let draft = engine.request(id).await.unwrap();
    assert_eq!(draft.conflict, Some(ConflictKind::ChangedOnDisk));
    assert_eq!(draft.request.name, "Mine");
    assert!(draft.dirty);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_c_resolve_keep_mine_and_take_disk() {
    let (_dir, engine, id, file) = watched().await;
    edit(&engine, id, RequestEdit::Name("Mine".into())).await;
    let mut rx = engine.subscribe();
    rewrite_url(&file, "https://h/old", "https://h/new");
    next_event(&mut rx, Duration::from_secs(2))
        .await
        .expect("event");
    let kept = engine
        .resolve_conflict(id, ConflictChoice::KeepMine)
        .await
        .unwrap();
    assert_eq!(kept.request.name, "Mine");
    assert!(kept.dirty);
    assert!(kept.conflict.is_none());

    rewrite_url(&file, "https://h/new", "https://h/newer");
    next_event(&mut rx, Duration::from_secs(2))
        .await
        .expect("event");
    let taken = engine
        .resolve_conflict(id, ConflictChoice::TakeDisk)
        .await
        .unwrap();
    assert_eq!(taken.request.url, "https://h/newer");
    assert_eq!(taken.request.name, "Login");
    assert!(!taken.dirty);
    assert!(taken.conflict.is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_d_own_save_is_not_a_conflict() {
    let (_dir, engine, id, _file) = watched().await;
    let mut rx = engine.subscribe();
    edit(&engine, id, RequestEdit::Url("https://h/saved".into())).await;
    engine.save_request(id).await.unwrap();
    let deadline = Instant::now() + Duration::from_millis(1500);
    while let Some(ev) =
        next_event(&mut rx, deadline.saturating_duration_since(Instant::now())).await
    {
        assert!(ev.conflicts.is_empty(), "{ev:?}");
    }
    let draft = engine.request(id).await.unwrap();
    assert!(draft.conflict.is_none());
    assert!(!draft.dirty);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_e_deleted_under_draft_keep_mine_recreates() {
    let (_dir, engine, id, file) = watched().await;
    edit(&engine, id, RequestEdit::Url("https://h/mine".into())).await;
    let mut rx = engine.subscribe();
    fs::remove_file(&file).unwrap();
    let ev = next_event(&mut rx, Duration::from_secs(2))
        .await
        .expect("event");
    assert!(
        ev.conflicts
            .iter()
            .any(|(c, k)| *c == id && *k == ConflictKind::DeletedOnDisk)
    );
    assert_eq!(
        engine.request(id).await.unwrap().conflict,
        Some(ConflictKind::DeletedOnDisk)
    );
    engine
        .resolve_conflict(id, ConflictChoice::KeepMine)
        .await
        .unwrap();
    engine.save_request(id).await.unwrap();
    let path = engine.item_file(id).unwrap();
    assert!(path.is_file());
    assert_eq!(file_id(&path), id);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_f_changes_in_local_dir_ignored() {
    let (dir, engine, _id, _file) = watched().await;
    let mut rx = engine.subscribe();
    // The raw watcher too: the engine reloading nothing would hide a reported path.
    let (_watch, raw) = sendrook_workspace::watch(dir.path()).unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    write_file(&dir.path().join(".sendrook/local.yaml"), b"open_tabs: []\n");
    write_file(&dir.path().join(".sendrook/other.txt"), b"x");
    assert!(
        next_event(&mut rx, Duration::from_millis(1500))
            .await
            .is_none()
    );
    let reported: Vec<Vec<PathBuf>> = raw.try_iter().collect();
    assert!(reported.is_empty(), "{reported:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_g_fifty_changes_one_event() {
    let reqs: Vec<_> = (0..50)
        .map(|i| request(&format!("R{i}"), "GET", &format!("https://h/old-{i}")))
        .collect();
    let (dir, engine, ids) = single(reqs).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    // The new contents are written outside the workspace first, then renamed in
    // one tight loop: the burst stays inside the watcher's debounce window even
    // when a loaded machine stalls between the slower read-and-write steps.
    let stage = tempfile::tempdir_in(dir.path().parent().unwrap()).unwrap();
    let moves: Vec<_> = (0..50)
        .map(|i| {
            let f = dir.path().join(format!("collections/c/r{i}.req.yaml"));
            let staged = stage.path().join(format!("r{i}.req.yaml"));
            fs::copy(&f, &staged).unwrap();
            rewrite_url(
                &staged,
                &format!("https://h/old-{i}"),
                &format!("https://h/new-{i}"),
            );
            (staged, f)
        })
        .collect();
    let mut rx = engine.subscribe();
    for (staged, f) in &moves {
        fs::rename(staged, f).unwrap();
    }
    let first = next_event(&mut rx, Duration::from_secs(2))
        .await
        .expect("event");
    assert!(
        next_event(&mut rx, Duration::from_millis(1500))
            .await
            .is_none(),
        "one event only"
    );
    for id in ids {
        assert!(first.changed.contains(&id));
    }
}

// ---------------------------------------------------------------- AC-16 workspace lifecycle

#[tokio::test]
async fn ac16_a_templates() {
    let e = engine();
    let demo = tempfile::tempdir().unwrap();
    let snap = e
        .create_workspace(demo.path(), "Demo", WorkspaceTemplate::Demo)
        .await
        .unwrap();
    assert!(count_requests(&snap.tree.nodes) >= 3);
    assert_eq!(snap.tree.name, "Demo");
    let reopened = e.open_workspace(demo.path()).await.unwrap();
    assert!(count_requests(&reopened.tree.nodes) >= 3);

    let empty = tempfile::tempdir().unwrap();
    let snap = e
        .create_workspace(empty.path(), "Empty", WorkspaceTemplate::Empty)
        .await
        .unwrap();
    assert!(snap.tree.nodes.is_empty());
}

#[tokio::test]
async fn ac16_d_open_non_workspace_not_found() {
    let e = engine();
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        err_code(e.open_workspace(dir.path()).await),
        "workspace.not_found"
    );
    let (code, args) = err_args(e.open_workspace(&dir.path().join("nope")).await);
    assert_eq!(code, "workspace.not_found");
    assert!(args.contains_key("path"));
}

#[tokio::test]
async fn ac16_e_newer_format_is_read_only() {
    let fx = users().await;
    let manifest = fx.path("sendrook.yaml");
    let text = fs::read_to_string(&manifest).unwrap();
    // Fixtures are written at CURRENT_FORMAT_VERSION or below; one above it is newer.
    let newer = format!(
        "format_version: {}",
        sendrook_model::CURRENT_FORMAT_VERSION + 1
    );
    let raised: String = text
        .lines()
        .map(|l| {
            if l.starts_with("format_version:") {
                format!("{newer}\n")
            } else {
                format!("{l}\n")
            }
        })
        .collect();
    fs::write(&manifest, raised).unwrap();
    let snap = fx.engine.open_workspace(fx.root()).await.unwrap();
    assert!(snap.tree.read_only);
    let before = files(fx.root());
    assert_eq!(
        err_code(
            fx.engine
                .create_item(ParentRef::Collection(fx.users), NewItem::Request, "X", None)
                .await
        ),
        "workspace.read_only"
    );
    assert_eq!(
        err_code(fx.engine.rename_item(fx.other, "Y").await),
        "workspace.read_only"
    );
    assert_eq!(
        err_code(fx.engine.delete_items(&[fx.other]).await),
        "workspace.read_only"
    );
    // Either the edit itself or the save of that draft is refused.
    match fx
        .engine
        .edit_request(fx.other, RequestEdit::Url("https://h/x".into()))
        .await
    {
        Err(e) => assert_eq!(e.code(), "workspace.read_only"),
        Ok(_) => assert_eq!(
            err_code(fx.engine.save_request(fx.other).await),
            "workspace.read_only"
        ),
    }
    assert_eq!(files(fx.root()), before);
}

// ---------------------------------------------------------------- AC-19 path guard

struct Guard {
    _tmp: TempDir,
    root: PathBuf,
    outside: PathBuf,
}

fn guard_dirs() -> Guard {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("w");
    let outside = tmp.path().join("outside");
    write_file(&outside.join("s.bin"), b"secret");
    write_file(&root.join("data/a.bin"), b"inside");
    Guard {
        _tmp: tmp,
        root,
        outside,
    }
}

async fn open_guard(
    g: &Guard,
    reqs: Vec<sendrook_model::Request>,
    ws_cert: Option<ClientCert>,
) -> Engine {
    let items = reqs.into_iter().map(Item::Request).collect();
    let mut ws = workspace("W", vec![collection("C", items)]);
    ws.settings.client_cert = ws_cert;
    save_workspace(&g.root, &ws);
    let e = engine();
    e.open_workspace(&g.root).await.unwrap();
    e
}

fn binary(url: &str, path: &str) -> sendrook_model::Request {
    let mut r = request("Bin", "POST", url);
    r.body = Body::binary(path);
    r
}

async fn assert_outside(e: &Engine, id: Id, server: &crate::m1::common::Server) {
    let (code, args) = err_args(send(e, id).await);
    assert_eq!(code, "workspace.path_outside");
    assert!(args.contains_key("path"), "{args:?}");
    assert_eq!(server.connections(), 0, "no connection opened");
}

#[tokio::test]
async fn ac19_a_inside_root_sends() {
    let g = guard_dirs();
    let server = serve_static(OK);
    let r = binary(&format!("{}/", server.base), "data/a.bin");
    let id = r.id;
    let e = open_guard(&g, vec![r], None).await;
    completed(send(&e, id).await.unwrap());
    assert!(server.last().ends_with(b"inside"));
}

#[tokio::test]
async fn ac19_b_dotdot_outside_blocked_before_connect() {
    let g = guard_dirs();
    let server = serve_static(OK);
    let r = binary(&format!("{}/", server.base), "../outside/s.bin");
    let id = r.id;
    let e = open_guard(&g, vec![r], None).await;
    assert_outside(&e, id, &server).await;
}

#[tokio::test]
async fn ac19_c_absolute_outside_blocked() {
    let g = guard_dirs();
    let server = serve_static(OK);
    let abs = g.outside.join("s.bin").to_string_lossy().to_string();
    let r = binary(&format!("{}/", server.base), &abs);
    let id = r.id;
    let e = open_guard(&g, vec![r], None).await;
    assert_outside(&e, id, &server).await;
}

#[cfg(unix)]
#[tokio::test]
async fn ac19_d_symlink_outside_blocked() {
    let g = guard_dirs();
    std::os::unix::fs::symlink(g.outside.join("s.bin"), g.root.join("data/link")).unwrap();
    let server = serve_static(OK);
    let r = binary(&format!("{}/", server.base), "data/link");
    let id = r.id;
    let e = open_guard(&g, vec![r], None).await;
    assert_outside(&e, id, &server).await;
}

#[tokio::test]
async fn ac19_e_multipart_file_outside_blocked() {
    let g = guard_dirs();
    let server = serve_static(OK);
    let mut r = request("Multi", "POST", &format!("{}/", server.base));
    r.body = Body::multipart(vec![MultipartPart::new(
        "f",
        PartValue::file("../outside/s.bin", None),
    )]);
    let id = r.id;
    let e = open_guard(&g, vec![r], None).await;
    assert_outside(&e, id, &server).await;
}

#[tokio::test]
async fn ac19_e_workspace_client_cert_outside_blocked() {
    let g = guard_dirs();
    write_file(&g.outside.join("c.pem"), b"cert");
    write_file(&g.outside.join("k.pem"), b"key");
    let server = serve_static(OK);
    let r = request("Cert", "GET", &format!("{}/", server.base));
    let id = r.id;
    let cert = ClientCert::new("../outside/c.pem", "../outside/k.pem");
    let e = open_guard(&g, vec![r], Some(cert)).await;
    assert_outside(&e, id, &server).await;
}

#[tokio::test]
async fn ac19_f_allow_outside_lets_everything_through() {
    let g = guard_dirs();
    let server = serve_static(OK);
    let url = format!("{}/", server.base);
    let abs = g.outside.join("s.bin").to_string_lossy().to_string();
    let mut reqs = vec![binary(&url, "../outside/s.bin"), binary(&url, &abs)];
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(g.outside.join("s.bin"), g.root.join("data/link")).unwrap();
        reqs.push(binary(&url, "data/link"));
    }
    let mut multi = request("Multi", "POST", &url);
    multi.body = Body::multipart(vec![MultipartPart::new(
        "f",
        PartValue::file("../outside/s.bin", None),
    )]);
    reqs.push(multi);
    let ids: Vec<Id> = reqs.iter().map(|r| r.id).collect();
    let e = open_guard(&g, reqs, None).await;
    e.set_user_settings_checked(
        UserSettings {
            allow_outside_workspace: true,
            ..Default::default()
        },
        e.user_settings_snapshot().revision,
    )
    .unwrap();
    for id in ids {
        completed(send(&e, id).await.unwrap());
        assert!(server.last().windows(6).any(|w| w == b"secret"));
    }

    // Workspace-level client cert outside root: no longer a path error.
    let g2 = guard_dirs();
    write_file(&g2.outside.join("c.pem"), b"cert");
    write_file(&g2.outside.join("k.pem"), b"key");
    let r = request("Cert", "GET", &url);
    let id = r.id;
    let e = open_guard(
        &g2,
        vec![r],
        Some(ClientCert::new("../outside/c.pem", "../outside/k.pem")),
    )
    .await;
    e.set_user_settings_checked(
        UserSettings {
            allow_outside_workspace: true,
            ..Default::default()
        },
        e.user_settings_snapshot().revision,
    )
    .unwrap();
    if let Err(err) = send(&e, id).await {
        assert_ne!(err.code(), "workspace.path_outside");
    }
}

#[tokio::test]
async fn ac19_g_user_level_client_cert_outside_allowed() {
    let g = guard_dirs();
    write_file(&g.outside.join("c.pem"), b"cert");
    write_file(&g.outside.join("k.pem"), b"key");
    let server = serve_static(OK);
    let r = request("Cert", "GET", &format!("{}/", server.base));
    let id = r.id;
    let e = open_guard(&g, vec![r], None).await;
    e.set_user_settings_checked(
        UserSettings {
            defaults: RequestSettings {
                client_cert: Some(ClientCert::new(
                    g.outside.join("c.pem").to_string_lossy(),
                    g.outside.join("k.pem").to_string_lossy(),
                )),
                ..Default::default()
            },
            ..Default::default()
        },
        e.user_settings_snapshot().revision,
    )
    .unwrap();
    if let Err(err) = send(&e, id).await {
        assert_ne!(err.code(), "workspace.path_outside");
    }
}

#[tokio::test]
async fn ac19_h_missing_file_in_root_is_read_file() {
    let g = guard_dirs();
    let server = serve_static(OK);
    let r = binary(&format!("{}/", server.base), "data/missing.bin");
    let id = r.id;
    let e = open_guard(&g, vec![r], None).await;
    assert_eq!(err_code(send(&e, id).await), "http.read_file");
}

#[cfg(windows)]
#[tokio::test]
async fn ac19_i_windows_backslash_dotdot_blocked() {
    let g = guard_dirs();
    let server = serve_static(OK);
    let r = binary(&format!("{}/", server.base), "..\\outside\\s.bin");
    let id = r.id;
    let e = open_guard(&g, vec![r], None).await;
    assert_outside(&e, id, &server).await;
}

// ---------------------------------------------------------------- AC-20 user settings

#[test]
fn ac20_b_user_settings_saved_atomically_and_reloaded() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    assert_eq!(
        Engine::load_user_settings(&path).unwrap(),
        UserSettings::default()
    );
    let s = UserSettings {
        language: Some("en".into()),
        theme: Theme::Dark,
        editor_font_size: 14,
        display_limit_bytes: 1024 * 1024,
        ca_cert_path: Some("/certs/ca.pem".into()),
        defaults: RequestSettings {
            proxy: Some("http://127.0.0.1:3128".into()),
            timeout_ms: Some(200),
            ..Default::default()
        },
        ..Default::default()
    };
    std::fs::write(&path, serde_json::to_vec_pretty(&s).unwrap()).unwrap();
    assert_eq!(Engine::load_user_settings(&path).unwrap(), s);
    let names: Vec<String> = fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .collect();
    assert_eq!(names, vec!["settings.json"], "no temp file left behind");
    let json: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert!(json.is_object());
}

#[tokio::test]
async fn ac20_c_user_default_proxy_used() {
    let proxy = serve_static(OK);
    let r = request("P", "GET", "http://sendrook-proxy-test.invalid/x");
    let (_dir, engine, ids) = single(vec![r]).await;
    engine
        .set_user_settings_checked(
            UserSettings {
                defaults: RequestSettings {
                    proxy: Some(proxy.base.clone()),
                    ..Default::default()
                },
                ..Default::default()
            },
            engine.user_settings_snapshot().revision,
        )
        .unwrap();
    completed(send(&engine, ids[0]).await.unwrap());
    let line = request_line(&proxy.last());
    assert!(line.contains("sendrook-proxy-test.invalid/x"), "{line}");
}

#[tokio::test]
async fn ac20_d_user_ca_file_trusts_self_signed_server() {
    let t = tls(&[b"http/1.1"]);
    let ca_dir = tempfile::tempdir().unwrap();
    let ca = write_file(&ca_dir.path().join("ca.pem"), t.ca_pem.as_bytes());
    let addr = tls_server(t.acceptor, |_| OK.to_vec()).await;
    let r = request("TLS", "GET", &format!("https://localhost:{}/", addr.port()));
    let (_dir, engine, ids) = single(vec![r]).await;
    assert_eq!(err_code(send(&engine, ids[0]).await), "http.tls");
    engine
        .set_user_settings_checked(
            UserSettings {
                ca_cert_path: Some(ca.to_string_lossy().to_string()),
                ..Default::default()
            },
            engine.user_settings_snapshot().revision,
        )
        .unwrap();
    let (resp, _, _) = completed(send(&engine, ids[0]).await.unwrap());
    assert_eq!(resp.status, 200);
}

#[test]
fn ac20_g_corrupt_settings_is_settings_parse() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    fs::write(&path, "{\n  \"theme\": ").unwrap();
    let (code, args) = err_args(Engine::load_user_settings(&path));
    assert_eq!(code, "engine.settings_parse");
    for key in ["path", "line", "column"] {
        assert!(args.contains_key(key), "{args:?}");
    }
}

#[tokio::test]
async fn ac20_i_user_ca_not_pem_is_tls_error() {
    let t = tls(&[b"http/1.1"]);
    let addr = tls_server(t.acceptor, |_| OK.to_vec()).await;
    let ca_dir = tempfile::tempdir().unwrap();
    let ca = write_file(&ca_dir.path().join("ca.pem"), b"garbage");
    let r = request("TLS", "GET", &format!("https://localhost:{}/", addr.port()));
    let (_dir, engine, ids) = single(vec![r]).await;
    engine
        .set_user_settings_checked(
            UserSettings {
                ca_cert_path: Some(ca.to_string_lossy().to_string()),
                ..Default::default()
            },
            engine.user_settings_snapshot().revision,
        )
        .unwrap();
    assert_eq!(err_code(send(&engine, ids[0]).await), "http.tls");
}

// ---------------------------------------------------------------- AC-21 async open

/// 50 folders × 100 requests in one collection.
pub fn big_workspace(dir: &Path) {
    let folders = (0..50)
        .map(|f| {
            let reqs = (0..100)
                .map(|r| Item::Request(request(&format!("R {f} {r}"), "GET", "https://h/x")))
                .collect();
            Item::Folder(folder(&format!("F {f}"), reqs))
        })
        .collect();
    save_workspace(dir, &workspace("Big", vec![collection("C", folders)]));
}

#[test]
fn ac21_a_open_does_not_block_current_thread_runtime() {
    let dir = tempfile::tempdir().unwrap();
    big_workspace(dir.path());
    let engine = engine();
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(async {
        let ticks = Arc::new(std::sync::atomic::AtomicU64::new(0));
        let counter = ticks.clone();
        let ticker = tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_millis(10));
            loop {
                interval.tick().await;
                counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
        });
        let started = Instant::now();
        let snap = engine.open_workspace(dir.path()).await.unwrap();
        let elapsed = started.elapsed().as_millis() as u64;
        ticker.abort();
        assert_eq!(count_requests(&snap.tree.nodes), 5000);
        let got = ticks.load(std::sync::atomic::Ordering::SeqCst);
        let need = (elapsed / 10).saturating_sub(2);
        assert!(got >= need, "ticks {got} < {need} over {elapsed} ms");
    });
}

#[tokio::test]
async fn ac21_d_blocking_create_inside_runtime_rejected() {
    let e = engine();
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        err_code(e.create_workspace_blocking(dir.path(), "X")),
        "engine.blocking_in_async"
    );
}

#[test]
fn ac21_c_blocking_create_outside_runtime_works() {
    let e = engine();
    let dir = tempfile::tempdir().unwrap();
    let snap = e.create_workspace_blocking(dir.path(), "Cli").unwrap();
    assert_eq!(snap.tree.name, "Cli");
    assert!(dir.path().join("sendrook.yaml").is_file());
}

// ---------------------------------------------------------------- AC-25 unknown keys, scoped save

#[tokio::test]
async fn ac25_a_unknown_keys_survive_edit_and_save() {
    let mut r = request("R", "POST", "https://h/x");
    let mut row = kv("X-A", "1");
    row.extra.insert("x-custom".into(), serde_json::json!(1));
    r.headers = vec![row];
    let mut extra = sendrook_model::Extra::new();
    extra.insert("x-custom".into(), serde_json::json!(1));
    r.body = Body::Raw {
        lang: RawLang::Json,
        text: "{}".into(),
        extra,
    };
    let (dir, engine, ids) = single(vec![r]).await;
    let id = ids[0];
    let draft = engine.request(id).await.unwrap();
    // The frontend receives JSON and sends JSON back.
    let mut json = serde_json::to_value(&draft.request.headers).unwrap();
    json[0]["value"] = serde_json::json!("2");
    let headers = serde_json::from_value(json).unwrap();
    edit(&engine, id, RequestEdit::Headers(headers)).await;
    engine.save_request(id).await.unwrap();
    let file = dir.path().join("collections/c/r.req.yaml");
    let saved = sendrook_workspace::read_request_file(&file).unwrap();
    assert_eq!(saved.headers[0].value, "2");
    assert!(saved.headers[0].extra.contains_key("x-custom"));
    let Body::Raw { extra, .. } = &saved.body else {
        panic!("raw body");
    };
    assert!(extra.contains_key("x-custom"));
}

#[tokio::test]
async fn ac25_b_save_writes_only_that_request() {
    let (dir, engine, ids) = single(vec![
        request("A", "GET", "https://h/a"),
        request("B", "GET", "https://h/b"),
    ])
    .await;
    edit(&engine, ids[0], RequestEdit::Url("https://h/a2".into())).await;
    edit(&engine, ids[1], RequestEdit::Url("https://h/b2".into())).await;
    let before = files(dir.path());
    engine.save_request(ids[0]).await.unwrap();
    let after = files(dir.path());
    assert_eq!(
        changed(&before, &after),
        vec!["collections/c/a.req.yaml".to_string()]
    );
    assert_eq!(engine.dirty_requests().await, vec![ids[1]]);
    assert!(engine.request(ids[1]).await.unwrap().dirty);
}

// ---------------------------------------------------------------- discard (AC-15.k backing)

#[tokio::test]
async fn ac15_k_discard_draft_restores_saved() {
    let (_dir, engine, ids) = single(vec![request("A", "GET", "https://h/a")]).await;
    edit(
        &engine,
        ids[0],
        RequestEdit::Url("https://h/changed".into()),
    )
    .await;
    let d = engine.discard_draft(ids[0]).await.unwrap();
    assert_eq!(d.request.url, "https://h/a");
    assert!(!d.dirty);
    assert!(engine.dirty_requests().await.is_empty());
}
