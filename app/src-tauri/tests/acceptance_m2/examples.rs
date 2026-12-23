//! Saved response examples (sidecar YAML + body files beside the request) and
//! typed descriptions on requests, folders and collections, through IPC.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};

use crate::m2::{
    Harness, Reply, Window, Ws, create, files, harness, new_id, ok, on_window, send_url, serve,
    wait_for, workspace,
};

const SENSITIVE: [&str; 6] = [
    "set-cookie",
    "authorization",
    "proxy-authorization",
    "cookie",
    "x-api-key",
    "api-key",
];

fn eleven_mb() -> Vec<u8> {
    (0..11 * 1024 * 1024)
        .map(|i| b'a' + (i % 26) as u8)
        .collect()
}

fn route(path: &str) -> Reply {
    match path {
        "/users" => Reply::json(r#"{"users":[{"id":1,"name":"Ánh"}]}"#)
            .header("X-Dup", "a")
            .header("Set-Cookie", "s=1")
            .header("authorization", "Bearer abc")
            .header("Proxy-Authorization", "Basic xyz")
            .header("COOKIE", "c=2")
            .header("X-API-Key", "k1")
            .header("Api-Key", "k2")
            .header("X-Dup", "b"),
        "/users-v2" => Reply::json(r#"{"users":[]}"#),
        "/large" => Reply::new(200, "application/octet-stream", eleven_mb()),
        _ => Reply::new(404, "text/plain", "nope"),
    }
}

struct Ctx {
    h: Harness,
    ws: Ws,
    base: String,
}

fn ctx() -> Ctx {
    let base = serve(route);
    let h = harness();
    let ws = workspace(&h.main, &format!("{base}/users"));
    Ctx { h, ws, base }
}

impl Ctx {
    fn w(&self) -> &Window {
        &self.h.main
    }

    fn snapshot(&self, path: &str) -> String {
        let view = send_url(
            self.w(),
            &self.ws.request,
            &new_id(),
            &format!("{}{path}", self.base),
        );
        view["snapshot_id"].as_str().unwrap().to_string()
    }

    fn save_args(&self, snapshot: &str, name: &str, keep: bool) -> Value {
        json!({
            "requestId": self.ws.request,
            "source": { "type": "snapshot", "id": snapshot },
            "name": name,
            "keepSensitive": keep
        })
    }

    fn save(&self, name: &str) -> Value {
        let s = self.snapshot("/users");
        ok(self.w(), "example_save", self.save_args(&s, name, false))
    }

    /// Directory and file stem (`list-users`) of request `id`.
    fn request_file(&self, id: &str) -> (PathBuf, String) {
        let path = PathBuf::from(
            ok(self.w(), "item_path", json!({ "id": id }))
                .as_str()
                .unwrap(),
        );
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        (
            path.parent().unwrap().to_path_buf(),
            name.trim_end_matches(".req.yaml").to_string(),
        )
    }

    fn sidecars(&self, id: &str, slug: &str) -> (PathBuf, PathBuf) {
        let (dir, stem) = self.request_file(id);
        (
            dir.join(format!("{stem}.{slug}.example.yaml")),
            dir.join(format!("{stem}.{slug}.example.body")),
        )
    }

    fn list(&self, request: &str) -> Vec<Value> {
        ok(self.w(), "example_list", json!({ "requestId": request }))
            .as_array()
            .unwrap()
            .clone()
    }

    fn reopen(&self) -> Value {
        ok(
            self.w(),
            "workspace_open",
            json!({ "path": self.ws.dir.path() }),
        )
    }

    fn manifest(&self) -> String {
        fs::read_to_string(self.ws.file("sendrook.yaml")).unwrap()
    }
}

fn summary_id(saved: &Value) -> String {
    saved["summary"]["id"].as_str().unwrap().to_string()
}

fn warning_codes(opened: &Value) -> Vec<(String, Value)> {
    opened["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| (w["code"].as_str().unwrap().to_string(), w["args"].clone()))
        .collect()
}

#[test]
fn a_saved_example_can_be_the_baseline_of_a_diff() {
    let c = ctx();
    let example = summary_id(&c.save("Success"));
    let current = c.snapshot("/users-v2");
    let view = ok(
        c.w(),
        "response_diff",
        json!({
            "job": new_id(),
            "current": { "type": "snapshot", "id": current },
            "baseline": { "type": "example", "id": example }
        }),
    );
    let doc = view["id"].as_str().unwrap();
    let page = ok(
        c.w(),
        "response_diff_page",
        json!({ "document": doc, "start": 0, "count": 1000 }),
    );
    let rows: Vec<(String, String)> = page["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r["kind"].as_str().unwrap().to_string(),
                r["text"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    assert_eq!(
        rows,
        vec![
            (
                "delete".to_string(),
                r#"{"users":[{"id":1,"name":"Ánh"}]}"#.to_string()
            ),
            ("insert".to_string(), r#"{"users":[]}"#.to_string()),
        ]
    );
}

fn rel(root: &Path, p: &Path) -> String {
    // `item_path` returns paths under the engine's canonicalized root (`/private/var/…`
    // on macOS, engine lib.rs canonicalizes the workspace dir), so strip the canonical tempdir.
    p.strip_prefix(dunce::canonicalize(root).unwrap())
        .unwrap()
        .to_string_lossy()
        .replace('\\', "/")
}

// ---------------------------------------------------------------- saving

#[test]
fn saving_an_example_writes_yaml_and_the_exact_body_beside_the_request() {
    let c = ctx();
    c.save("Success");
    let (dir, stem) = c.request_file(&c.ws.request);
    assert_eq!(stem, "list-users");
    assert!(dir.join("list-users.req.yaml").is_file());
    let root = c.ws.dir.path();
    assert!(
        root.join("collections/users/list-users.success.example.yaml")
            .is_file()
    );
    let body = fs::read(root.join("collections/users/list-users.success.example.body")).unwrap();
    assert_eq!(body, r#"{"users":[{"id":1,"name":"Ánh"}]}"#.as_bytes());
}

#[test]
fn example_yaml_records_the_response_and_a_relative_body_path() {
    let c = ctx();
    let saved = c.save("Success");
    let (yaml, _) = c.sidecars(&c.ws.request, "success");
    let text = fs::read_to_string(&yaml).unwrap();
    for needle in [
        format!("id: {}", summary_id(&saved)),
        format!("request_id: {}", c.ws.request),
        "name: Success".to_string(),
        "status: 200".to_string(),
        "reason: OK".to_string(),
        "version:".to_string(),
        "type: file".to_string(),
        "path: collections/users/list-users.success.example.body".to_string(),
    ] {
        assert!(text.contains(&needle), "{needle} missing in:\n{text}");
    }
    let a = text.find("X-Dup").unwrap();
    let b = text[a + 1..]
        .find("X-Dup")
        .map(|i| i + a + 1)
        .expect("duplicate header kept");
    assert!(
        text[a..b].contains('a') && text[b..].contains('b'),
        "header order kept:\n{text}"
    );
    assert!(!text.to_lowercase().contains("base64"));

    // Unrelated workspace writes and a reload leave the example byte-identical.
    let before = fs::read(&yaml).unwrap();
    crate::m2::set_url(c.w(), &c.ws.request, "http://127.0.0.1:9/other");
    ok(c.w(), "request_save", json!({ "id": c.ws.request }));
    c.reopen();
    assert_eq!(fs::read(&yaml).unwrap(), before);
}

#[test]
fn sensitive_response_headers_are_stripped_unless_kept() {
    let c = ctx();
    let saved = c.save("Strip");
    let stripped: BTreeSet<String> = saved["stripped_headers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| h.as_str().unwrap().to_lowercase())
        .collect();
    assert_eq!(stripped, SENSITIVE.iter().map(|s| s.to_string()).collect());
    let text = fs::read_to_string(c.sidecars(&c.ws.request, "strip").0)
        .unwrap()
        .to_lowercase();
    for h in SENSITIVE {
        assert!(
            !text.contains(&format!("{h}:")) && !text.contains(&format!("- {h}")),
            "{h} kept:\n{text}"
        );
    }
    assert!(text.contains("x-dup"));

    let s = c.snapshot("/users");
    let kept = ok(c.w(), "example_save", c.save_args(&s, "Keep", true));
    assert_eq!(kept["stripped_headers"], json!([]));
    let text = fs::read_to_string(c.sidecars(&c.ws.request, "keep").0).unwrap();
    assert!(
        text.contains("Set-Cookie") && text.contains("Bearer abc"),
        "{text}"
    );
}

#[test]
fn first_example_raises_the_format_version_and_plain_edits_do_not() {
    let c = ctx();
    assert!(
        c.manifest().contains("format_version: 1"),
        "{}",
        c.manifest()
    );
    crate::m2::set_url(c.w(), &c.ws.request, "http://127.0.0.1:9/edited");
    ok(c.w(), "request_save", json!({ "id": c.ws.request }));
    assert!(c.manifest().contains("format_version: 1"));

    c.save("Success");
    assert!(
        c.manifest().contains("format_version: 2"),
        "{}",
        c.manifest()
    );
}

#[test]
fn colliding_names_get_a_suffix_and_blank_names_are_refused() {
    let c = ctx();
    c.save("Success");
    c.save("Success");
    let (yaml, body) = c.sidecars(&c.ws.request, "success-2");
    assert!(yaml.is_file() && body.is_file());

    let s = c.snapshot("/users");
    for name in ["", "   "] {
        let e = crate::m2::err(c.w(), "example_save", c.save_args(&s, name, false));
        assert_eq!(e["code"], "example.invalid_name");
    }
}

#[test]
fn read_only_workspaces_refuse_examples() {
    let c = ctx();
    let manifest = c.manifest().replace(
        "format_version: 1",
        &format!(
            "format_version: {}",
            sendrook_model::CURRENT_FORMAT_VERSION + 1
        ),
    );
    fs::write(c.ws.file("sendrook.yaml"), manifest).unwrap();
    let opened = c.reopen();
    assert_eq!(opened["tree"]["read_only"], true);
    let s = c.snapshot("/users");
    let e = crate::m2::err(c.w(), "example_save", c.save_args(&s, "Success", false));
    assert_eq!(e["code"], "workspace.read_only");
}

#[cfg(unix)]
#[test]
fn a_failed_body_write_leaves_no_example_behind() {
    use std::os::unix::fs::PermissionsExt;
    let c = ctx();
    let (yaml, body) = c.sidecars(&c.ws.request, "success");
    let s = c.snapshot("/users");
    // A request directory that takes no new file makes the body write fail (a blocking
    // file at the body path is now treated as an orphan and skipped to the next slug).
    let dir = body.parent().unwrap().to_path_buf();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o555)).unwrap();
    if tempfile::tempfile_in(&dir).is_ok() {
        // Privileged user: permissions cannot make the write fail.
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
        return;
    }
    let saved = crate::m2::invoke(c.w(), "example_save", c.save_args(&s, "Success", false));
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(saved.is_err());
    assert!(!yaml.exists());
    assert!(c.list(&c.ws.request).is_empty());
}

#[test]
fn version_two_workspaces_reopen_with_their_examples_and_newer_ones_are_read_only() {
    let c = ctx();
    let saved = c.save("Success");
    let opened = c.reopen();
    assert_eq!(opened["tree"]["read_only"], false);
    let list = c.list(&c.ws.request);
    assert_eq!(list.len(), 1);
    assert_eq!(list[0]["id"], saved["summary"]["id"]);

    let manifest = c.manifest().replace(
        "format_version: 2",
        &format!(
            "format_version: {}",
            sendrook_model::CURRENT_FORMAT_VERSION + 1
        ),
    );
    fs::write(c.ws.file("sendrook.yaml"), manifest).unwrap();
    let opened = c.reopen();
    assert_eq!(opened["tree"]["read_only"], true);
    assert!(
        warning_codes(&opened)
            .iter()
            .any(|(code, _)| code == "workspace.format_too_new")
    );
}

#[test]
fn spilled_responses_are_saved_in_full() {
    let c = ctx();
    let s = c.snapshot("/large");
    ok(c.w(), "example_save", c.save_args(&s, "Large", false));
    let body = fs::read(c.sidecars(&c.ws.request, "large").1).unwrap();
    assert_eq!(body.len(), 11 * 1024 * 1024);
    assert!(body == eleven_mb());
}

// ---------------------------------------------------------------- lifecycle

#[test]
fn examples_list_by_name_and_rename_moves_their_files() {
    let c = ctx();
    let zeta = c.save("Zeta");
    c.save("Alpha");
    let names: Vec<String> = c
        .list(&c.ws.request)
        .iter()
        .map(|e| e["name"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(names, vec!["Alpha", "Zeta"]);

    let id = summary_id(&zeta);
    let renamed = ok(
        c.w(),
        "example_rename",
        json!({ "id": id, "name": "Created" }),
    );
    assert_eq!(renamed["id"], json!(id));
    let (old_yaml, old_body) = c.sidecars(&c.ws.request, "zeta");
    let (yaml, body) = c.sidecars(&c.ws.request, "created");
    assert!(!old_yaml.exists() && !old_body.exists());
    assert!(yaml.is_file() && body.is_file());
    let text = fs::read_to_string(&yaml).unwrap();
    assert!(
        text.contains(&format!("path: {}", rel(c.ws.dir.path(), &body))),
        "{text}"
    );
}

#[test]
fn renaming_or_moving_a_request_carries_its_examples() {
    let c = ctx();
    c.save("Success");
    ok(
        c.w(),
        "item_rename",
        json!({ "id": c.ws.request, "name": "All users" }),
    );
    let (yaml, body) = c.sidecars(&c.ws.request, "success");
    assert!(yaml.ends_with("all-users.success.example.yaml") && yaml.is_file() && body.is_file());

    let folder = create(
        c.w(),
        json!({ "Collection": c.ws.collection }),
        "Folder",
        "Archive",
    );
    ok(
        c.w(),
        "item_move",
        json!({ "ids": [c.ws.request], "parent": { "Folder": folder }, "index": 0 }),
    );
    let (moved_yaml, moved_body) = c.sidecars(&c.ws.request, "success");
    assert_ne!(moved_yaml.parent(), yaml.parent());
    assert!(moved_yaml.is_file() && moved_body.is_file());
    assert!(!yaml.exists() && !body.exists());
}

#[test]
fn deleting_a_request_removes_its_examples_and_undo_restores_them_byte_for_byte() {
    let c = ctx();
    c.save("Success");
    let before = files(c.ws.dir.path());
    let (yaml, body) = c.sidecars(&c.ws.request, "success");
    let receipt = ok(c.w(), "item_delete", json!({ "ids": [c.ws.request] }));
    assert!(!yaml.exists() && !body.exists());
    ok(c.w(), "item_restore", json!({ "undo": receipt["undo"] }));
    assert_eq!(files(c.ws.dir.path()), before);
}

#[test]
fn duplicating_a_request_copies_its_examples_under_new_ids() {
    let c = ctx();
    let original = c.save("Success");
    let made = ok(
        c.w(),
        "item_duplicate",
        json!({ "id": c.ws.request, "name": "List users copy" }),
    );
    let copy = made[0].as_str().unwrap().to_string();
    let list = c.list(&copy);
    assert_eq!(list.len(), 1);
    assert_ne!(list[0]["id"], original["summary"]["id"]);
    assert_eq!(list[0]["request_id"], json!(copy));
    let (_, src_body) = c.sidecars(&c.ws.request, "success");
    let (_, copy_body) = c.sidecars(&copy, "success");
    assert_ne!(src_body, copy_body);
    assert_eq!(fs::read(copy_body).unwrap(), fs::read(src_body).unwrap());
}

#[test]
fn deleting_an_example_removes_both_files_and_unknown_ids_are_not_found() {
    let c = ctx();
    let saved = c.save("Success");
    let (yaml, body) = c.sidecars(&c.ws.request, "success");
    ok(c.w(), "example_delete", json!({ "id": summary_id(&saved) }));
    assert!(!yaml.exists() && !body.exists());
    let e = crate::m2::err(c.w(), "example_delete", json!({ "id": new_id() }));
    assert_eq!(e["code"], "example.not_found");
}

#[test]
fn orphaned_examples_and_missing_bodies_are_reported_not_deleted() {
    let c = ctx();
    let saved = c.save("Success");
    let (yaml, body) = c.sidecars(&c.ws.request, "success");
    let orphan = yaml.with_file_name("ghost.lost.example.yaml");
    let text = fs::read_to_string(&yaml)
        .unwrap()
        .replace(&c.ws.request, &new_id())
        .replace(&summary_id(&saved), &new_id());
    fs::write(&orphan, text).unwrap();
    fs::remove_file(&body).unwrap();

    let opened = c.reopen();
    let warnings = warning_codes(&opened);
    assert!(
        warnings
            .iter()
            .any(|(code, args)| code == "workspace.example_orphan"
                && args["path"]
                    .as_str()
                    .is_some_and(|p| p.ends_with("ghost.lost.example.yaml"))),
        "{warnings:?}"
    );
    assert!(
        warnings
            .iter()
            .any(|(code, args)| code == "workspace.example_asset_missing"
                && args.get("path").is_some()),
        "{warnings:?}"
    );
    assert!(orphan.is_file(), "orphan left on disk");
    let e = crate::m2::err(
        c.w(),
        "example_open",
        json!({ "viewId": new_id(), "id": summary_id(&saved) }),
    );
    assert_eq!(e["code"], "example.asset_missing");
}

#[test]
fn example_bodies_outside_the_workspace_are_refused() {
    let c = ctx();
    let saved = c.save("Success");
    let (yaml, _) = c.sidecars(&c.ws.request, "success");
    let text = fs::read_to_string(&yaml).unwrap();
    let path_line = text
        .lines()
        .find(|l| l.trim_start().starts_with("path:"))
        .unwrap();
    let indent = &path_line[..path_line.len() - path_line.trim_start().len()];
    fs::write(
        &yaml,
        text.replace(path_line, &format!("{indent}path: ../../etc/passwd")),
    )
    .unwrap();
    c.reopen();
    let e = crate::m2::err(
        c.w(),
        "example_open",
        json!({ "viewId": new_id(), "id": summary_id(&saved) }),
    );
    assert_eq!(e["code"], "workspace.path_outside");
}

#[test]
fn external_example_file_changes_reach_the_watcher_and_the_list() {
    let c = ctx();
    let saved = c.save("Success");
    let changed = on_window(c.w(), "workspace://changed");
    let (yaml, body) = c.sidecars(&c.ws.request, "success");
    let added_id = new_id();
    let added = yaml.with_file_name("list-users.external.example.yaml");
    let text = fs::read_to_string(&yaml)
        .unwrap()
        .replace(&summary_id(&saved), &added_id)
        .replace("name: Success", "name: External");
    fs::write(added.with_extension("body"), fs::read(&body).unwrap()).unwrap();
    fs::write(
        &added,
        text.replace("success.example.body", "external.example.body"),
    )
    .unwrap();

    let has = |name: &str| c.list(&c.ws.request).iter().any(|e| e["name"] == name);
    assert!(wait_for(Duration::from_secs(10), || has("External").then_some(())).is_some());
    assert!(changed.len() > 0, "watcher emitted workspace://changed");

    let text = fs::read_to_string(&added)
        .unwrap()
        .replace("name: External", "name: Edited");
    fs::write(&added, text).unwrap();
    assert!(wait_for(Duration::from_secs(10), || has("Edited").then_some(())).is_some());

    fs::remove_file(&added).unwrap();
    assert!(wait_for(Duration::from_secs(10), || (!has("Edited")).then_some(())).is_some());
}

#[test]
fn unknown_example_fields_survive_a_rename() {
    let c = ctx();
    let saved = c.save("Success");
    let (yaml, _) = c.sidecars(&c.ws.request, "success");
    let text = fs::read_to_string(&yaml).unwrap();
    let text = text.replacen("response:\n", "response:\n  x-inner: keep-inner\n", 1);
    fs::write(&yaml, format!("{text}x-top: keep-top\n")).unwrap();
    c.reopen();
    ok(
        c.w(),
        "example_rename",
        json!({ "id": summary_id(&saved), "name": "Renamed" }),
    );
    let text = fs::read_to_string(c.sidecars(&c.ws.request, "renamed").0).unwrap();
    assert!(
        text.contains("x-top: keep-top") && text.contains("x-inner: keep-inner"),
        "{text}"
    );
}

#[test]
fn opening_an_example_installs_a_view_owned_by_the_opening_window() {
    let c = ctx();
    let saved = c.save("Success");
    let id = summary_id(&saved);
    let view_id = new_id();
    let view = ok(
        c.w(),
        "example_open",
        json!({ "viewId": view_id, "id": id }),
    );
    assert_eq!(
        view["source"],
        json!({ "type": "example", "example_id": id })
    );
    assert!(view["sent"].is_null() && view["timing"].is_null(), "{view}");
    assert_eq!(view["status"], 200);

    let page = ok(
        c.w(),
        "response_text",
        json!({ "tabId": view_id, "mode": "Raw", "start": 0, "count": 10 }),
    );
    assert!(page["lines"][0].as_str().unwrap().contains("Ánh"));

    let other = c.h.open_request_window(c.w(), &c.ws.request);
    let e = crate::m2::err(
        &other,
        "response_text",
        json!({ "tabId": view_id, "mode": "Raw", "start": 0, "count": 10 }),
    );
    assert_eq!(e["code"], "window.tab_not_owned");
    ok(c.w(), "response_close", json!({ "tabId": view_id }));
}

// ---------------------------------------------------------------- descriptions

fn folder_file(c: &Ctx, folder: &str) -> PathBuf {
    PathBuf::from(
        ok(c.w(), "item_path", json!({ "id": folder }))
            .as_str()
            .unwrap(),
    )
}

fn meta_file(path: PathBuf, meta: &str) -> PathBuf {
    if path.is_dir() { path.join(meta) } else { path }
}

#[test]
fn descriptions_are_omitted_when_empty_and_written_as_blocks_byte_stably() {
    let c = ctx();
    let req_path = PathBuf::from(
        ok(c.w(), "item_path", json!({ "id": c.ws.request }))
            .as_str()
            .unwrap(),
    );
    assert!(
        !fs::read_to_string(&req_path)
            .unwrap()
            .contains("description")
    );

    let folder = create(
        c.w(),
        json!({ "Collection": c.ws.collection }),
        "Folder",
        "Auth",
    );
    let folder_yaml = meta_file(folder_file(&c, &folder), "_folder.yaml");
    let coll_yaml = meta_file(folder_file(&c, &c.ws.collection), "_collection.yaml");
    assert!(
        !fs::read_to_string(&folder_yaml)
            .unwrap()
            .contains("description")
    );
    assert!(
        !fs::read_to_string(&coll_yaml)
            .unwrap()
            .contains("description")
    );

    let md = "# T\n\nDòng 2";
    ok(
        c.w(),
        "request_edit",
        json!({ "id": c.ws.request, "edit": { "Description": md } }),
    );
    ok(c.w(), "request_save", json!({ "id": c.ws.request }));
    ok(
        c.w(),
        "item_set_description",
        json!({ "id": folder, "value": md }),
    );
    ok(
        c.w(),
        "item_set_description",
        json!({ "id": c.ws.collection, "value": md }),
    );
    for f in [&req_path, &folder_yaml, &coll_yaml] {
        let text = fs::read_to_string(f).unwrap();
        assert!(text.contains("description: |"), "{}:\n{text}", f.display());
        assert!(text.contains("Dòng 2"));
    }

    let before = files(c.ws.dir.path());
    c.reopen();
    ok(
        c.w(),
        "item_set_description",
        json!({ "id": folder, "value": md }),
    );
    crate::m2::set_url(c.w(), &c.ws.request, &format!("{}/users", c.base));
    ok(c.w(), "request_save", json!({ "id": c.ws.request }));
    assert_eq!(files(c.ws.dir.path()), before);
}

#[test]
fn legacy_description_keys_load_typed_and_are_written_once() {
    let c = ctx();
    let req_path = PathBuf::from(
        ok(c.w(), "item_path", json!({ "id": c.ws.request }))
            .as_str()
            .unwrap(),
    );
    let text = fs::read_to_string(&req_path).unwrap();
    fs::write(
        &req_path,
        format!("{text}description: Old notes\nx-custom: kept\n"),
    )
    .unwrap();
    c.reopen();
    assert_eq!(
        ok(c.w(), "item_description", json!({ "id": c.ws.request }))["description"],
        "Old notes"
    );
    let draft = ok(c.w(), "request_get", json!({ "id": c.ws.request }));
    assert_eq!(draft["request"]["description"], "Old notes");

    crate::m2::set_url(c.w(), &c.ws.request, "http://127.0.0.1:9/changed");
    ok(c.w(), "request_save", json!({ "id": c.ws.request }));
    let text = fs::read_to_string(&req_path).unwrap();
    assert_eq!(text.matches("description:").count(), 1, "{text}");
    assert!(text.contains("x-custom: kept"));
}

#[test]
fn request_descriptions_go_through_the_draft() {
    let c = ctx();
    let req_path = PathBuf::from(
        ok(c.w(), "item_path", json!({ "id": c.ws.request }))
            .as_str()
            .unwrap(),
    );
    let draft = ok(
        c.w(),
        "request_edit",
        json!({ "id": c.ws.request, "edit": { "Description": "x" } }),
    );
    assert_eq!(draft["dirty"], true);
    assert!(
        !fs::read_to_string(&req_path)
            .unwrap()
            .contains("description")
    );
    ok(c.w(), "request_save", json!({ "id": c.ws.request }));
    assert!(
        fs::read_to_string(&req_path)
            .unwrap()
            .contains("description: x")
    );

    ok(
        c.w(),
        "request_edit",
        json!({ "id": c.ws.request, "edit": { "Description": "y" } }),
    );
    let back = ok(c.w(), "request_discard", json!({ "id": c.ws.request }));
    assert_eq!(back["request"]["description"], "x");
}

#[test]
fn container_descriptions_are_written_immediately() {
    let c = ctx();
    let folder = create(
        c.w(),
        json!({ "Collection": c.ws.collection }),
        "Folder",
        "Auth",
    );
    let got = ok(
        c.w(),
        "item_set_description",
        json!({ "id": folder, "value": "Docs" }),
    );
    assert_eq!(got, json!({ "id": folder, "description": "Docs" }));
    let folder_yaml = meta_file(folder_file(&c, &folder), "_folder.yaml");
    assert!(
        fs::read_to_string(&folder_yaml)
            .unwrap()
            .contains("description: Docs")
    );
    assert_eq!(
        ok(c.w(), "item_description", json!({ "id": folder })),
        json!({ "id": folder, "description": "Docs" })
    );

    ok(
        c.w(),
        "item_set_description",
        json!({ "id": c.ws.collection, "value": "Bộ sưu tập người dùng" }),
    );
    let coll_yaml = meta_file(folder_file(&c, &c.ws.collection), "_collection.yaml");
    assert!(
        fs::read_to_string(&coll_yaml)
            .unwrap()
            .contains("Bộ sưu tập người dùng")
    );
    assert_eq!(
        ok(c.w(), "item_description", json!({ "id": c.ws.collection }))["description"],
        "Bộ sưu tập người dùng"
    );
}

#[test]
fn the_last_container_description_write_wins_and_unknown_ids_change_nothing() {
    let c = ctx();
    let folder = create(
        c.w(),
        json!({ "Collection": c.ws.collection }),
        "Folder",
        "Auth",
    );
    ok(
        c.w(),
        "item_set_description",
        json!({ "id": folder, "value": "A" }),
    );
    ok(
        c.w(),
        "item_set_description",
        json!({ "id": folder, "value": "B" }),
    );
    let folder_yaml = meta_file(folder_file(&c, &folder), "_folder.yaml");
    let text = fs::read_to_string(&folder_yaml).unwrap();
    assert!(text.contains("description: B") && !text.contains("description: A"));

    let before = files(c.ws.dir.path());
    let e = crate::m2::err(
        c.w(),
        "item_set_description",
        json!({ "id": new_id(), "value": "C" }),
    );
    assert_eq!(e["code"], "engine.not_found");
    assert_eq!(files(c.ws.dir.path()), before);
}

#[test]
fn external_container_description_edits_reach_the_watcher() {
    let c = ctx();
    let folder = create(
        c.w(),
        json!({ "Collection": c.ws.collection }),
        "Folder",
        "Auth",
    );
    ok(
        c.w(),
        "item_set_description",
        json!({ "id": folder, "value": "Before" }),
    );
    let folder_yaml = meta_file(folder_file(&c, &folder), "_folder.yaml");
    std::thread::sleep(Duration::from_millis(500));
    let changed = on_window(c.w(), "workspace://changed");
    let text = fs::read_to_string(&folder_yaml)
        .unwrap()
        .replace("description: Before", "description: After");
    fs::write(&folder_yaml, text).unwrap();
    assert!(
        !changed.wait(1, Duration::from_secs(10)).is_empty(),
        "watcher saw the description change"
    );
    let seen = wait_for(Duration::from_secs(5), || {
        (ok(c.w(), "item_description", json!({ "id": folder }))["description"] == "After")
            .then_some(())
    });
    assert!(seen.is_some());
}

// ---------------------------------------------------------------- collection docs

#[test]
fn collection_docs_page_by_entry_count_in_tree_order() {
    let c = ctx();
    // The collection itself plus its existing request make 2 entries; add 1,198 more.
    for i in 0..1198 {
        create(
            c.w(),
            json!({ "Collection": c.ws.collection }),
            "Request",
            &format!("R {i:04}"),
        );
    }
    let mut sizes = Vec::new();
    let mut cursor = Value::Null;
    let mut first_kind = Value::Null;
    loop {
        let page = ok(
            c.w(),
            "collection_docs",
            json!({ "id": c.ws.collection, "cursor": cursor, "count": 500 }),
        );
        assert!(serde_json::to_vec(&page).unwrap().len() <= 1024 * 1024);
        assert_eq!(page["collection_id"], json!(c.ws.collection));
        let entries = page["entries"].as_array().unwrap();
        if first_kind.is_null() {
            first_kind = entries[0]["kind"].clone();
            assert_eq!(entries[0]["id"], json!(c.ws.collection));
        }
        sizes.push(entries.len());
        if page["next"].is_null() {
            break;
        }
        cursor = page["next"].clone();
        assert!(sizes.len() < 10, "paging does not end");
    }
    assert_eq!(sizes, vec![500, 500, 200]);
    assert_eq!(first_kind, json!("Collection"));
}
