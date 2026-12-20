//! Save interrupted by an injected write failure never loses a request file.

use crate::common;

#[cfg(any(feature = "fault-injection", target_os = "linux"))]
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use common::{collection, folder_item, req_item};
#[cfg(any(feature = "fault-injection", target_os = "linux"))]
use sendrook_model::Id;
#[cfg(feature = "fault-injection")]
use sendrook_model::{Environment, Extra, Variable};
use sendrook_model::{Item, Workspace};
#[cfg(feature = "fault-injection")]
use sendrook_workspace::fail_after_writes;
#[cfg(any(feature = "fault-injection", target_os = "linux"))]
use sendrook_workspace::open;
use sendrook_workspace::{FileIndex, create, save, write_atomic};

/// Upper bound on injection points tried; a save of these trees writes far fewer files.
#[cfg(feature = "fault-injection")]
const MAX_FAULT: usize = 200;

/// "Demo" → collection "Svc" → folder "Auth" → one request per name, url `/<name>`.
fn demo(dir: &Path, names: &[&str]) -> (Workspace, FileIndex) {
    let mut o = create(dir, "Demo").unwrap();
    let items = names
        .iter()
        .map(|n| {
            let mut item = req_item(n);
            let Item::Request(r) = &mut item else {
                unreachable!()
            };
            r.url = format!("http://127.0.0.1:1/{n}");
            item
        })
        .collect();
    o.workspace
        .collections
        .push(collection("Svc", vec![folder_item("Auth", items)]));
    save(&o.workspace, dir, &mut o.file_index).unwrap();
    (o.workspace, o.file_index)
}

#[cfg(any(feature = "fault-injection", target_os = "linux"))]
fn auth_requests(ws: &mut Workspace) -> impl Iterator<Item = &mut sendrook_model::Request> {
    let Item::Folder(f) = &mut ws.collections[0].items[0] else {
        unreachable!()
    };
    f.items.iter_mut().map(|i| match i {
        Item::Request(r) => r,
        Item::Folder(_) => unreachable!(),
    })
}

#[cfg(any(feature = "fault-injection", target_os = "linux"))]
fn urls(ws: &mut Workspace) -> BTreeMap<Id, String> {
    auth_requests(ws).map(|r| (r.id, r.url.clone())).collect()
}

#[cfg(any(feature = "fault-injection", target_os = "linux"))]
fn walk(items: &[Item], out: &mut BTreeMap<Id, String>) {
    for item in items {
        match item {
            Item::Request(r) => {
                out.insert(r.id, r.url.clone());
            }
            Item::Folder(f) => walk(&f.items, out),
        }
    }
}

/// Every request of the reopened workspace (wherever its file now lives).
#[cfg(any(feature = "fault-injection", target_os = "linux"))]
fn loaded_urls(dir: &Path) -> BTreeMap<Id, String> {
    let mut out = BTreeMap::new();
    for c in &open(dir).unwrap().workspace.collections {
        walk(&c.items, &mut out);
    }
    out
}

/// Renames requests per `renames` (by position), then saves with the n-th write
/// failing, for every n until a save completes: after each attempt every
/// request is still on disk with its own content.
#[cfg(feature = "fault-injection")]
fn renames_survive_any_fault(names: &[&str], renames: &[&str]) {
    let mut failed = 0;
    for n in 0..MAX_FAULT {
        let dir = tempfile::tempdir().unwrap();
        let (mut ws, mut index) = demo(dir.path(), names);
        let want = urls(&mut ws);
        for (r, name) in auth_requests(&mut ws).zip(renames) {
            r.name = (*name).into();
        }

        fail_after_writes(Some(n));
        let result = save(&ws, dir.path(), &mut index);
        fail_after_writes(None);

        let got = loaded_urls(dir.path());
        for (id, url) in &want {
            assert_eq!(got.get(id), Some(url), "fault after {n} writes: {got:?}");
        }
        match result {
            Err(e) => {
                assert_eq!(e.code(), "workspace.io", "fault after {n} writes");
                failed += 1;
            }
            Ok(()) => {
                assert!(failed > 0, "first write did not fail");
                return;
            }
        }
    }
    panic!("save never completed within {MAX_FAULT} writes");
}

#[cfg(feature = "fault-injection")]
#[test]
fn ac25_c_swap_names_with_injected_fault_keeps_both_contents() {
    renames_survive_any_fault(&["a", "b"], &["b", "a"]);
}

#[cfg(feature = "fault-injection")]
#[test]
fn ac25_d_rename_chain_with_fault_midway_keeps_every_file() {
    renames_survive_any_fault(&["a", "b", "c"], &["b", "c", "d"]);
    renames_survive_any_fault(&["a", "b", "c"], &["c", "a", "b"]);
}

/// Environments renamed into a swap (`a`↔`b`), a chain (`c`→`d`) and a fresh
/// name (`e`→`z`): after a save cut off at any write, every environment still
/// loads with its own variable.
#[cfg(feature = "fault-injection")]
#[test]
fn env_renames_with_injected_fault_keep_every_environment() {
    let names = ["a", "b", "c", "e"];
    let renames = ["b", "a", "d", "z"];
    let mut failed = 0;
    for n in 0..MAX_FAULT {
        let dir = tempfile::tempdir().unwrap();
        let mut o = create(dir.path(), "Demo").unwrap();
        o.workspace.environments = names
            .iter()
            .map(|name| Environment {
                id: Id::new(),
                name: (*name).into(),
                color: None,
                variables: vec![Variable {
                    key: "own".into(),
                    value: (*name).into(),
                    enabled: true,
                    prompt: false,
                    secret: false,
                    description: None,
                    extra: Extra::new(),
                }],
                extra: Extra::new(),
            })
            .collect();
        save(&o.workspace, dir.path(), &mut o.file_index).unwrap();
        let want: BTreeMap<Id, String> = o
            .workspace
            .environments
            .iter()
            .map(|e| (e.id, e.variables[0].value.clone()))
            .collect();
        for (e, name) in o.workspace.environments.iter_mut().zip(renames) {
            e.name = name.into();
        }

        fail_after_writes(Some(n));
        let result = save(&o.workspace, dir.path(), &mut o.file_index);
        fail_after_writes(None);

        let got: BTreeMap<Id, String> = open(dir.path())
            .unwrap()
            .workspace
            .environments
            .iter()
            .map(|e| (e.id, e.variables[0].value.clone()))
            .collect();
        assert_eq!(got, want, "fault after {n} writes");
        match result {
            Err(_) => failed += 1,
            Ok(()) => {
                assert!(failed > 0, "first write did not fail");
                return;
            }
        }
    }
    panic!("save never completed within {MAX_FAULT} writes");
}

#[cfg(target_os = "linux")]
#[test]
fn ac25_e_hand_capitalized_file_in_rename_cycle_is_not_duplicated() {
    let dir = tempfile::tempdir().unwrap();
    let (mut ws, _) = demo(dir.path(), &["a", "b"]);
    let want = urls(&mut ws);
    let auth = dir.path().join("collections/svc/auth");
    fs::rename(auth.join("b.req.yaml"), auth.join("B.req.yaml")).unwrap();

    let mut o = open(dir.path()).unwrap();
    for (r, name) in auth_requests(&mut o.workspace).zip(["b", "a"]) {
        r.name = name.into();
    }
    save(&o.workspace, dir.path(), &mut o.file_index).unwrap();

    let req_files = fs::read_dir(&auth)
        .unwrap()
        .filter(|e| {
            e.as_ref()
                .unwrap()
                .file_name()
                .to_string_lossy()
                .ends_with(".req.yaml")
        })
        .count();
    assert_eq!(req_files, 2);
    let reopened = open(dir.path()).unwrap();
    assert!(reopened.warnings.is_empty(), "{:?}", reopened.warnings);
    assert_eq!(loaded_urls(dir.path()), want);
}

#[test]
fn write_atomic_replaces_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("f.yaml");
    write_atomic(&path, b"one\n").unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"one\n");
    write_atomic(&path, b"two\n").unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"two\n");
}

#[cfg(feature = "fault-injection")]
#[test]
fn injected_fault_fails_the_next_write_with_io_code() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("f.yaml");
    write_atomic(&path, b"one\n").unwrap();

    fail_after_writes(Some(1));
    write_atomic(&path, b"two\n").unwrap();
    let err = write_atomic(&path, b"three\n").unwrap_err();
    fail_after_writes(None);

    assert_eq!(err.code(), "workspace.io");
    assert_eq!(fs::read(&path).unwrap(), b"two\n");
    write_atomic(&path, b"four\n").unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"four\n");
}

/// Records what it is handed and takes it away, as the OS Trash would.
#[derive(Default)]
struct Bin(std::sync::Mutex<Vec<std::path::PathBuf>>);

impl sendrook_workspace::TrashBin for Bin {
    fn trash(&self, paths: &[std::path::PathBuf]) -> std::io::Result<()> {
        self.0.lock().unwrap().extend_from_slice(paths);
        for p in paths {
            match fs::symlink_metadata(p)?.is_dir() {
                true => fs::remove_dir_all(p)?,
                false => fs::remove_file(p)?,
            }
        }
        Ok(())
    }
}

/// A directory now where a dropped request file was is not the file the index
/// knows: it never goes to the Trash, with whatever it holds.
#[test]
fn a_directory_in_a_dropped_files_place_is_never_trashed() {
    let dir = tempfile::tempdir().unwrap();
    let (mut ws, mut index) = demo(dir.path(), &["a", "b"]);
    let Item::Folder(f) = &mut ws.collections[0].items[0] else {
        unreachable!()
    };
    let Item::Request(gone) = f.items.remove(0) else {
        unreachable!()
    };
    let file = dir.path().join(index.path(gone.id).unwrap());
    fs::remove_file(&file).unwrap();
    fs::create_dir(&file).unwrap();
    fs::write(file.join("notes.txt"), b"mine").unwrap();

    let bin = Bin::default();
    let _ = sendrook_workspace::save_with(&ws, dir.path(), &mut index, Some(&bin));

    assert!(bin.0.lock().unwrap().iter().all(|p| p != &file));
    assert_eq!(fs::read(file.join("notes.txt")).unwrap(), b"mine");
}
