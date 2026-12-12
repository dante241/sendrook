//! Typed scripts on disk (AC-01) and the Postman `scripts:` list of old files (AC-02),
//! through `sendrook_workspace::{open, save, read_request_file}`, the model's `Scripts`
//! serde and the engine's save of a request.

use std::fs;
use std::path::Path;

use sendrook_model::{
    CURRENT_FORMAT_VERSION, Item, Request, RequestEdit, Scripts, Workspace, from_yaml,
};
use sendrook_workspace::FileIndex;
use serde_json::json;

use crate::support::*;

fn save(dir: &Path, ws: &Workspace) {
    sendrook_workspace::save(ws, dir, &mut FileIndex::default()).unwrap();
}

fn one_request_ws(r: Request) -> Workspace {
    workspace(vec![collection("C", vec![Item::Request(r)])])
}

fn manifest_version(dir: &Path) -> u32 {
    yaml(&dir.join("sendrook.yaml"))["format_version"]
        .as_u64()
        .unwrap() as u32
}

fn opened_request(dir: &Path, name: &str) -> Request {
    let opened = sendrook_workspace::open(dir).unwrap();
    fn find(items: &[Item], name: &str) -> Option<Request> {
        items.iter().find_map(|i| match i {
            Item::Request(r) if r.name == name => Some(r.clone()),
            Item::Folder(f) => find(&f.items, name),
            _ => None,
        })
    }
    opened
        .workspace
        .collections
        .iter()
        .find_map(|c| find(&c.items, name))
        .unwrap_or_else(|| panic!("no request {name}"))
}

/// A `.req.yaml` with `scripts:` set to `scripts_yaml` (top-level key text) in a
/// one-collection workspace; returns the folder and the file.
fn hand_written(scripts_yaml: &str) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    save(
        dir.path(),
        &one_request_ws(request("Hand", "GET", "http://h/x")),
    );
    let file = find_req_file(dir.path(), "Hand").unwrap();
    let mut text = fs::read_to_string(&file).unwrap();
    if !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(scripts_yaml);
    fs::write(&file, text).unwrap();
    (dir, file)
}

#[test]
fn ac01_a_multiline_script_is_a_literal_block() {
    let dir = tempfile::tempdir().unwrap();
    let r = scripted(
        request("R", "GET", "http://h/x"),
        post("pm.test(\"a\", () => {});\nconsole.log(1);"),
    );
    save(dir.path(), &one_request_ws(r));
    let text = text(&find_req_file(dir.path(), "R").unwrap());
    assert!(text.contains("scripts:\n"), "{text}");
    assert!(text.contains("post_response: |"), "{text}");
    assert!(!text.contains("\\n"), "escaped newline in:\n{text}");
}

#[test]
fn ac01_b_empty_blocks_are_not_written() {
    let dir = tempfile::tempdir().unwrap();
    let only_pre = scripted(request("Pre", "GET", "http://h/x"), pre("a();"));
    let none = request("None", "GET", "http://h/y");
    save(
        dir.path(),
        &workspace(vec![collection(
            "C",
            vec![Item::Request(only_pre), Item::Request(none)],
        )]),
    );
    let pre_text = text(&find_req_file(dir.path(), "Pre").unwrap());
    assert!(pre_text.contains("pre_request:"), "{pre_text}");
    assert!(!pre_text.contains("post_response"), "{pre_text}");
    let none_text = text(&find_req_file(dir.path(), "None").unwrap());
    assert!(!none_text.contains("scripts"), "{none_text}");
    assert_eq!(serde_json::to_value(Scripts::default()).unwrap(), json!({}));
    assert!(Scripts::default().is_empty());
}

#[test]
fn ac01_c_round_trip_keeps_trailing_blank_line_quotes_backslash_tab() {
    let code = "const s = \"q\\\\n\";\n\tconsole.log(s);\n\n";
    let dir = tempfile::tempdir().unwrap();
    let r = scripted(request("R", "GET", "http://h/x"), both(code, code));
    save(dir.path(), &one_request_ws(r));
    let back = opened_request(dir.path(), "R");
    assert_eq!(back.scripts.pre_request, code);
    assert_eq!(back.scripts.post_response, code);
    let file =
        sendrook_workspace::read_request_file(&find_req_file(dir.path(), "R").unwrap()).unwrap();
    assert_eq!(file.scripts.pre_request, code);
}

#[test]
fn ac01_d_collection_and_folder_files_carry_scripts() {
    let dir = tempfile::tempdir().unwrap();
    let mut f = folder("F", vec![Item::Request(request("R", "GET", "http://h/x"))]);
    f.scripts = pre("folder();\nmore();");
    let mut c = collection("C", vec![Item::Folder(f)]);
    c.scripts = post("collection();\nmore();");
    save(dir.path(), &workspace(vec![c]));
    let c_text = text(&find_file(dir.path(), "_collection.yaml"));
    assert!(c_text.contains("post_response: |"), "{c_text}");
    let f_text = text(&find_file(dir.path(), "_folder.yaml"));
    assert!(f_text.contains("pre_request: |"), "{f_text}");
    let opened = sendrook_workspace::open(dir.path()).unwrap().workspace;
    let c = &opened.collections[0];
    assert_eq!(c.scripts.post_response, "collection();\nmore();");
    let Item::Folder(f) = &c.items[0] else {
        panic!("folder expected")
    };
    assert_eq!(f.scripts.pre_request, "folder();\nmore();");
}

#[test]
fn ac01_e_format_version_5_only_with_scripts() {
    let dir = tempfile::tempdir().unwrap();
    let plain = workspace_v(
        4,
        vec![collection(
            "C",
            vec![
                Item::Request(request("A", "GET", "http://h/a")),
                Item::Request(request("B", "GET", "http://h/b")),
            ],
        )],
    );
    save(dir.path(), &plain);
    assert_eq!(manifest_version(dir.path()), 4);
    let b_before = fs::read(find_req_file(dir.path(), "B").unwrap()).unwrap();

    let mut ws = sendrook_workspace::open(dir.path()).unwrap();
    let Item::Request(a) = &mut ws.workspace.collections[0].items[0] else {
        panic!("request expected")
    };
    a.scripts = pre("a();");
    sendrook_workspace::save(&ws.workspace, dir.path(), &mut ws.file_index).unwrap();
    assert_eq!(manifest_version(dir.path()), 5);
    assert_eq!(
        fs::read(find_req_file(dir.path(), "B").unwrap()).unwrap(),
        b_before,
        "a request without script changed on disk"
    );
}

#[test]
fn ac01_f_format_version_above_current_opens_read_only_with_warning() {
    let dir = tempfile::tempdir().unwrap();
    save(
        dir.path(),
        &one_request_ws(request("R", "GET", "http://h/x")),
    );
    let manifest = dir.path().join("sendrook.yaml");
    let text = fs::read_to_string(&manifest).unwrap();
    let patched: String = text
        .lines()
        .map(|l| {
            if l.starts_with("format_version:") {
                format!("format_version: {}\n", CURRENT_FORMAT_VERSION + 1)
            } else {
                format!("{l}\n")
            }
        })
        .collect();
    fs::write(&manifest, patched).unwrap();
    let opened = sendrook_workspace::open(dir.path()).unwrap();
    assert!(opened.read_only);
    assert!(
        !with_code(&opened.warnings, "workspace.format_too_new").is_empty(),
        "{:?}",
        opened.warnings
    );
}

#[test]
fn ac02_a_legacy_prerequest_exec_array_joined_by_newline() {
    let server = fixture_server();
    let (ws, _) = team_model(&server.base);
    let dir = tempfile::tempdir().unwrap();
    write_team(dir.path(), &ws, true);
    let legacy = opened_request(dir.path(), "Legacy");
    assert_eq!(
        legacy.scripts.pre_request,
        "pm.variables.set(\"a\", \"1\");\npm.variables.set(\"b\", \"2\");"
    );
}

#[test]
fn ac02_b_test_event_with_string_exec() {
    let server = fixture_server();
    let (ws, _) = team_model(&server.base);
    let dir = tempfile::tempdir().unwrap();
    write_team(dir.path(), &ws, true);
    let legacy = opened_request(dir.path(), "Legacy");
    assert_eq!(
        legacy.scripts.post_response,
        "pm.test(\"legacy\", () => {});"
    );
}

#[test]
fn ac02_c_events_of_one_kind_joined_in_order() {
    let (dir, _) = hand_written(concat!(
        "scripts:\n",
        "- listen: prerequest\n",
        "  script:\n",
        "    exec: first();\n",
        "- listen: prerequest\n",
        "  script:\n",
        "    exec:\n",
        "    - second();\n",
        "    - third();\n",
    ));
    let r = opened_request(dir.path(), "Hand");
    assert_eq!(r.scripts.pre_request, "first();\nsecond();\nthird();");
}

#[test]
fn ac02_d_odd_event_kept_with_script_kept_warning() {
    let (dir, _) = hand_written(concat!(
        "scripts:\n",
        "- listen: test\n",
        "  script:\n",
        "    exec: t();\n",
        "- listen: beforeQuery\n",
        "  script:\n",
        "    exec: odd();\n",
    ));
    let opened = sendrook_workspace::open(dir.path()).unwrap();
    let r = opened_request(dir.path(), "Hand");
    assert_eq!(r.scripts.post_response, "t();");
    assert_eq!(r.scripts.postman_events.len(), 1);
    assert_eq!(r.scripts.postman_events[0]["listen"], "beforeQuery");
    assert!(!r.extra.contains_key("scripts"), "{:?}", r.extra);
    let kept = with_code(&opened.warnings, "workspace.script_kept");
    assert_eq!(kept.len(), 1, "{:?}", opened.warnings);
    assert_eq!(arg(kept[0], "listen"), Some("beforeQuery"));
    assert!(arg(kept[0], "location").is_some_and(|l| !l.is_empty()));
}

#[tokio::test]
async fn ac02_e_open_writes_nothing_next_save_is_typed() {
    let t = team().await;
    let legacy = find_req_file(t.root(), "Legacy").unwrap();
    let bytes = fs::read(&legacy).unwrap();
    let mtime = fs::metadata(&legacy).unwrap().modified().unwrap();
    let again = t.reopen(sendrook_script::Limits::default()).await;
    drop(again);
    assert_eq!(fs::read(&legacy).unwrap(), bytes);
    assert_eq!(fs::metadata(&legacy).unwrap().modified().unwrap(), mtime);

    t.engine
        .edit_request(t.ids.legacy, RequestEdit::Description("touched".into()))
        .await
        .unwrap();
    t.engine.save_request(t.ids.legacy).await.unwrap();
    let text = text(&legacy);
    assert!(text.contains("pre_request: |"), "{text}");
    assert!(!text.contains("listen:"), "{text}");
}

#[test]
fn ac02_f_string_scripts_key_is_a_parse_warning_file_untouched() {
    let (dir, file) = hand_written("scripts: not a list\n");
    let bytes = fs::read(&file).unwrap();
    let opened = sendrook_workspace::open(dir.path()).unwrap();
    assert!(
        !with_code(&opened.warnings, "workspace.parse").is_empty(),
        "{:?}",
        opened.warnings
    );
    assert_eq!(fs::read(&file).unwrap(), bytes);
}

#[test]
fn ac02_g_scripts_deserialize_map_array_and_rejects_others() {
    let typed: Scripts =
        serde_json::from_value(json!({"pre_request": "a", "post_response": "b"})).unwrap();
    assert_eq!(
        (typed.pre_request.as_str(), typed.post_response.as_str()),
        ("a", "b")
    );
    let typed_yaml: Scripts = from_yaml("pre_request: a\npost_response: b\n").unwrap();
    assert_eq!(typed_yaml, typed);

    let events = json!([
        {"listen": "prerequest", "script": {"exec": ["a", "b"]}},
        {"listen": "test", "script": {"exec": "c"}},
        {"listen": "beforeQuery", "script": {"exec": ["d"]}}
    ]);
    let from_array: Scripts = serde_json::from_value(events.clone()).unwrap();
    assert_eq!(from_array.pre_request, "a\nb");
    assert_eq!(from_array.post_response, "c");
    assert_eq!(from_array.postman_events.len(), 1);
    assert_eq!(from_array.postman_events[0]["listen"], "beforeQuery");
    let yaml_array: Scripts = from_yaml(
        "- listen: prerequest\n  script:\n    exec: [a, b]\n- listen: test\n  script:\n    exec: c\n",
    )
    .unwrap();
    assert_eq!(yaml_array.pre_request, "a\nb");
    assert_eq!(yaml_array.post_response, "c");

    assert!(serde_json::from_value::<Scripts>(json!("x")).is_err());
    assert!(serde_json::from_value::<Scripts>(json!(5)).is_err());

    let mut old = serde_json::to_value(request("Old", "GET", "http://h/x")).unwrap();
    old["scripts"] = events;
    let read: Request = serde_json::from_value(old).unwrap();
    assert_eq!(read.scripts.pre_request, "a\nb");
    assert_eq!(read.scripts.post_response, "c");
}
