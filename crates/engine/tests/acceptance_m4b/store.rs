//! AC-01.d–f: `History::open` creates schema version 1 (`entry` + `entry_fts`), keeps
//! data across reopen, refuses a newer schema without touching the file; `History::memory`
//! has the same schema.

use std::fs;

use sendrook_model::Id;
use sendrook_storage::History;

use crate::m4b::common::*;

/// `sqlite_master` rows store `type`, `name`, `tbl_name` back to back.
fn has_table(bytes: &[u8], name: &str) -> bool {
    contains(bytes, format!("table{name}{name}").as_bytes())
}

#[test]
fn ac01_d_open_creates_version_1_and_reopen_keeps_entries() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.sqlite");
    let (ws, req) = (Id::new(), Id::new());
    let now = now_ms();
    let id = {
        let h = History::open(&path).unwrap();
        let e = entry(ws, req, "Login", "http://h/auth/login", now);
        let id = e.id;
        h.insert(e, &limits(), now).unwrap();
        id
    };
    assert_eq!(user_version(&path), sendrook_storage::SCHEMA_VERSION);
    let bytes = fs::read(&path).unwrap();
    assert!(has_table(&bytes, "entry"), "no table entry");
    assert!(has_table(&bytes, "entry_fts"), "no table entry_fts");

    let h = History::open(&path).unwrap();
    let got = h.get(id).unwrap().expect("entry survives reopen");
    assert_eq!(got.summary.request_id, req);
    assert_eq!(got.summary.request_name, "Login");
    assert_eq!(h.count().unwrap(), 1);
}

#[test]
fn ac01_e_newer_user_version_is_too_new_and_file_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.sqlite");
    newer_db(&path, 99);
    let before = fs::read(&path).unwrap();
    let err = match History::open(&path) {
        Ok(_) => panic!("a version 99 database opened"),
        Err(e) => e,
    };
    assert_eq!(err.code(), "history.too_new");
    assert_eq!(fs::read(&path).unwrap(), before, "file changed");
}

#[test]
fn ac01_f_memory_store_has_the_same_schema() {
    let h = History::memory().unwrap();
    let (ws, req) = (Id::new(), Id::new());
    let now = now_ms();
    let e = entry(ws, req, "Me", "http://h/me", now);
    let id = e.id;
    let summary = h.insert(e, &limits(), now).unwrap();
    assert_eq!(summary.id, id);
    assert_eq!(h.get(id).unwrap().unwrap().summary.url, "http://h/me");
    assert_eq!(h.list(ws, &query(Some("/me"))).unwrap().entries.len(), 1);
    assert_eq!(h.stats(ws).unwrap().entries, 1);
}
