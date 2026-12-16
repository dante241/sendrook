//! Workspace mutations through the engine: every change is written to disk at
//! once and touches only the files it must; deletes are restorable; drafts stay
//! in memory until saved and keep unknown keys.
#![allow(clippy::disallowed_methods)]

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use sendrook_engine::{Engine, EngineError};
use sendrook_model::{
    Id, KeyValue, NewItem, NodeKind, ParentRef, Request, RequestEdit, RequestSettings,
    SettingsTarget, TreeNode, WorkspaceTemplate, WorkspaceTree, from_yaml,
};

#[path = "ops/undo_ids.rs"]
mod undo_ids;

// ---------- helpers ----------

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

/// Relative paths whose bytes differ (or that exist on one side only).
fn changed(
    before: &BTreeMap<PathBuf, Vec<u8>>,
    after: &BTreeMap<PathBuf, Vec<u8>>,
) -> BTreeSet<PathBuf> {
    before
        .keys()
        .chain(after.keys())
        .filter(|p| before.get(*p) != after.get(*p))
        .cloned()
        .collect()
}

fn paths(list: &[&str]) -> BTreeSet<PathBuf> {
    list.iter().map(PathBuf::from).collect()
}

fn yaml(path: &Path) -> serde_json::Value {
    from_yaml(&fs::read_to_string(path).unwrap()).unwrap()
}

fn read_request(path: &Path) -> Request {
    from_yaml(&fs::read_to_string(path).unwrap()).unwrap()
}

/// `order:` of a `_collection.yaml` / `_folder.yaml`.
fn order(path: &Path) -> Vec<String> {
    yaml(path)["order"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s.as_str().unwrap().to_owned())
        .collect()
}

fn count_requests(nodes: &[TreeNode]) -> usize {
    nodes
        .iter()
        .map(|n| usize::from(n.kind == NodeKind::Request) + count_requests(&n.children))
        .sum()
}

fn find_node(nodes: &[TreeNode], id: Id) -> Option<&TreeNode> {
    nodes.iter().find_map(|n| {
        (n.id == id)
            .then_some(n)
            .or_else(|| find_node(&n.children, id))
    })
}

async fn new_request(engine: &Engine, parent: ParentRef, name: &str) -> Id {
    engine
        .create_item(parent, NewItem::Request, name, None)
        .await
        .unwrap()
        .0
}

/// Empty workspace at `root` holding collection "Users" with folder "Auth".
async fn users_auth(engine: &Engine, root: &Path) -> (Id, Id) {
    engine
        .create_workspace(root, "ws", WorkspaceTemplate::Empty)
        .await
        .unwrap();
    let (users, _) = engine
        .create_item(ParentRef::Workspace, NewItem::Collection, "Users", None)
        .await
        .unwrap();
    let (auth, _) = engine
        .create_item(ParentRef::Collection(users), NewItem::Folder, "Auth", None)
        .await
        .unwrap();
    (users, auth)
}

const USERS: &str = "collections/users";
const AUTH: &str = "collections/users/auth";

// ---------- create / rename / duplicate / move ----------

#[tokio::test]
async fn ac_01_a_create_item_writes_request_file_with_returned_id() {
    let dir = tempfile::tempdir().unwrap();
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    let (users, _) = users_auth(&engine, dir.path()).await;

    let (id, tree): (Id, WorkspaceTree) = engine
        .create_item(
            ParentRef::Collection(users),
            NewItem::Request,
            "Login",
            None,
        )
        .await
        .unwrap();

    let file = dir.path().join(USERS).join("login.req.yaml");
    assert!(file.is_file(), "{} exists", file.display());
    let saved = read_request(&file);
    assert_eq!(saved.id, id);
    assert!(find_node(&tree.nodes, id).is_some(), "new request in tree");

    let draft = engine.request(id).await.unwrap();
    assert_eq!(draft.request.method, "GET");
    assert_eq!(draft.request.url, "");
}

#[tokio::test]
async fn ac_01_b_rename_item_renames_file_and_keeps_id() {
    let dir = tempfile::tempdir().unwrap();
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    let (users, _) = users_auth(&engine, dir.path()).await;
    let id = new_request(&engine, ParentRef::Collection(users), "Login").await;

    engine.rename_item(id, "Sign in").await.unwrap();

    let users_dir = dir.path().join(USERS);
    assert!(!users_dir.join("login.req.yaml").exists());
    let renamed = read_request(&users_dir.join("sign-in.req.yaml"));
    assert_eq!(renamed.id, id);
    assert_eq!(renamed.name, "Sign in");
}

#[tokio::test]
async fn ac_01_c_duplicate_item_gets_new_id_and_same_content() {
    let dir = tempfile::tempdir().unwrap();
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    let (users, _) = users_auth(&engine, dir.path()).await;
    let id = new_request(&engine, ParentRef::Collection(users), "Sign in").await;
    engine
        .edit_request(id, RequestEdit::Url("http://127.0.0.1:1/login".into()))
        .await
        .unwrap();
    engine
        .edit_request(
            id,
            RequestEdit::Headers(vec![KeyValue::new("Accept", "application/json")]),
        )
        .await
        .unwrap();
    engine.save_request(id).await.unwrap();

    let (dup, _) = engine.duplicate_item(id, "Sign in copy").await.unwrap();

    let users_dir = dir.path().join(USERS);
    let original = read_request(&users_dir.join("sign-in.req.yaml"));
    let copy = read_request(&users_dir.join("sign-in-copy.req.yaml"));
    assert_eq!(copy.id, dup);
    assert_ne!(dup, id);
    assert_eq!(copy.name, "Sign in copy");
    let rest = Request {
        id: original.id,
        name: original.name.clone(),
        ..copy
    };
    assert_eq!(rest, original, "everything but id and name is copied");
}

/// The AC-01 sequence up to the duplicate: (users, auth, original, dup).
async fn signed_in_and_copy(engine: &Engine, root: &Path) -> (Id, Id, Id, Id) {
    let (users, auth) = users_auth(engine, root).await;
    let id = new_request(engine, ParentRef::Collection(users), "Login").await;
    engine.rename_item(id, "Sign in").await.unwrap();
    let (dup, _) = engine.duplicate_item(id, "Sign in copy").await.unwrap();
    (users, auth, id, dup)
}

#[tokio::test]
async fn ac_01_d_e_move_into_folder_changes_only_item_and_parent_metas() {
    let dir = tempfile::tempdir().unwrap();
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    let (_, auth, id, dup) = signed_in_and_copy(&engine, dir.path()).await;
    let before = files(dir.path());

    engine
        .move_items(&[dup], ParentRef::Folder(auth), 0)
        .await
        .unwrap();

    let moved = dir.path().join(AUTH).join("sign-in-copy.req.yaml");
    assert_eq!(read_request(&moved).id, dup);
    assert!(
        !dir.path()
            .join(USERS)
            .join("sign-in-copy.req.yaml")
            .exists()
    );
    assert_eq!(
        order(&dir.path().join(AUTH).join("_folder.yaml"))[0],
        "sign-in-copy"
    );
    assert_eq!(
        read_request(&dir.path().join(USERS).join("sign-in.req.yaml")).id,
        id
    );

    let after = files(dir.path());
    assert_eq!(
        changed(&before, &after),
        paths(&[
            "collections/users/sign-in-copy.req.yaml",
            "collections/users/auth/sign-in-copy.req.yaml",
            "collections/users/_collection.yaml",
            "collections/users/auth/_folder.yaml",
        ]),
        "only the moved file and the old/new parent metas change"
    );
}

#[tokio::test]
async fn ac_01_f_move_folder_into_its_descendant_is_invalid_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    let (_, auth) = users_auth(&engine, dir.path()).await;
    let (inner, _) = engine
        .create_item(ParentRef::Folder(auth), NewItem::Folder, "Inner", None)
        .await
        .unwrap();
    let before = files(dir.path());

    let err: EngineError = engine
        .move_items(&[auth], ParentRef::Folder(inner), 0)
        .await
        .unwrap_err();

    assert_eq!(err.code(), "engine.invalid_move");
    assert_eq!(files(dir.path()), before, "no file changed");
}

#[tokio::test]
async fn ac_01_g_move_request_under_workspace_is_invalid() {
    let dir = tempfile::tempdir().unwrap();
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    let (users, _) = users_auth(&engine, dir.path()).await;
    let id = new_request(&engine, ParentRef::Collection(users), "Login").await;
    let before = files(dir.path());

    let err = engine
        .move_items(&[id], ParentRef::Workspace, 0)
        .await
        .unwrap_err();

    assert_eq!(err.code(), "engine.invalid_move");
    assert_eq!(files(dir.path()), before, "no file changed");
}

#[tokio::test]
async fn ac_01_h_reorder_within_folder_changes_only_folder_meta() {
    let dir = tempfile::tempdir().unwrap();
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    let (_, auth) = users_auth(&engine, dir.path()).await;
    new_request(&engine, ParentRef::Folder(auth), "First").await;
    let second = new_request(&engine, ParentRef::Folder(auth), "Second").await;
    let meta = dir.path().join(AUTH).join("_folder.yaml");
    assert_eq!(order(&meta), ["first", "second"]);
    let before = files(dir.path());

    engine
        .move_items(&[second], ParentRef::Folder(auth), 0)
        .await
        .unwrap();

    assert_eq!(order(&meta), ["second", "first"]);
    assert_eq!(
        changed(&before, &files(dir.path())),
        paths(&["collections/users/auth/_folder.yaml"])
    );
}

#[tokio::test]
async fn ac_01_i_move_several_ids_inserts_them_in_order_at_index() {
    let dir = tempfile::tempdir().unwrap();
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    let (users, auth, _, dup) = signed_in_and_copy(&engine, dir.path()).await;
    engine
        .move_items(&[dup], ParentRef::Folder(auth), 0)
        .await
        .unwrap();
    let extra = new_request(&engine, ParentRef::Folder(auth), "Extra").await;
    let a = new_request(&engine, ParentRef::Collection(users), "Alpha").await;
    let b = new_request(&engine, ParentRef::Collection(users), "Beta").await;

    let tree = engine
        .move_items(&[a, b], ParentRef::Folder(auth), 1)
        .await
        .unwrap();

    let auth_dir = dir.path().join(AUTH);
    assert_eq!(
        order(&auth_dir.join("_folder.yaml")),
        ["sign-in-copy", "alpha", "beta", "extra"]
    );
    assert_eq!(read_request(&auth_dir.join("alpha.req.yaml")).id, a);
    assert_eq!(read_request(&auth_dir.join("beta.req.yaml")).id, b);
    let auth_node = find_node(&tree.nodes, auth).unwrap();
    let ids: Vec<Id> = auth_node.children.iter().map(|n| n.id).collect();
    assert_eq!(ids, [dup, a, b, extra]);
}

// ---------- delete / restore ----------

#[tokio::test]
async fn ac_02_a_b_delete_then_restore_brings_back_ids_files_and_order() {
    let dir = tempfile::tempdir().unwrap();
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    let (users, auth) = users_auth(&engine, dir.path()).await;
    let a = new_request(&engine, ParentRef::Collection(users), "A").await;
    let keep = new_request(&engine, ParentRef::Collection(users), "Keep").await;
    let b = new_request(&engine, ParentRef::Collection(users), "B").await;
    let c = new_request(&engine, ParentRef::Folder(auth), "C").await;
    let tree_before = engine.tree().await.unwrap();
    let files_before = files(dir.path());
    let file_of = |id: Id| engine.item_file(id).unwrap();
    let (fa, fb, fc) = (file_of(a), file_of(b), file_of(c));
    let users_meta = dir.path().join(USERS).join("_collection.yaml");
    let auth_meta = dir.path().join(AUTH).join("_folder.yaml");
    let (users_order, auth_order) = (order(&users_meta), order(&auth_meta));

    let receipt = engine.delete_items(&[a, b, c]).await.unwrap();

    for f in [&fa, &fb, &fc] {
        assert!(!f.exists(), "{} deleted", f.display());
    }
    for id in [a, b, c] {
        assert!(find_node(&receipt.tree.nodes, id).is_none());
    }
    assert!(find_node(&receipt.tree.nodes, keep).is_some());

    let tree = engine.restore_deleted(receipt.undo).await.unwrap();

    assert_eq!(tree, tree_before, "tree as before the delete");
    for (id, f) in [(a, &fa), (b, &fb), (c, &fc)] {
        assert_eq!(read_request(f).id, id, "{} restored", f.display());
    }
    assert_eq!(order(&users_meta), users_order);
    assert_eq!(order(&auth_meta), auth_order);
    assert_eq!(files(dir.path()), files_before);
}

#[tokio::test]
async fn ac_02_d_restore_after_21_later_deletes_is_expired() {
    let dir = tempfile::tempdir().unwrap();
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    let (users, _) = users_auth(&engine, dir.path()).await;
    let mut ids = vec![];
    for n in 0..22 {
        ids.push(new_request(&engine, ParentRef::Collection(users), &format!("R {n}")).await);
    }

    let first = engine.delete_items(&ids[..1]).await.unwrap().undo;
    for id in &ids[1..] {
        engine.delete_items(&[*id]).await.unwrap();
    }

    let err = engine.restore_deleted(first).await.unwrap_err();
    assert_eq!(err.code(), "engine.undo_expired");
}

#[tokio::test]
async fn ac_02_e_restore_after_opening_another_workspace_is_expired() {
    let (one, two) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    engine
        .create_workspace(two.path(), "two", WorkspaceTemplate::Empty)
        .await
        .unwrap();
    let (users, _) = users_auth(&engine, one.path()).await;
    let id = new_request(&engine, ParentRef::Collection(users), "Gone").await;
    let undo = engine.delete_items(&[id]).await.unwrap().undo;

    engine.open_workspace(two.path()).await.unwrap();

    let err = engine.restore_deleted(undo).await.unwrap_err();
    assert_eq!(err.code(), "engine.undo_expired");
}

// ---------- templates / opening ----------

#[tokio::test]
async fn ac_16_a_demo_template_has_requests_and_empty_has_no_collection() {
    let (demo, empty) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();

    let snapshot = engine
        .create_workspace(demo.path(), "Demo", WorkspaceTemplate::Demo)
        .await
        .unwrap();
    // As New Workspace previews it: Demo (12 requests) and Auth (4), the Development environment.
    let shape = |nodes: &[TreeNode]| -> Vec<(String, usize)> {
        nodes
            .iter()
            .map(|c| (c.name.clone(), count_requests(&c.children)))
            .collect()
    };
    let want = vec![("Demo".to_owned(), 12), ("Auth".to_owned(), 4)];
    assert_eq!(shape(&snapshot.tree.nodes), want);
    let reopened = engine.open_workspace(demo.path()).await.unwrap();
    assert_eq!(shape(&reopened.tree.nodes), want, "demo is on disk");
    let on_disk = files(demo.path());
    for dir in ["collections/demo/", "collections/auth/"] {
        assert!(
            on_disk.keys().any(|p| p.starts_with(dir)),
            "{dir} on disk: {on_disk:?}"
        );
    }
    let env =
        String::from_utf8(on_disk[Path::new("environments/development.env.yaml")].clone()).unwrap();
    assert!(
        env.contains("name: Development") && env.contains("https://httpbin.org"),
        "{env}"
    );

    let snapshot = engine
        .create_workspace(empty.path(), "Empty", WorkspaceTemplate::Empty)
        .await
        .unwrap();
    assert!(snapshot.tree.nodes.is_empty());
}

#[test]
fn new_workspace_dir_is_the_trimmed_name_inside_the_parent() {
    let parent = Path::new("/p");
    assert_eq!(
        sendrook_engine::new_workspace_dir(parent, "  orders-api ").unwrap(),
        PathBuf::from("/p/orders-api")
    );
    for bad in ["", "   ", ".", "..", "a/b", "a\\b"] {
        let err = sendrook_engine::new_workspace_dir(parent, bad).unwrap_err();
        assert_eq!(err.code(), "workspace.invalid_name", "{bad:?}");
    }
}

/// The lines of `.gitignore` in `dir`.
fn gitignore(dir: &Path) -> Vec<String> {
    fs::read_to_string(dir.join(".gitignore"))
        .unwrap()
        .lines()
        .map(str::to_owned)
        .collect()
}

#[tokio::test]
async fn gitignore_on_adds_the_general_entries_off_keeps_only_the_secret_ones() {
    let (on, off) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    let options = |gitignore| sendrook_engine::CreateOptions {
        git: false,
        gitignore,
    };
    engine
        .create_workspace_with(on.path(), "On", WorkspaceTemplate::Empty, options(true))
        .await
        .unwrap();
    assert_eq!(
        gitignore(on.path()),
        [
            ".sendrook/",
            ".env",
            ".env.local",
            ".DS_Store",
            "Thumbs.db",
            "*.log"
        ]
    );
    engine
        .create_workspace_with(off.path(), "Off", WorkspaceTemplate::Empty, options(false))
        .await
        .unwrap();
    assert_eq!(
        gitignore(off.path()),
        [".sendrook/", ".env"],
        "secrets stay out of Git either way"
    );
    assert!(
        !off.path().join(".git").exists(),
        "no repository unless asked"
    );
}

/// `git <args>` in `dir`: its stdout when it succeeds.
fn git(dir: &Path, args: &[&str]) -> Option<String> {
    let out = std::process::Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

#[tokio::test]
async fn git_on_makes_a_repository_with_the_workspace_files_committed() {
    assert!(
        sendrook_engine::git_available(),
        "this test needs the git command line (git --version failed)"
    );
    let dir = tempfile::tempdir().unwrap();
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    let options = sendrook_engine::CreateOptions {
        git: true,
        gitignore: true,
    };
    let snapshot = engine
        .create_workspace_with(dir.path(), "Orders", WorkspaceTemplate::Demo, options)
        .await
        .unwrap();
    assert!(dir.path().join(".git").is_dir(), "git init ran");
    let tracked = git(dir.path(), &["ls-files"]).unwrap();
    for file in [
        "sendrook.yaml",
        ".gitignore",
        "environments/development.env.yaml",
    ] {
        assert!(
            tracked.lines().any(|l| l == file),
            "{file} added: {tracked}"
        );
    }
    assert!(
        !tracked.contains(".sendrook/"),
        "local state stays out: {tracked}"
    );
    // The first commit needs a Git identity; without one the commit step is the warning.
    match git(dir.path(), &["log", "-1", "--format=%s"]) {
        Some(subject) => {
            assert_eq!(subject, "Create workspace Orders");
            assert!(snapshot.warnings.is_empty(), "{:?}", snapshot.warnings);
        }
        None => {
            let w = snapshot
                .warnings
                .iter()
                .find(|w| w.code == "workspace.git_failed")
                .expect("a git warning");
            assert_eq!(w.args.get("step").map(String::as_str), Some("commit"));
        }
    }
}

#[tokio::test]
async fn git_on_leaves_a_folder_that_already_held_files_without_a_repository() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("notes.txt"), "the user's own file").unwrap();
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    let options = sendrook_engine::CreateOptions {
        git: true,
        gitignore: true,
    };
    let snapshot = engine
        .create_workspace_with(dir.path(), "Orders", WorkspaceTemplate::Empty, options)
        .await
        .unwrap();
    let codes: Vec<&str> = snapshot.warnings.iter().map(|w| w.code.as_str()).collect();
    assert_eq!(codes, ["workspace.git_not_empty"]);
    assert!(!dir.path().join(".git").exists());
    assert!(
        dir.path().join("sendrook.yaml").is_file(),
        "the workspace is still made"
    );
}

#[tokio::test]
async fn ac_16_d_opening_a_non_workspace_directory_is_not_found() {
    let dir = tempfile::tempdir().unwrap();
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();

    let err = engine.open_workspace(dir.path()).await.unwrap_err();

    assert_eq!(err.code(), "workspace.not_found");
}

#[tokio::test]
async fn ac_16_e_newer_format_opens_read_only_and_refuses_mutations() {
    let dir = tempfile::tempdir().unwrap();
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    let (users, auth) = users_auth(&engine, dir.path()).await;
    let id = new_request(&engine, ParentRef::Collection(users), "Login").await;
    let manifest = dir.path().join("sendrook.yaml");
    let text = fs::read_to_string(&manifest).unwrap();
    assert!(text.contains("format_version: 1"));
    fs::write(
        &manifest,
        text.replace(
            "format_version: 1",
            &format!(
                "format_version: {}",
                sendrook_model::CURRENT_FORMAT_VERSION + 1
            ),
        ),
    )
    .unwrap();

    let snapshot = engine.open_workspace(dir.path()).await.unwrap();
    assert!(snapshot.tree.read_only, "read-only banner");
    let before = files(dir.path());

    let read_only = |r: Result<(), EngineError>, what: &str| {
        assert_eq!(r.unwrap_err().code(), "workspace.read_only", "{what}");
    };
    read_only(
        engine
            .create_item(ParentRef::Collection(users), NewItem::Request, "New", None)
            .await
            .map(drop),
        "create_item",
    );
    read_only(
        engine.rename_item(id, "Other").await.map(drop),
        "rename_item",
    );
    read_only(
        engine.duplicate_item(id, "Copy").await.map(drop),
        "duplicate_item",
    );
    read_only(
        engine
            .move_items(&[id], ParentRef::Folder(auth), 0)
            .await
            .map(drop),
        "move_items",
    );
    read_only(engine.delete_items(&[id]).await.map(drop), "delete_items");
    read_only(
        engine
            .set_settings(
                SettingsTarget::Item(id),
                RequestSettings {
                    timeout_ms: Some(1),
                    ..RequestSettings::default()
                },
            )
            .await
            .map(drop),
        "set_settings",
    );
    let _ = engine
        .edit_request(id, RequestEdit::Url("http://127.0.0.1:1/x".into()))
        .await;
    read_only(engine.save_request(id).await.map(drop), "save_request");

    assert_eq!(files(dir.path()), before, "no file changed");
}

// ---------- drafts ----------

#[tokio::test]
async fn ac_25_a_unknown_keys_survive_edit_through_json_and_save() {
    let dir = tempfile::tempdir().unwrap();
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    let (users, _) = users_auth(&engine, dir.path()).await;
    let id = new_request(&engine, ParentRef::Collection(users), "Echo").await;
    let file = engine.item_file(id).unwrap();
    fs::write(
        &file,
        format!(
            "id: {id}\n\
             name: Echo\n\
             method: POST\n\
             url: http://127.0.0.1:1/echo\n\
             headers:\n\
             - key: Accept\n  value: text/plain\n  x-custom: 1\n\
             body:\n  type: raw\n  lang: json\n  text: '{{}}'\n  x-custom: 1\n"
        ),
    )
    .unwrap();
    engine.open_workspace(dir.path()).await.unwrap();

    let draft = engine.request(id).await.unwrap();
    // The UI sends the rows back as JSON.
    let mut rows: Vec<KeyValue> =
        serde_json::from_value(serde_json::to_value(&draft.request.headers).unwrap()).unwrap();
    rows[0].value = "application/json".into();
    engine
        .edit_request(id, RequestEdit::Headers(rows))
        .await
        .unwrap();
    engine.save_request(id).await.unwrap();

    let saved = yaml(&file);
    assert_eq!(saved["headers"][0]["value"], "application/json");
    assert_eq!(saved["headers"][0]["x-custom"], serde_json::json!(1));
    assert_eq!(saved["body"]["x-custom"], serde_json::json!(1));
}

#[tokio::test]
async fn ac_25_b_save_request_writes_only_that_request() {
    let dir = tempfile::tempdir().unwrap();
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    let (users, _) = users_auth(&engine, dir.path()).await;
    let a = new_request(&engine, ParentRef::Collection(users), "A").await;
    let b = new_request(&engine, ParentRef::Collection(users), "B").await;
    for id in [a, b] {
        engine
            .edit_request(id, RequestEdit::Url("http://127.0.0.1:1/edited".into()))
            .await
            .unwrap();
    }
    let file_a = dir.path().join(USERS).join("a.req.yaml");
    let before = files(dir.path());

    let saved = engine.save_request(a).await.unwrap();

    assert!(!saved.dirty);
    assert_eq!(
        changed(&before, &files(dir.path())),
        paths(&["collections/users/a.req.yaml"]),
        "only the saved request's file changes"
    );
    assert_eq!(read_request(&file_a).url, "http://127.0.0.1:1/edited");
    assert_eq!(engine.dirty_requests().await, [b]);
    assert!(engine.request(b).await.unwrap().dirty);
}

// ---------- file size ----------

#[tokio::test]
async fn file_size_of_a_body_file_resolves_like_a_send() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("ws");
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    engine
        .create_workspace(&root, "ws", WorkspaceTemplate::Empty)
        .await
        .unwrap();
    fs::create_dir_all(root.join("data")).unwrap();
    fs::write(root.join("data/a.bin"), vec![0u8; 1229]).unwrap();
    fs::write(tmp.path().join("s.bin"), b"secret").unwrap();

    let size = engine.file_size(Path::new("data/a.bin")).await.unwrap();
    assert_eq!(size, 1229);

    let outside = engine.file_size(Path::new("../s.bin")).await.unwrap_err();
    assert_eq!(outside.code(), "workspace.path_outside");

    engine
        .set_user_settings_checked(
            sendrook_model::UserSettings {
                allow_outside_workspace: true,
                ..Default::default()
            },
            engine.user_settings_snapshot().revision,
        )
        .unwrap();
    assert_eq!(engine.file_size(Path::new("../s.bin")).await.unwrap(), 6);
    assert!(engine.file_size(Path::new("data/none.bin")).await.is_err());
}

#[tokio::test]
async fn an_item_operation_keeps_a_change_made_outside_the_app_not_reloaded_yet() {
    let dir = tempfile::tempdir().unwrap();
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    let (users, _) = users_auth(&engine, dir.path()).await;
    let a = new_request(&engine, ParentRef::Collection(users), "A").await;
    let b = new_request(&engine, ParentRef::Collection(users), "B").await;
    let file_a = engine.item_file(a).unwrap();
    let mut request = read_request(&file_a);
    request.url = "http://127.0.0.1:1/outside".into();
    fs::write(&file_a, sendrook_model::to_yaml(&request).unwrap()).unwrap();

    // Right away, before the watcher reports the write.
    engine.rename_item(b, "B2").await.unwrap();

    assert_eq!(read_request(&file_a).url, "http://127.0.0.1:1/outside");
    assert_eq!(
        engine.request(a).await.unwrap().request.url,
        "http://127.0.0.1:1/outside"
    );
}
