//! Machine preferences and transfers: the Welcome window on start, cookie files, code
//! snippets with templates kept, prompt answers remembered until the app quits,
//! decompressing turned off, and what happens to unsaved edits when the file changes.

#[path = "acceptance_m3/common.rs"]
mod common;

use std::fs;
use std::io::Write;
use std::path::Path;
use std::sync::Arc;

use common::{
    Fx, Reply, body_bytes, codes, collection, environment, err_code, find_file, request,
    save_workspace, serve, var, var_prompt, with_headers, workspace,
};
use sendrook_engine::{Engine, EngineShared, SharedOptions, WorkspaceRegistry};
use sendrook_model::{
    ConflictKind, CookieRow, FileChangePolicy, Id, Item, Request, RequestEdit, SecretScope,
    SendContext, SnippetLang, UserSettings, Variable, Variables, from_yaml, to_yaml,
};
use sendrook_storage::{MemoryStore, SecretStore, secret_key};

fn set_user(engine: &Engine, edit: impl FnOnce(&mut UserSettings)) {
    let snap = engine.user_settings_snapshot();
    let mut user = snap.settings;
    edit(&mut user);
    engine
        .set_user_settings_checked(user, snap.revision)
        .unwrap();
}

/// One collection holding request `name` at `url`.
async fn one_request(url: &str) -> (Fx, Id) {
    let r = request("A", "GET", url);
    let id = r.id;
    let fx = Fx::open(&workspace(vec![collection(
        "Users",
        vec![Item::Request(r)],
    )]))
    .await;
    (fx, id)
}

// ------------------------------------------------------------- startup

#[test]
fn settings_without_the_new_keys_read_as_welcome_decompress_and_ask() {
    let user: UserSettings = serde_json::from_str("{}").unwrap();
    assert!(user.show_welcome);
    assert!(user.http.decompress);
    assert_eq!(user.file_change, FileChangePolicy::Ask);
    let user: UserSettings = serde_json::from_str(
        r#"{"show_welcome":false,"http":{"decompress":false},"file_change":"reload_if_clean"}"#,
    )
    .unwrap();
    assert!(!user.show_welcome);
    assert!(!user.http.decompress);
    assert_eq!(user.file_change, FileChangePolicy::ReloadIfClean);
    let back: UserSettings = serde_json::from_str(&serde_json::to_string(&user).unwrap()).unwrap();
    assert_eq!(back, user);
}

#[test]
fn startup_workspace_is_the_newest_recent_that_exists_unless_welcome_is_on() {
    let parent = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let (gone, kept, older) = (
        parent.path().join("gone"),
        parent.path().join("kept"),
        parent.path().join("older"),
    );
    save_workspace(&kept, &workspace(vec![]));
    save_workspace(&older, &workspace(vec![]));
    let settings = data.path().join("settings.json");
    let write = |welcome: bool| {
        let recent = [&gone, &kept, &older].map(|p| p.display().to_string());
        let json = serde_json::json!({ "show_welcome": welcome, "recent_workspaces": recent });
        fs::write(&settings, json.to_string()).unwrap();
        let shared = EngineShared::new(SharedOptions {
            settings_path: Some(settings.clone()),
            data_dir: Some(data.path().to_path_buf()),
            ..SharedOptions::new(sendrook_test_support::memory_stores())
        })
        .unwrap();
        WorkspaceRegistry::new(shared).startup_workspace()
    };
    assert_eq!(write(false), Some(kept.display().to_string()));
    assert_eq!(write(true), None);
}

// ------------------------------------------------------------- cookies

fn cookie(domain: &str, name: &str, value: &str) -> CookieRow {
    CookieRow {
        domain: domain.into(),
        path: "/".into(),
        name: name.into(),
        value: value.into(),
        expires: None,
        secure: false,
        http_only: false,
        same_site: None,
        host_only: true,
        persistent: false,
    }
}

fn sorted(mut rows: Vec<CookieRow>) -> Vec<CookieRow> {
    rows.sort_by(|a, b| (&a.domain, &a.name).cmp(&(&b.domain, &b.name)));
    rows
}

#[tokio::test]
async fn cookie_files_import_by_key_and_export_the_whole_jar() {
    let (fx, _) = one_request("http://127.0.0.1:9/").await;
    let e = &fx.engine;
    let rev = e.cookies_list().await.unwrap().revision;
    e.cookie_set(cookie("a.test", "sid", "old"), rev)
        .await
        .unwrap();
    e.cookie_set(cookie("a.test", "keep", "1"), rev + 1)
        .await
        .unwrap();

    let file = fx.path("in.json");
    let rows = vec![cookie("a.test", "sid", "new"), cookie("b.test", "x", "y")];
    fs::write(&file, serde_json::to_vec(&rows).unwrap()).unwrap();
    assert_eq!(e.cookies_import(&file).await.unwrap(), 2);
    let jar = sorted(e.cookies_list().await.unwrap().cookies);
    assert_eq!(
        jar,
        sorted(vec![
            cookie("a.test", "keep", "1"),
            cookie("a.test", "sid", "new"),
            cookie("b.test", "x", "y"),
        ])
    );

    let out = fx.path("out.json");
    e.cookies_export(&out).await.unwrap();
    let exported: Vec<CookieRow> = serde_json::from_slice(&fs::read(&out).unwrap()).unwrap();
    assert_eq!(sorted(exported), jar);
}

#[tokio::test]
async fn a_bad_cookie_file_adds_nothing() {
    let (fx, _) = one_request("http://127.0.0.1:9/").await;
    let e = &fx.engine;
    let rev = e.cookies_list().await.unwrap().revision;
    e.cookie_set(cookie("a.test", "sid", "old"), rev)
        .await
        .unwrap();
    let before = e.cookies_list().await.unwrap();

    let file = fx.path("bad.json");
    fs::write(&file, "{ not json").unwrap();
    assert_eq!(
        err_code(e.cookies_import(&file).await),
        "cookies.invalid_file"
    );
    // The second row is refused, so the first is not added either.
    let rows = vec![cookie("b.test", "ok", "1"), cookie("", "", "x")];
    fs::write(&file, serde_json::to_vec(&rows).unwrap()).unwrap();
    assert_eq!(
        err_code(e.cookies_import(&file).await),
        "cookies.invalid_file"
    );
    assert_eq!(
        err_code(e.cookies_import(&fx.path("missing.json")).await),
        "workspace.io"
    );
    assert_eq!(e.cookies_list().await.unwrap(), before);
}

// ------------------------------------------------------------- snippets

#[tokio::test]
async fn unresolved_snippet_keeps_every_template_and_no_secret() {
    let r = with_headers(
        request("A", "GET", "{{baseUrl}}/users"),
        &[("Authorization", "Bearer {{token}}")],
    );
    let id = r.id;
    let mut ws = workspace(vec![collection("Users", vec![Item::Request(r)])]);
    let token = Variable {
        secret: true,
        ..var("token", "")
    };
    let dev = environment("Dev", vec![var("baseUrl", "https://api.example"), token]);
    let dev_id = dev.id;
    ws.environments = vec![dev];
    let store = Arc::new(MemoryStore::default());
    store
        .set(
            &secret_key(&ws.id, &SecretScope::Environment { id: dev_id }, "token"),
            "s3cret",
        )
        .unwrap();
    let engine = Engine::with_shared(
        EngineShared::new(SharedOptions {
            secret_store: std::sync::Arc::new(sendrook_storage::OneStore(store)),
            ..SharedOptions::new(sendrook_test_support::memory_stores())
        })
        .unwrap(),
    );
    let fx = Fx::open_on(&ws, engine).await;
    fx.select(dev_id).await;

    let raw = fx
        .engine
        .export_snippet_unresolved(id, SnippetLang::Curl)
        .await
        .unwrap();
    assert!(raw.text.contains("{{baseUrl}}/users"), "{}", raw.text);
    assert!(raw.text.contains("Bearer {{token}}"), "{}", raw.text);
    assert!(!raw.text.contains("api.example"), "{}", raw.text);
    assert!(!raw.text.contains("s3cret"), "{}", raw.text);

    let resolved = fx
        .engine
        .export_snippet(
            id,
            SnippetLang::Curl,
            sendrook_model::EnvironmentSelection::Active,
        )
        .await
        .unwrap();
    assert!(
        resolved.text.contains("https://api.example/users"),
        "{}",
        resolved.text
    );
    assert!(!resolved.text.contains("{{baseUrl}}"), "{}", resolved.text);
}

// ------------------------------------------------------------- prompts

fn answers(pairs: &[(&str, &str)]) -> Variables {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

#[tokio::test]
async fn remembered_prompt_answers_are_reused_and_given_ones_win() {
    let r = request("A", "GET", "http://127.0.0.1:9/{{code}}");
    let id = r.id;
    let mut ws = workspace(vec![collection("Users", vec![Item::Request(r)])]);
    let env = environment("Dev", vec![var_prompt("code", "")]);
    let env_id = env.id;
    ws.environments = vec![env];
    let fx = Fx::open(&ws).await;
    fx.select(env_id).await;
    let e = &fx.engine;
    let missing = |given: Variables| async move {
        let ctx = SendContext {
            prompt_answers: given,
            ..SendContext::default()
        };
        e.missing_prompts(id, &ctx).await.unwrap().len()
    };

    // Not remembered: the next send asks again.
    let once = e
        .prompt_answers(answers(&[("code", "1")]), false)
        .await
        .unwrap();
    assert_eq!(once, answers(&[("code", "1")]));
    let next = e.prompt_answers(Variables::new(), false).await.unwrap();
    assert_eq!(missing(next).await, 1);

    // Remembered: the next send has it, an answer given then still wins.
    e.prompt_answers(answers(&[("code", "42")]), true)
        .await
        .unwrap();
    let next = e.prompt_answers(Variables::new(), false).await.unwrap();
    assert_eq!(next, answers(&[("code", "42")]));
    assert_eq!(missing(next).await, 0);
    let given = e
        .prompt_answers(answers(&[("code", "7")]), false)
        .await
        .unwrap();
    assert_eq!(given, answers(&[("code", "7")]));
    let next = e.prompt_answers(Variables::new(), false).await.unwrap();
    assert_eq!(
        next,
        answers(&[("code", "42")]),
        "a one-off answer keeps the memory"
    );

    // Another workspace of the app does not see it.
    let other = Fx::open(&workspace(vec![])).await;
    let shared_engine = Engine::with_shared(e.shared().clone());
    shared_engine.open_workspace(other.root()).await.unwrap();
    assert!(
        shared_engine
            .prompt_answers(Variables::new(), false)
            .await
            .unwrap()
            .is_empty()
    );
}

// ------------------------------------------------------------- decompress

fn gzip(text: &str) -> Vec<u8> {
    let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    enc.write_all(text.as_bytes()).unwrap();
    enc.finish().unwrap()
}

#[tokio::test]
async fn decompress_off_asks_for_no_coding_and_keeps_the_body_as_received() {
    let packed = gzip("hello gzip");
    let body = packed.clone();
    let server = serve(move |_| Reply::new(200, body.clone()).header("Content-Encoding", "gzip"));
    let (fx, id) = one_request(&server.base).await;

    let (response, _, warnings) = fx.ok(id).await;
    assert!(server.last().header("accept-encoding").is_some());
    assert_eq!(body_bytes(&response), b"hello gzip");
    assert!(!codes(&warnings).contains(&"response.not_decompressed".to_owned()));

    set_user(&fx.engine, |u| u.http.decompress = false);
    let (response, _, warnings) = fx.ok(id).await;
    assert_eq!(server.last().header("accept-encoding"), None);
    assert_eq!(body_bytes(&response), packed);
    let warning = warnings
        .iter()
        .find(|w| w.code == "response.not_decompressed")
        .expect("a warning says the body is still compressed");
    assert_eq!(
        warning.args.get("encoding").map(String::as_str),
        Some("gzip")
    );
}

// ------------------------------------------------------------- file changes

/// Rewrites the one request file of `fx` with `url`, as another program would.
fn write_url_on_disk(fx: &Fx, url: &str) {
    let path = find_file(fx.root(), ".req.yaml");
    let mut r: Request = from_yaml(&fs::read_to_string(&path).unwrap()).unwrap();
    r.url = url.into();
    fs::write(&path, to_yaml(&r).unwrap()).unwrap();
}

fn url_on_disk(root: &Path) -> String {
    let path = find_file(root, ".req.yaml");
    from_yaml::<Request>(&fs::read_to_string(path).unwrap())
        .unwrap()
        .url
}

async fn edit_url(fx: &Fx, id: Id, url: &str) {
    fx.engine
        .edit_request(id, RequestEdit::Url(url.into()))
        .await
        .unwrap();
}

#[tokio::test]
async fn ask_marks_an_edited_request_in_conflict_and_writes_nothing() {
    let (fx, id) = one_request("http://saved.test/").await;
    edit_url(&fx, id, "http://mine.test/").await;
    write_url_on_disk(&fx, "http://theirs.test/");
    let back = fx.engine.save_request(id).await.unwrap();
    assert_eq!(back.conflict, Some(ConflictKind::ChangedOnDisk));
    assert_eq!(back.request.url, "http://mine.test/");
    assert_eq!(url_on_disk(fx.root()), "http://theirs.test/");
}

#[tokio::test]
async fn keep_mine_writes_the_edits_over_the_change_without_asking() {
    let (fx, id) = one_request("http://saved.test/").await;
    set_user(&fx.engine, |u| u.file_change = FileChangePolicy::KeepMine);
    edit_url(&fx, id, "http://mine.test/").await;
    write_url_on_disk(&fx, "http://theirs.test/");
    let back = fx.engine.save_request(id).await.unwrap();
    assert_eq!(back.conflict, None);
    assert!(!back.dirty);
    assert_eq!(url_on_disk(fx.root()), "http://mine.test/");
}

#[tokio::test]
async fn reload_if_clean_drops_a_draft_without_edits_but_not_real_edits() {
    let (fx, id) = one_request("http://saved.test/").await;
    set_user(&fx.engine, |u| {
        u.file_change = FileChangePolicy::ReloadIfClean
    });
    // Edited and edited back: nothing to keep.
    edit_url(&fx, id, "http://mine.test/").await;
    edit_url(&fx, id, "http://saved.test/").await;
    write_url_on_disk(&fx, "http://theirs.test/");
    let back = fx.engine.save_request(id).await.unwrap();
    assert_eq!(back.conflict, None);
    assert!(!back.dirty);
    assert_eq!(back.request.url, "http://theirs.test/");
    assert_eq!(
        fx.engine.request(id).await.unwrap().request.url,
        "http://theirs.test/"
    );
    assert_eq!(url_on_disk(fx.root()), "http://theirs.test/");

    // A real edit still asks.
    edit_url(&fx, id, "http://mine.test/").await;
    write_url_on_disk(&fx, "http://again.test/");
    let back = fx.engine.save_request(id).await.unwrap();
    assert_eq!(back.conflict, Some(ConflictKind::ChangedOnDisk));
    assert_eq!(url_on_disk(fx.root()), "http://again.test/");
}

#[tokio::test]
async fn the_workspace_choice_wins_over_the_user_setting_and_is_stored_locally() {
    let data = tempfile::tempdir().unwrap();
    let parent = tempfile::tempdir().unwrap();
    let root = parent.path().join("shop");
    let r = request("A", "GET", "http://saved.test/");
    let id = r.id;
    save_workspace(
        &root,
        &workspace(vec![collection("Users", vec![Item::Request(r)])]),
    );
    let shared = EngineShared::new(SharedOptions {
        settings_path: Some(data.path().join("settings.json")),
        data_dir: Some(data.path().to_path_buf()),
        ..SharedOptions::new(sendrook_test_support::memory_stores())
    })
    .unwrap();
    let registry = WorkspaceRegistry::new(shared);
    let (engine, _) = registry.open(&root).await.unwrap();
    set_user(&engine, |u| u.file_change = FileChangePolicy::KeepMine);

    let info = registry
        .set_file_change(&root, Some(FileChangePolicy::Ask))
        .await
        .unwrap();
    assert_eq!(info.file_change, Some(FileChangePolicy::Ask));
    let local = fs::read_to_string(root.join(".sendrook/local.yaml")).unwrap();
    assert!(local.contains("file_change: ask"), "{local}");
    assert!(
        !fs::read_to_string(root.join("sendrook.yaml"))
            .unwrap()
            .contains("file_change")
    );

    engine
        .edit_request(id, RequestEdit::Url("http://mine.test/".into()))
        .await
        .unwrap();
    let path = find_file(&root, ".req.yaml");
    let mut on_disk: Request = from_yaml(&fs::read_to_string(&path).unwrap()).unwrap();
    on_disk.url = "http://theirs.test/".into();
    fs::write(&path, to_yaml(&on_disk).unwrap()).unwrap();
    let back = engine.save_request(id).await.unwrap();
    assert_eq!(back.conflict, Some(ConflictKind::ChangedOnDisk), "ask wins");

    // Cleared: the user's keep_mine applies again.
    let info = registry.set_file_change(&root, None).await.unwrap();
    assert_eq!(info.file_change, None);
    let local = fs::read_to_string(root.join(".sendrook/local.yaml")).unwrap();
    assert!(!local.contains("file_change"), "{local}");
    on_disk.url = "http://later.test/".into();
    fs::write(&path, to_yaml(&on_disk).unwrap()).unwrap();
    let back = engine.save_request(id).await.unwrap();
    assert_eq!(back.conflict, None);
    assert_eq!(url_on_disk(&root), "http://mine.test/");
}

#[tokio::test]
async fn reload_off_keeps_loaded_requests_still_adds_new_files_and_is_stored_locally() {
    let data = tempfile::tempdir().unwrap();
    let parent = tempfile::tempdir().unwrap();
    let root = parent.path().join("shop");
    let r = request("A", "GET", "http://saved.test/");
    let id = r.id;
    save_workspace(
        &root,
        &workspace(vec![collection("Users", vec![Item::Request(r)])]),
    );
    let shared = EngineShared::new(SharedOptions {
        settings_path: Some(data.path().join("settings.json")),
        data_dir: Some(data.path().to_path_buf()),
        ..SharedOptions::new(sendrook_test_support::memory_stores())
    })
    .unwrap();
    let registry = WorkspaceRegistry::new(shared);
    let (engine, _) = registry.open(&root).await.unwrap();
    let path = find_file(&root, ".req.yaml");
    let read = |p: &Path| from_yaml::<Request>(&fs::read_to_string(p).unwrap()).unwrap();

    let info = registry.set_reload(&root, false).await.unwrap();
    assert!(!info.reload_on_change);
    let local = fs::read_to_string(root.join(".sendrook/local.yaml")).unwrap();
    assert!(local.contains("reload_on_change: false"), "{local}");

    // Off: the edited request is not reloaded nor put in conflict; a new file still appears.
    engine
        .edit_request(id, RequestEdit::Url("http://mine.test/".into()))
        .await
        .unwrap();
    let mut on_disk = read(&path);
    on_disk.url = "http://theirs.test/".into();
    fs::write(&path, to_yaml(&on_disk).unwrap()).unwrap();
    let added = Request {
        id: Id::new(),
        name: "B".into(),
        ..on_disk.clone()
    };
    fs::write(path.with_file_name("b.req.yaml"), to_yaml(&added).unwrap()).unwrap();
    let back = engine.save_request(id).await.unwrap();
    assert_eq!(back.conflict, None);
    assert_eq!(read(&path).url, "http://mine.test/");
    assert_eq!(engine.request(added.id).await.unwrap().request.name, "B");

    // On again (the default, so `local.yaml` drops the key): the disk change raises a conflict.
    let info = registry.set_reload(&root, true).await.unwrap();
    assert!(info.reload_on_change);
    let local = fs::read_to_string(root.join(".sendrook/local.yaml")).unwrap();
    assert!(!local.contains("reload_on_change"), "{local}");
    engine
        .edit_request(id, RequestEdit::Url("http://mine-again.test/".into()))
        .await
        .unwrap();
    on_disk.url = "http://later.test/".into();
    fs::write(&path, to_yaml(&on_disk).unwrap()).unwrap();
    let back = engine.save_request(id).await.unwrap();
    assert_eq!(back.conflict, Some(ConflictKind::ChangedOnDisk));
    assert_eq!(read(&path).url, "http://later.test/");
}

#[tokio::test]
async fn reload_off_never_writes_back_a_request_the_session_did_not_change() {
    let data = tempfile::tempdir().unwrap();
    let parent = tempfile::tempdir().unwrap();
    let root = parent.path().join("shop");
    let (a, b) = (
        request("Alpha", "GET", "http://alpha.test/"),
        request("Beta", "GET", "http://beta.test/"),
    );
    let (a_id, b_id) = (a.id, b.id);
    save_workspace(
        &root,
        &workspace(vec![collection(
            "Users",
            vec![Item::Request(a), Item::Request(b)],
        )]),
    );
    let shared = EngineShared::new(SharedOptions {
        settings_path: Some(data.path().join("settings.json")),
        data_dir: Some(data.path().to_path_buf()),
        ..SharedOptions::new(sendrook_test_support::memory_stores())
    })
    .unwrap();
    let registry = WorkspaceRegistry::new(shared);
    let (engine, _) = registry.open(&root).await.unwrap();
    registry.set_reload(&root, false).await.unwrap();
    let a_path = find_file(&root, "alpha.req.yaml");
    let read = |p: &Path| from_yaml::<Request>(&fs::read_to_string(p).unwrap()).unwrap();

    // Alpha changes outside the app (a git pull, say), then Beta is saved twice.
    let mut theirs = read(&a_path);
    theirs.url = "http://pulled.test/".into();
    fs::write(&a_path, to_yaml(&theirs).unwrap()).unwrap();
    for url in ["http://beta-1.test/", "http://beta-2.test/"] {
        engine
            .edit_request(b_id, RequestEdit::Url(url.into()))
            .await
            .unwrap();
        engine.save_request(b_id).await.unwrap();
    }
    assert_eq!(read(&a_path).url, "http://pulled.test/");
    assert_eq!(
        read(&find_file(&root, "beta.req.yaml")).url,
        "http://beta-2.test/"
    );
    // The app still shows Alpha as loaded: reloading is off.
    let shown = engine.request(a_id).await.unwrap().request;
    assert_eq!(shown.url, "http://alpha.test/");

    // Saving Alpha itself is the user's choice: their version is written.
    engine
        .edit_request(a_id, RequestEdit::Url("http://mine.test/".into()))
        .await
        .unwrap();
    engine.save_request(a_id).await.unwrap();
    assert_eq!(read(&a_path).url, "http://mine.test/");
}
