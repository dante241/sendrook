//! Saved response examples: `*.example.yaml` + `*.example.body` next to their
//! request, format v2 on first example, sidecars follow request rename/move/delete.

use crate::common;

use std::fs;
use std::path::{Path, PathBuf};

use common::{changed, collection, folder_item, req_item, snapshot};
use sendrook_model::{
    Example, ExampleBody, ExampleResponse, Extra, HttpVersion, Id, Item, Request, Workspace,
};
#[cfg(feature = "fault-injection")]
use sendrook_workspace::fail_after_writes;
use sendrook_workspace::{
    BodySource, MANIFEST, Opened, create, example_rel_paths, open, save, write_example_body,
};

const USERS: &str = "collections/users";
const YAML: &str = "collections/users/list-users.success.example.yaml";
const BODY: &str = "collections/users/list-users.success.example.body";
/// Binary bytes, incl. NUL / 0xFF / CRLF, that must land on disk unchanged.
const BYTES: &[u8] = b"{\"marker\":\"BODY-MARKER-7f3a\"}\r\n\x00\xff\xfe binary tail";

fn open_ok(dir: &Path) -> Opened {
    match open(dir) {
        Ok(o) => o,
        Err(e) => panic!("open failed: {e}"),
    }
}

/// "Demo" → collection "Users" → request "List Users" + empty folder "Admin".
fn demo(dir: &Path) -> Opened {
    let mut o = create(dir, "Demo").unwrap();
    o.workspace.collections.push(collection(
        "Users",
        vec![req_item("List Users"), folder_item("Admin", vec![])],
    ));
    save(&o.workspace, dir, &mut o.file_index).unwrap();
    assert!(dir.join(USERS).join("list-users.req.yaml").is_file());
    o
}

fn request_mut(ws: &mut Workspace) -> &mut Request {
    match &mut ws.collections[0].items[0] {
        Item::Request(r) => r,
        Item::Folder(_) => panic!("expected request List Users"),
    }
}

fn request_id(ws: &Workspace) -> Id {
    match &ws.collections[0].items[0] {
        Item::Request(r) => r.id,
        Item::Folder(_) => panic!("expected request List Users"),
    }
}

fn example(request_id: Id, name: &str) -> Example {
    Example {
        id: Id::new(),
        request_id,
        name: name.into(),
        response: ExampleResponse {
            status: 200,
            reason: "OK".into(),
            version: HttpVersion::Http11,
            headers: vec![
                ("Content-Type".into(), "application/json".into()),
                ("X-Dup".into(), "1".into()),
                ("Date".into(), "Mon, 16 Nov 2026 00:00:00 GMT".into()),
                ("x-dup".into(), "2".into()),
            ],
            body: ExampleBody::File {
                path: String::new(),
            },
            extra: Extra::new(),
        },
        extra: Extra::new(),
    }
}

fn slash(p: &Path) -> String {
    p.components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

fn body_path(e: &Example) -> &str {
    match &e.response.body {
        ExampleBody::File { path } => path,
    }
}

/// What the engine does: body first (atomic), then the example YAML via `save`.
fn add_example(dir: &Path, o: &mut Opened, name: &str, body: &[u8]) -> Example {
    let mut ex = example(request_id(&o.workspace), name);
    let (_, body_rel) = example_rel_paths(dir, &o.file_index, &ex).unwrap();
    write_example_body(dir, &body_rel, BodySource::Bytes(body)).unwrap();
    ex.response.body = ExampleBody::File {
        path: slash(&body_rel),
    };
    o.workspace.examples.insert(ex.id, ex.clone());
    save(&o.workspace, dir, &mut o.file_index).unwrap();
    ex
}

fn yaml_value(path: &Path) -> serde_json::Value {
    sendrook_model::from_yaml(&fs::read_to_string(path).unwrap()).unwrap()
}

fn manifest_version(dir: &Path) -> u64 {
    yaml_value(&dir.join(MANIFEST))["format_version"]
        .as_u64()
        .unwrap()
}

fn sidecars(dir: &Path, sub: &str) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(dir.join(sub))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.contains(".example."))
        .collect();
    v.sort();
    v
}

#[test]
fn ac12_a_example_files_sit_next_to_request_and_body_is_exact_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let mut o = demo(dir.path());
    let ex = example(request_id(&o.workspace), "Success");
    assert_eq!(
        example_rel_paths(dir.path(), &o.file_index, &ex),
        Some((PathBuf::from(YAML), PathBuf::from(BODY)))
    );
    add_example(dir.path(), &mut o, "Success", BYTES);
    assert!(dir.path().join(YAML).is_file());
    assert_eq!(fs::read(dir.path().join(BODY)).unwrap(), BYTES);
    assert_eq!(
        sidecars(dir.path(), USERS),
        vec![
            "list-users.success.example.body",
            "list-users.success.example.yaml"
        ]
    );
}

#[test]
fn ac12_a_body_from_file_source_is_copied_byte_for_byte() {
    let dir = tempfile::tempdir().unwrap();
    let src_dir = tempfile::tempdir().unwrap();
    let src = src_dir.path().join("spill.bin");
    let big: Vec<u8> = (0..300_000u32).map(|i| (i * 31 % 256) as u8).collect();
    fs::write(&src, &big).unwrap();
    demo(dir.path());
    write_example_body(dir.path(), Path::new(BODY), BodySource::File(&src)).unwrap();
    assert_eq!(fs::read(dir.path().join(BODY)).unwrap(), big);
}

#[test]
fn ac12_b_yaml_has_example_fields_relative_body_path_and_no_inline_body() {
    let dir = tempfile::tempdir().unwrap();
    let mut o = demo(dir.path());
    let ex = add_example(dir.path(), &mut o, "Success", BYTES);
    let text = fs::read_to_string(dir.path().join(YAML)).unwrap();
    let v = yaml_value(&dir.path().join(YAML));
    assert_eq!(v["id"].as_str().unwrap().parse::<Id>().unwrap(), ex.id);
    assert_eq!(v["request_id"], ex.request_id.to_string());
    assert_eq!(v["name"], "Success");
    let r = &v["response"];
    assert_eq!(r["status"], 200);
    assert_eq!(r["reason"], "OK");
    assert_eq!(r["version"], "HTTP/1.1");
    assert_eq!(
        r["headers"],
        serde_json::json!([
            ["Content-Type", "application/json"],
            ["X-Dup", "1"],
            ["Date", "Mon, 16 Nov 2026 00:00:00 GMT"],
            ["x-dup", "2"]
        ])
    );
    assert_eq!(r["body"], serde_json::json!({"type": "file", "path": BODY}));
    // No base64 or inline copy of the body.
    assert!(!text.contains("BODY-MARKER-7f3a"));
    assert!(!text.contains("eyJtYXJrZXIi"));

    // Save again (in memory and after a reopen): no byte changes.
    let before = snapshot(dir.path());
    save(&o.workspace, dir.path(), &mut o.file_index).unwrap();
    assert_eq!(
        changed(&before, &snapshot(dir.path())),
        Vec::<String>::new()
    );
    let mut re = open_ok(dir.path());
    save(&re.workspace, dir.path(), &mut re.file_index).unwrap();
    assert_eq!(
        changed(&before, &snapshot(dir.path())),
        Vec::<String>::new()
    );
}

#[test]
fn ac12_d_format_version_goes_to_2_only_on_first_example() {
    let dir = tempfile::tempdir().unwrap();
    demo(dir.path());
    assert_eq!(manifest_version(dir.path()), 1);

    // v1 workspace: reopen + edit a request, no example → stays 1.
    let mut re = open_ok(dir.path());
    request_mut(&mut re.workspace).url = "http://127.0.0.1:1/changed".into();
    save(&re.workspace, dir.path(), &mut re.file_index).unwrap();
    assert_eq!(manifest_version(dir.path()), 1);

    let mut o = open_ok(dir.path());
    add_example(dir.path(), &mut o, "Success", BYTES);
    assert_eq!(manifest_version(dir.path()), 2);

    // Manifest already 2: later saves keep 2 even without examples.
    o.workspace.examples.clear();
    save(&o.workspace, dir.path(), &mut o.file_index).unwrap();
    assert_eq!(manifest_version(dir.path()), 2);
}

#[test]
fn ac12_e_same_slug_gets_dash_2_suffix() {
    let dir = tempfile::tempdir().unwrap();
    let mut o = demo(dir.path());
    let first = add_example(dir.path(), &mut o, "Success", b"first");
    let second = add_example(dir.path(), &mut o, "SUCCESS!", b"second");
    let yaml2 = format!("{USERS}/list-users.success-2.example.yaml");
    let body2 = format!("{USERS}/list-users.success-2.example.body");
    assert_eq!(fs::read(dir.path().join(BODY)).unwrap(), b"first");
    assert_eq!(fs::read(dir.path().join(&body2)).unwrap(), b"second");
    assert_eq!(
        yaml_value(&dir.path().join(YAML))["id"],
        first.id.to_string()
    );
    let v2 = yaml_value(&dir.path().join(&yaml2));
    assert_eq!(v2["id"], second.id.to_string());
    assert_eq!(v2["response"]["body"]["path"], body2.as_str());
}

#[cfg(feature = "fault-injection")]
#[test]
fn ac12_f_failed_body_write_leaves_no_example_files() {
    let dir = tempfile::tempdir().unwrap();
    let o = demo(dir.path());
    let ex = example(request_id(&o.workspace), "Success");
    let (yaml_rel, body_rel) = example_rel_paths(dir.path(), &o.file_index, &ex).unwrap();
    fail_after_writes(Some(0));
    let r = write_example_body(dir.path(), &body_rel, BodySource::Bytes(BYTES));
    fail_after_writes(None);
    assert!(r.is_err());
    assert!(!dir.path().join(&yaml_rel).exists());
    assert!(!dir.path().join(&body_rel).exists());
    assert!(sidecars(dir.path(), USERS).is_empty());
    assert!(open_ok(dir.path()).workspace.examples.is_empty());
}

#[test]
fn ac12_g_v2_workspace_opens_with_saved_examples_and_v3_is_read_only() {
    let dir = tempfile::tempdir().unwrap();
    let mut o = demo(dir.path());
    let ex = add_example(dir.path(), &mut o, "Success", BYTES);
    let re = open_ok(dir.path());
    assert!(!re.read_only);
    assert_eq!(re.workspace.format_version, 2);
    assert_eq!(re.workspace.examples.len(), 1);
    let loaded = &re.workspace.examples[&ex.id];
    assert_eq!(loaded.request_id, ex.request_id);
    assert_eq!(loaded.name, "Success");
    assert_eq!(loaded.response.headers, ex.response.headers);
    assert_eq!(body_path(loaded), BODY);

    let m = dir.path().join(MANIFEST);
    let text = fs::read_to_string(&m).unwrap().replace(
        "format_version: 2",
        &format!(
            "format_version: {}",
            sendrook_model::CURRENT_FORMAT_VERSION + 1
        ),
    );
    fs::write(&m, text).unwrap();
    let v3 = open_ok(dir.path());
    assert!(v3.read_only);
    assert!(
        v3.warnings
            .iter()
            .any(|w| w.code == "workspace.format_too_new")
    );
}

#[test]
fn ac13_a_renaming_example_renames_both_files_and_keeps_id() {
    let dir = tempfile::tempdir().unwrap();
    let mut o = demo(dir.path());
    let ex = add_example(dir.path(), &mut o, "Success", BYTES);
    o.workspace.examples.get_mut(&ex.id).unwrap().name = "Created".into();
    save(&o.workspace, dir.path(), &mut o.file_index).unwrap();
    let body = format!("{USERS}/list-users.created.example.body");
    assert_eq!(
        sidecars(dir.path(), USERS),
        vec![
            "list-users.created.example.body",
            "list-users.created.example.yaml"
        ]
    );
    assert_eq!(fs::read(dir.path().join(&body)).unwrap(), BYTES);
    let re = open_ok(dir.path());
    let loaded = &re.workspace.examples[&ex.id];
    assert_eq!(loaded.name, "Created");
    assert_eq!(body_path(loaded), body);
}

#[test]
fn ac13_b_renaming_request_renames_sidecars() {
    let dir = tempfile::tempdir().unwrap();
    let mut o = demo(dir.path());
    let ex = add_example(dir.path(), &mut o, "Success", BYTES);
    request_mut(&mut o.workspace).name = "All Users".into();
    save(&o.workspace, dir.path(), &mut o.file_index).unwrap();
    let body = format!("{USERS}/all-users.success.example.body");
    assert_eq!(
        sidecars(dir.path(), USERS),
        vec![
            "all-users.success.example.body",
            "all-users.success.example.yaml"
        ]
    );
    assert_eq!(fs::read(dir.path().join(&body)).unwrap(), BYTES);
    let re = open_ok(dir.path());
    assert_eq!(body_path(&re.workspace.examples[&ex.id]), body);
}

#[test]
fn ac13_b_moving_request_moves_sidecars() {
    let dir = tempfile::tempdir().unwrap();
    let mut o = demo(dir.path());
    let ex = add_example(dir.path(), &mut o, "Success", BYTES);
    let req = o.workspace.collections[0].items.remove(0);
    match &mut o.workspace.collections[0].items[0] {
        Item::Folder(f) => f.items.push(req),
        Item::Request(_) => panic!("expected folder Admin"),
    }
    save(&o.workspace, dir.path(), &mut o.file_index).unwrap();
    let admin = format!("{USERS}/admin");
    assert!(sidecars(dir.path(), USERS).is_empty());
    assert_eq!(
        sidecars(dir.path(), &admin),
        vec![
            "list-users.success.example.body",
            "list-users.success.example.yaml"
        ]
    );
    let body = format!("{admin}/list-users.success.example.body");
    assert_eq!(fs::read(dir.path().join(&body)).unwrap(), BYTES);
    let re = open_ok(dir.path());
    assert_eq!(body_path(&re.workspace.examples[&ex.id]), body);
}

#[test]
fn ac13_c_deleting_request_removes_sidecars_and_restore_is_byte_identical() {
    let dir = tempfile::tempdir().unwrap();
    let mut o = demo(dir.path());
    let ex = add_example(dir.path(), &mut o, "Success", BYTES);
    let before = snapshot(dir.path());

    let req = o.workspace.collections[0].items.remove(0);
    let removed = o.workspace.examples.remove(&ex.id).unwrap();
    save(&o.workspace, dir.path(), &mut o.file_index).unwrap();
    assert!(sidecars(dir.path(), USERS).is_empty());

    // Restore: request back, body first, then the example YAML.
    o.workspace.collections[0].items.insert(0, req);
    save(&o.workspace, dir.path(), &mut o.file_index).unwrap();
    let (_, body_rel) = example_rel_paths(dir.path(), &o.file_index, &removed).unwrap();
    write_example_body(dir.path(), &body_rel, BodySource::Bytes(BYTES)).unwrap();
    o.workspace.examples.insert(removed.id, removed);
    save(&o.workspace, dir.path(), &mut o.file_index).unwrap();
    assert_eq!(
        changed(&before, &snapshot(dir.path())),
        Vec::<String>::new()
    );
}

#[test]
fn ac13_f_orphan_example_warns_and_is_never_deleted() {
    let dir = tempfile::tempdir().unwrap();
    demo(dir.path());
    let ghost = example(Id::new(), "Success");
    let rel = format!("{USERS}/ghost.success.example.yaml");
    let text = sendrook_model::to_yaml(&ghost).unwrap();
    fs::write(dir.path().join(&rel), &text).unwrap();

    let mut re = open_ok(dir.path());
    let w = re
        .warnings
        .iter()
        .find(|w| w.code == "workspace.example_orphan")
        .expect("orphan warning");
    assert!(w.args["path"].contains("ghost.success.example.yaml"));
    assert_eq!(fs::read_to_string(dir.path().join(&rel)).unwrap(), text);

    // Saving (with an example of its own) leaves the orphan file alone.
    add_example(dir.path(), &mut re, "Success", BYTES);
    assert_eq!(fs::read_to_string(dir.path().join(&rel)).unwrap(), text);
}

/// An orphan at the very path a new or renamed example would get (same request
/// stem and name slug, owned by an unknown example): its files stay untouched and
/// the example takes the next free suffix.
fn orphan_at_success(dir: &Path) -> (String, Vec<u8>) {
    let ghost = example(Id::new(), "Success");
    let text = sendrook_model::to_yaml(&ghost).unwrap();
    fs::write(dir.join(YAML), &text).unwrap();
    fs::write(dir.join(BODY), b"orphan body").unwrap();
    (text, b"orphan body".to_vec())
}

#[test]
fn ac12_e_saving_example_never_overwrites_orphan_files() {
    let dir = tempfile::tempdir().unwrap();
    demo(dir.path());
    let (text, body) = orphan_at_success(dir.path());
    let mut re = open_ok(dir.path());

    let ex = add_example(dir.path(), &mut re, "Success", BYTES);
    assert_eq!(fs::read_to_string(dir.path().join(YAML)).unwrap(), text);
    assert_eq!(fs::read(dir.path().join(BODY)).unwrap(), body);
    let yaml2 = format!("{USERS}/list-users.success-2.example.yaml");
    let body2 = format!("{USERS}/list-users.success-2.example.body");
    assert_eq!(
        yaml_value(&dir.path().join(&yaml2))["id"],
        ex.id.to_string()
    );
    assert_eq!(fs::read(dir.path().join(&body2)).unwrap(), BYTES);
}

#[test]
fn ac13_f_renaming_example_never_overwrites_orphan_files() {
    let dir = tempfile::tempdir().unwrap();
    demo(dir.path());
    let (text, body) = orphan_at_success(dir.path());
    let mut re = open_ok(dir.path());
    let ex = add_example(dir.path(), &mut re, "Other", BYTES);

    re.workspace.examples.get_mut(&ex.id).unwrap().name = "Success".into();
    save(&re.workspace, dir.path(), &mut re.file_index).unwrap();
    assert_eq!(fs::read_to_string(dir.path().join(YAML)).unwrap(), text);
    assert_eq!(fs::read(dir.path().join(BODY)).unwrap(), body);
    let yaml2 = format!("{USERS}/list-users.success-2.example.yaml");
    let body2 = format!("{USERS}/list-users.success-2.example.body");
    let v = yaml_value(&dir.path().join(&yaml2));
    assert_eq!(v["id"], ex.id.to_string());
    assert_eq!(v["response"]["body"]["path"], body2.as_str());
    assert_eq!(fs::read(dir.path().join(&body2)).unwrap(), BYTES);
    assert_eq!(
        example_rel_paths(dir.path(), &re.file_index, &re.workspace.examples[&ex.id]),
        Some((PathBuf::from(yaml2), PathBuf::from(body2)))
    );
}

#[test]
fn ac13_f_missing_body_warns_asset_missing() {
    let dir = tempfile::tempdir().unwrap();
    let mut o = demo(dir.path());
    add_example(dir.path(), &mut o, "Success", BYTES);
    fs::remove_file(dir.path().join(BODY)).unwrap();
    let re = open_ok(dir.path());
    let w = re
        .warnings
        .iter()
        .find(|w| w.code == "workspace.example_asset_missing")
        .expect("asset missing warning");
    assert!(w.args["path"].contains("list-users.success.example"));
    assert!(dir.path().join(YAML).is_file());
}

#[test]
fn ac13_i_unknown_fields_survive_example_rename() {
    let dir = tempfile::tempdir().unwrap();
    let mut o = demo(dir.path());
    let ex = add_example(dir.path(), &mut o, "Success", BYTES);
    let path = dir.path().join(YAML);
    let text = fs::read_to_string(&path).unwrap().replace(
        "response:\n",
        "x-top: keep-top\nresponse:\n  x-resp: keep-resp\n",
    );
    fs::write(&path, text).unwrap();

    let mut re = open_ok(dir.path());
    re.workspace.examples.get_mut(&ex.id).unwrap().name = "Created".into();
    save(&re.workspace, dir.path(), &mut re.file_index).unwrap();
    let v = yaml_value(
        &dir.path()
            .join(format!("{USERS}/list-users.created.example.yaml")),
    );
    assert_eq!(v["x-top"], "keep-top");
    assert_eq!(v["response"]["x-resp"], "keep-resp");
    assert_eq!(v["name"], "Created");
}
