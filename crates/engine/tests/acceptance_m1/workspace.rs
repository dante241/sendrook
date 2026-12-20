//! `sendrook-workspace`: local state file, watcher, fault-injected saves.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use sendrook_model::{Extra, Id, Item, LocalState, TabState, Workspace};
use sendrook_workspace::{fail_after_writes, open, read_local, save, watch, write_local};

use crate::m1::common::{collection, files, request, save_workspace, workspace};

#[test]
fn ac12_i_local_state_roundtrip_keeps_unknown_fields() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    assert_eq!(read_local(root).unwrap(), LocalState::default());

    let (a, b) = (Id::new(), Id::new());
    let state = LocalState {
        file_change: None,
        reload_on_change: true,
        open_tabs: vec![
            TabState {
                id: a,
                pinned: true,
            },
            TabState {
                id: b,
                pinned: false,
            },
        ],
        active_tab: Some(b),
        active_env: None,
        env_values: Default::default(),
        windows: Default::default(),
        extra: Extra::new(),
    };
    write_local(root, &state).unwrap();
    let file = root.join(".sendrook/local.yaml");
    assert!(file.is_file());
    assert_eq!(read_local(root).unwrap(), state);

    let mut text = fs::read_to_string(&file).unwrap();
    text.push_str("x-custom: 1\n");
    fs::write(&file, text).unwrap();
    let loaded = read_local(root).unwrap();
    assert!(loaded.extra.contains_key("x-custom"));
    assert_eq!(loaded.open_tabs, state.open_tabs);
    write_local(root, &loaded).unwrap();
    assert!(fs::read_to_string(&file).unwrap().contains("x-custom"));

    let first = fs::read(&file).unwrap();
    write_local(root, &loaded).unwrap();
    assert_eq!(fs::read(&file).unwrap(), first, "deterministic output");
}

/// Every batch received within `window` after the last one.
fn batches(rx: &Receiver<Vec<PathBuf>>, first: Duration, idle: Duration) -> Vec<Vec<PathBuf>> {
    let mut out = Vec::new();
    let mut wait = first;
    while let Ok(batch) = rx.recv_timeout(wait) {
        out.push(batch);
        wait = idle;
    }
    out
}

fn names(batch: &[PathBuf]) -> Vec<String> {
    batch
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().to_string())
        .collect()
}

#[test]
fn ac15_h_watch_batches_changes_and_ignores_local_and_temp() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".sendrook")).unwrap();
    let (_handle, rx) = watch(root).unwrap();
    std::thread::sleep(Duration::from_millis(300));

    let started = Instant::now();
    fs::write(root.join("login.req.yaml"), "x").unwrap();
    let batch = rx
        .recv_timeout(Duration::from_secs(2))
        .expect("batch within 2 s");
    assert!(started.elapsed() <= Duration::from_secs(2));
    assert!(
        names(&batch).contains(&"login.req.yaml".to_string()),
        "{batch:?}"
    );
    batches(&rx, Duration::from_millis(500), Duration::from_millis(500));

    fs::write(root.join(".sendrook/local.yaml"), "a: 1").unwrap();
    fs::write(root.join(".tmp123"), "x").unwrap();
    fs::write(root.join(".tmpABC.req.yaml"), "x").unwrap();
    let ignored = batches(&rx, Duration::from_millis(1500), Duration::from_millis(500));
    assert!(ignored.is_empty(), "{ignored:?}");

    for i in 0..50 {
        fs::write(root.join(format!("r{i}.req.yaml")), "x").unwrap();
    }
    let got = batches(&rx, Duration::from_secs(2), Duration::from_secs(1));
    assert_eq!(got.len(), 1, "one batch for 50 files: {got:?}");
    let all = names(&got[0]);
    for i in 0..50 {
        assert!(all.contains(&format!("r{i}.req.yaml")));
    }
}

/// Two requests with distinct URL markers in one collection.
fn two_requests(dir: &Path) -> (Workspace, Id, Id) {
    let a = request("Alpha", "GET", "https://h/marker-alpha");
    let b = request("Beta", "GET", "https://h/marker-beta");
    let (ia, ib) = (a.id, b.id);
    let ws = workspace(
        "W",
        vec![collection("C", vec![Item::Request(a), Item::Request(b)])],
    );
    save_workspace(dir, &ws);
    (ws, ia, ib)
}

fn rename(ws: &mut Workspace, id: Id, name: &str) {
    for item in &mut ws.collections[0].items {
        if let Item::Request(r) = item
            && r.id == id
        {
            r.name = name.into();
        }
    }
}

fn markers_survive(dir: &Path, markers: &[&str]) {
    let all: Vec<String> = files(dir)
        .values()
        .map(|b| String::from_utf8_lossy(b).to_string())
        .collect();
    for m in markers {
        assert!(all.iter().any(|t| t.contains(m)), "content {m} lost");
    }
}

#[test]
fn ac25_c_swap_names_with_injected_failure_loses_nothing() {
    for fail_at in 0..4 {
        let dir = tempfile::tempdir().unwrap();
        let (mut ws, a, b) = two_requests(dir.path());
        let mut index = open(dir.path()).unwrap().file_index;
        rename(&mut ws, a, "Beta");
        rename(&mut ws, b, "Alpha");
        fail_after_writes(Some(fail_at));
        let result = save(&ws, dir.path(), &mut index);
        fail_after_writes(None);
        if result.is_ok() {
            continue;
        }
        markers_survive(dir.path(), &["marker-alpha", "marker-beta"]);
        let mut index = open(dir.path()).unwrap().file_index;
        save(&ws, dir.path(), &mut index).unwrap();
        let reopened = open(dir.path()).unwrap();
        assert_eq!(reopened.workspace.collections[0].items.len(), 2);
        markers_survive(dir.path(), &["marker-alpha", "marker-beta"]);
    }
}

/// Request id → URL of every request of the workspace reopened from `dir`.
fn urls_on_disk(dir: &Path) -> BTreeMap<Id, String> {
    open(dir).unwrap().workspace.collections[0]
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Request(r) => Some((r.id, r.url.clone())),
            Item::Folder(_) => None,
        })
        .collect()
}

/// Requests `a`, `b`, `c` renamed to `names`, saved with the n-th write failing
/// for every n until a save completes: after each attempt (and after a retry)
/// every request reopens with its own URL.
fn renames_survive_any_fault(names: [&str; 3]) {
    for fail_at in 0..100 {
        let dir = tempfile::tempdir().unwrap();
        let reqs: Vec<_> = ["a", "b", "c"]
            .iter()
            .map(|n| request(n, "GET", &format!("https://h/marker-{n}")))
            .collect();
        let ids: Vec<Id> = reqs.iter().map(|r| r.id).collect();
        let mut ws = workspace(
            "W",
            vec![collection(
                "C",
                reqs.into_iter().map(Item::Request).collect(),
            )],
        );
        save_workspace(dir.path(), &ws);
        let want = urls_on_disk(dir.path());
        assert_eq!(want.len(), 3);
        let mut index = open(dir.path()).unwrap().file_index;
        for (id, name) in ids.iter().zip(names) {
            rename(&mut ws, *id, name);
        }
        fail_after_writes(Some(fail_at));
        let result = save(&ws, dir.path(), &mut index);
        fail_after_writes(None);
        assert_eq!(
            urls_on_disk(dir.path()),
            want,
            "fault after {fail_at} writes"
        );
        if result.is_ok() {
            assert!(fail_at > 0, "first write did not fail");
            return;
        }
        let mut index = open(dir.path()).unwrap().file_index;
        save(&ws, dir.path(), &mut index).unwrap();
        assert_eq!(urls_on_disk(dir.path()), want, "retry after {fail_at}");
    }
    panic!("save never completed");
}

#[test]
fn ac25_d_rename_chain_with_injected_failure_loses_nothing() {
    renames_survive_any_fault(["b", "c", "d"]);
    renames_survive_any_fault(["c", "a", "b"]);
}

#[cfg(target_os = "linux")]
#[test]
fn ac25_e_uppercase_hand_file_in_rename_cycle_not_duplicated() {
    let dir = tempfile::tempdir().unwrap();
    let x = request("Login", "GET", "https://h/marker-x");
    let y = request("Other", "GET", "https://h/marker-y");
    let (ix, iy) = (x.id, y.id);
    let ws = workspace(
        "W",
        vec![collection("C", vec![Item::Request(x), Item::Request(y)])],
    );
    save_workspace(dir.path(), &ws);
    let coll = dir.path().join("collections/c");
    fs::rename(coll.join("login.req.yaml"), coll.join("Login.req.yaml")).unwrap();

    let opened = open(dir.path()).unwrap();
    let mut ws = opened.workspace;
    let mut index = opened.file_index;
    rename(&mut ws, ix, "Other");
    rename(&mut ws, iy, "Login");
    save(&ws, dir.path(), &mut index).unwrap();

    let reopened = open(dir.path()).unwrap();
    assert!(
        !reopened
            .warnings
            .iter()
            .any(|w| w.code == "workspace.duplicate_id"),
        "{:?}",
        reopened.warnings
    );
    let req_files = files(dir.path())
        .keys()
        .filter(|k| k.ends_with(".req.yaml"))
        .count();
    assert_eq!(req_files, 2);
    markers_survive(dir.path(), &["marker-x", "marker-y"]);
}
