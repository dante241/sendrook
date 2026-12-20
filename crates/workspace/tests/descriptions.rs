//! Markdown `description` on requests, `_folder.yaml` and `_collection.yaml`.

use crate::common;

use std::fs;
use std::path::Path;

use common::{changed, collection, folder_item, req_item, snapshot};
use sendrook_model::{Item, Workspace};
use sendrook_workspace::{Opened, create, open, save};

const COLL: &str = "collections/users/_collection.yaml";
const FOLDER: &str = "collections/users/admin/_folder.yaml";
const REQ: &str = "collections/users/admin/list-users.req.yaml";
const MD: &str = "# T\n\nDòng 2";

fn open_ok(dir: &Path) -> Opened {
    match open(dir) {
        Ok(o) => o,
        Err(e) => panic!("open failed: {e}"),
    }
}

/// "Demo" → collection "Users" → folder "Admin" → request "List Users".
fn demo(dir: &Path, desc: &str) -> Opened {
    let mut o = create(dir, "Demo").unwrap();
    let mut c = collection(
        "Users",
        vec![folder_item("Admin", vec![req_item("List Users")])],
    );
    c.description = desc.into();
    let Item::Folder(f) = &mut c.items[0] else {
        unreachable!()
    };
    f.description = desc.into();
    let Item::Request(r) = &mut f.items[0] else {
        unreachable!()
    };
    r.description = desc.into();
    o.workspace.collections.push(c);
    save(&o.workspace, dir, &mut o.file_index).unwrap();
    o
}

/// (collection, folder, request) descriptions.
fn descriptions(ws: &Workspace) -> (String, String, String) {
    let c = &ws.collections[0];
    let Item::Folder(f) = &c.items[0] else {
        panic!("expected folder")
    };
    let Item::Request(r) = &f.items[0] else {
        panic!("expected request")
    };
    (
        c.description.clone(),
        f.description.clone(),
        r.description.clone(),
    )
}

fn read(dir: &Path, rel: &str) -> String {
    fs::read_to_string(dir.join(rel)).unwrap()
}

#[test]
fn ac15_a_empty_description_writes_no_key() {
    let dir = tempfile::tempdir().unwrap();
    demo(dir.path(), "");
    for rel in [COLL, FOLDER, REQ] {
        assert!(
            !read(dir.path(), rel).contains("description"),
            "{rel} has a description key"
        );
    }
}

#[test]
fn ac15_a_multiline_description_is_block_and_round_trips() {
    let dir = tempfile::tempdir().unwrap();
    demo(dir.path(), MD);
    for rel in [COLL, FOLDER, REQ] {
        let text = read(dir.path(), rel);
        assert!(text.contains("description: |"), "{rel}:\n{text}");
        assert!(text.contains("Dòng 2"), "{rel}:\n{text}");
    }
    let before = snapshot(dir.path());
    let mut o = open_ok(dir.path());
    assert_eq!(
        descriptions(&o.workspace),
        (MD.into(), MD.into(), MD.into())
    );
    save(&o.workspace, dir.path(), &mut o.file_index).unwrap();
    assert_eq!(
        changed(&before, &snapshot(dir.path())),
        Vec::<String>::new()
    );
}

#[test]
fn ac15_a_single_line_description_on_folder_and_collection() {
    let dir = tempfile::tempdir().unwrap();
    demo(dir.path(), "Docs");
    assert!(read(dir.path(), FOLDER).contains("description: Docs\n"));
    assert!(read(dir.path(), COLL).contains("description: Docs\n"));
}

#[test]
fn ac15_b_legacy_description_key_loads_typed_without_duplicate_and_keeps_unknowns() {
    let dir = tempfile::tempdir().unwrap();
    demo(dir.path(), "");
    for rel in [COLL, FOLDER, REQ] {
        let p = dir.path().join(rel);
        let mut text = read(dir.path(), rel);
        text.push_str("x-custom: keep\ndescription: Old docs\n");
        fs::write(&p, text).unwrap();
    }
    let mut o = open_ok(dir.path());
    assert_eq!(
        descriptions(&o.workspace),
        ("Old docs".into(), "Old docs".into(), "Old docs".into())
    );
    let c = &o.workspace.collections[0];
    assert!(!c.extra.contains_key("description"));
    assert_eq!(c.extra["x-custom"], "keep");
    let Item::Folder(f) = &c.items[0] else {
        panic!("expected folder")
    };
    assert!(!f.extra.contains_key("description"));
    assert_eq!(f.extra["x-custom"], "keep");

    // Force a rewrite of every file: new child in each container + request edit.
    let c = &mut o.workspace.collections[0];
    c.items.push(req_item("Extra A"));
    let Item::Folder(f) = &mut c.items[0] else {
        unreachable!()
    };
    f.items.push(req_item("Extra B"));
    let Item::Request(r) = &mut f.items[0] else {
        unreachable!()
    };
    r.url = "http://127.0.0.1:1/changed".into();
    save(&o.workspace, dir.path(), &mut o.file_index).unwrap();

    for rel in [COLL, FOLDER, REQ] {
        let text = read(dir.path(), rel);
        assert_eq!(text.matches("description:").count(), 1, "{rel}:\n{text}");
        assert!(text.contains("description: Old docs\n"), "{rel}:\n{text}");
        assert!(text.contains("x-custom: keep\n"), "{rel}:\n{text}");
    }
    let re = open_ok(dir.path());
    assert_eq!(
        descriptions(&re.workspace),
        ("Old docs".into(), "Old docs".into(), "Old docs".into())
    );
}
