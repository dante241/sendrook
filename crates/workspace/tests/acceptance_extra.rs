//! Extra workspace checks not asserted literally
//! elsewhere: on-disk YAML shape of a saved `.req.yaml`, parse errors naming the
//! column, and several hand-added files appended in name order.

use crate::common;
#[path = "acceptance_extra/format_dialects.rs"]
mod format_dialects;
#[path = "acceptance_extra/format_mqtt_soap.rs"]
mod format_mqtt_soap;
#[path = "acceptance_extra/format_rpc.rs"]
mod format_rpc;

use std::fs;
use std::path::{Path, PathBuf};

use common::{collection, folder_item, req_item, request};
use sendrook_model::{Body, Id, Item, RawLang, Workspace};
use sendrook_workspace::{Opened, WorkspaceError, create, open, read_request_file, save};

fn auth_dir(dir: &Path) -> PathBuf {
    dir.join("collections").join("users-service").join("auth")
}

fn demo(dir: &Path, requests: Vec<Item>) -> Opened {
    let mut o = create(dir, "Demo").unwrap();
    o.workspace.collections.push(collection(
        "Users Service",
        vec![folder_item("Auth", requests)],
    ));
    save(&o.workspace, dir, &mut o.file_index).unwrap();
    o
}

fn auth_ids(ws: &Workspace) -> Vec<Id> {
    let Item::Folder(f) = &ws.collections[0].items[0] else {
        panic!("expected folder Auth")
    };
    f.items
        .iter()
        .map(|i| match i {
            Item::Folder(f) => f.id,
            Item::Request(r) => r.id,
        })
        .collect()
}

fn open_ok(dir: &Path) -> Opened {
    match open(dir) {
        Ok(o) => o,
        Err(e) => panic!("open failed: [{}] {e}", e.code()),
    }
}

/// The request file written by `save` (not just `to_yaml`) uses a `|` block
/// for `"a\nb"`, the `type: raw` tag, ends with LF and has no CR.
#[test]
fn ac02_saved_request_file_has_block_scalar_type_tag_and_lf() {
    let dir = tempfile::tempdir().unwrap();
    let mut r = request("Create");
    r.body = Body::raw(RawLang::Json, "a\nb");
    demo(dir.path(), vec![Item::Request(r)]);

    let text = fs::read_to_string(auth_dir(dir.path()).join("create.req.yaml")).unwrap();
    assert!(
        text.lines().any(|l| l.trim() == "type: raw"),
        "no `type: raw`:\n{text}"
    );
    // `|` block style; chomping indicator (`|-` for no trailing LF) allowed.
    assert!(
        text.lines().any(|l| l.trim().starts_with("text: |")),
        "no `|` block:\n{text}"
    );
    assert!(text.ends_with('\n'), "must end with LF:\n{text:?}");
    assert!(!text.contains('\r'), "must not contain CR:\n{text:?}");
}

/// Broken YAML → `workspace.parse` naming file + line + column.
#[test]
fn ac03_parse_error_reports_path_line_and_column() {
    let dir = tempfile::tempdir().unwrap();
    demo(dir.path(), vec![req_item("Login")]);
    let login = auth_dir(dir.path()).join("login.req.yaml");
    fs::write(
        &login,
        format!("id: {}\nname: b\nmethod: GET: x\nurl: y\n", Id::new()),
    )
    .unwrap();

    let err = open(dir.path()).expect_err("open must fail");
    assert_eq!(err.code(), "workspace.parse");
    let msg = err.to_string();
    let WorkspaceError::Parse {
        path, line, column, ..
    } = &err
    else {
        panic!("expected Parse, got {err:?}")
    };
    assert!(path.ends_with("login.req.yaml"), "path: {}", path.display());
    assert_eq!(*line, 3, "{msg}");
    assert!(*column >= 1, "column must be 1-based: {msg}");
    assert!(
        msg.contains(&format!("login.req.yaml:{line}:{column}:")),
        "message must carry path:line:column: {msg}"
    );
}

/// Several hand-added files missing from `order` load after the ordered
/// ones, sorted by file name (independent of creation order).
#[test]
fn ac03_hand_added_files_append_sorted_by_name() {
    let dir = tempfile::tempdir().unwrap();
    let o = demo(dir.path(), vec![req_item("Login"), req_item("Logout")]);
    let template = fs::read_to_string(auth_dir(dir.path()).join("login.req.yaml")).unwrap();
    let Item::Folder(f) = &o.workspace.collections[0].items[0] else {
        unreachable!()
    };
    let Item::Request(login) = &f.items[0] else {
        unreachable!()
    };

    let (zid, yid) = (Id::new(), Id::new());
    // Written z first so creation order disagrees with name order.
    for (file, id) in [("z.req.yaml", zid), ("y.req.yaml", yid)] {
        fs::write(
            auth_dir(dir.path()).join(file),
            template.replace(&login.id.to_string(), &id.to_string()),
        )
        .unwrap();
    }

    let opened = open_ok(dir.path());
    let mut want = auth_ids(&o.workspace);
    want.extend([yid, zid]);
    assert_eq!(auth_ids(&opened.workspace), want);
    assert!(opened.warnings.is_empty(), "{:?}", opened.warnings);
    assert_eq!(
        read_request_file(&auth_dir(dir.path()).join("y.req.yaml"))
            .unwrap()
            .id,
        yid
    );
}
