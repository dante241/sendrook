use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use super::*;
use crate::TrashBin;

const TEXT: &str = "openapi: 3.1.0\ninfo:\n  title: x\n  version: 1.0.0\npaths: {}\n";

fn workspace() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

fn put(root: &Path, rel: &str, bytes: &[u8]) {
    let p = root.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, bytes).unwrap();
}

fn paths(root: &Path) -> Vec<String> {
    list_specs(root)
        .unwrap()
        .into_iter()
        .map(|f| f.path)
        .collect()
}

fn is_revision(r: &str) -> bool {
    r.len() == 16 && r.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn tmp_files(dir: &Path) -> Vec<String> {
    fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with(".tmp"))
        .collect()
}

/// Moves trashed files into its own directory.
struct DirBin(PathBuf, Mutex<Vec<PathBuf>>);

impl TrashBin for DirBin {
    fn trash(&self, paths: &[PathBuf]) -> io::Result<()> {
        for p in paths {
            fs::rename(p, self.0.join(p.file_name().unwrap()))?;
            self.1.lock().unwrap().push(p.clone());
        }
        Ok(())
    }
}

#[test]
fn ac03_a_list_is_sorted_and_skips_hidden_tmp_and_other_extensions() {
    let ws = workspace();
    let root = ws.path();
    put(root, "specs/users.openapi.yaml", TEXT.as_bytes());
    put(root, "specs/pets.yaml", TEXT.as_bytes());
    put(root, "specs/sub/old.json", br#"{"swagger": "2.0"}"#);
    put(root, "specs/notes.txt", b"notes");
    put(root, "specs/.hidden.yaml", TEXT.as_bytes());
    put(root, "specs/.tmp123.yaml", TEXT.as_bytes());
    put(root, "specs/readme.yaml", b"title: x\n");
    let list = list_specs(root).unwrap();
    let got: Vec<&str> = list.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(
        got,
        [
            "specs/pets.yaml",
            "specs/readme.yaml",
            "specs/sub/old.json",
            "specs/users.openapi.yaml",
        ]
    );
    for f in &list {
        assert_eq!(f.bytes, fs::metadata(root.join(&f.path)).unwrap().len());
    }
}

#[test]
fn ac03_d_read_returns_file_bytes_and_their_revision() {
    let ws = workspace();
    let root = ws.path();
    put(root, "specs/pets.yaml", TEXT.as_bytes());
    let (text, revision) = read_spec(root, "specs/pets.yaml").unwrap();
    assert_eq!(
        text.as_bytes(),
        fs::read(root.join("specs/pets.yaml")).unwrap()
    );
    assert!(is_revision(&revision), "{revision}");
    assert_eq!(revision, spec_revision(TEXT.as_bytes()));
}

#[test]
fn ac03_e_no_specs_dir_lists_nothing() {
    let ws = workspace();
    assert_eq!(list_specs(ws.path()).unwrap(), vec![]);
}

#[test]
fn ac03_f_paths_outside_specs_are_invalid() {
    let ws = workspace();
    let root = ws.path().join("ws");
    put(&root, "specs/pets.yaml", TEXT.as_bytes());
    put(&root, "collections/a.yaml", TEXT.as_bytes());
    put(&root, "x.yaml", TEXT.as_bytes());
    put(ws.path(), "sendrook.yaml", TEXT.as_bytes());
    for path in [
        "../sendrook.yaml",
        "/etc/hosts",
        "specs/../x.yaml",
        "collections/a.yaml",
    ] {
        match read_spec(&root, path) {
            Err(WorkspaceError::SpecPathInvalid { path: p }) => assert_eq!(p, path),
            other => panic!("{path}: {other:?}"),
        }
    }
}

#[cfg(unix)]
#[test]
fn ac03_g_symlink_out_of_root_is_invalid_and_not_listed() {
    let ws = workspace();
    let root = ws.path().join("ws");
    put(&root, "specs/pets.yaml", TEXT.as_bytes());
    put(ws.path(), "outside.yaml", TEXT.as_bytes());
    std::os::unix::fs::symlink(ws.path().join("outside.yaml"), root.join("specs/out.yaml"))
        .unwrap();
    match read_spec(&root, "specs/out.yaml") {
        Err(WorkspaceError::SpecPathInvalid { path }) => assert_eq!(path, "specs/out.yaml"),
        other => panic!("{other:?}"),
    }
    assert_eq!(paths(&root), ["specs/pets.yaml"]);
}

#[test]
fn ac03_h_missing_spec_is_not_found() {
    let ws = workspace();
    put(ws.path(), "specs/pets.yaml", TEXT.as_bytes());
    match read_spec(ws.path(), "specs/missing.yaml") {
        Err(WorkspaceError::SpecNotFound { path }) => assert_eq!(path, "specs/missing.yaml"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn ac03_i_too_large_and_not_utf8_are_refused() {
    let ws = workspace();
    let root = ws.path();
    put(root, "specs/big.yaml", b"");
    fs::File::options()
        .write(true)
        .open(root.join("specs/big.yaml"))
        .unwrap()
        .set_len(SPEC_FILE_LIMIT + 1)
        .unwrap();
    match read_spec(root, "specs/big.yaml") {
        Err(WorkspaceError::SpecTooLarge { bytes, max }) => {
            assert_eq!((bytes, max), (SPEC_FILE_LIMIT + 1, SPEC_FILE_LIMIT));
        }
        other => panic!("{other:?}"),
    }
    put(root, "specs/bad.yaml", b"title: \xff\xfe\n");
    match read_spec(root, "specs/bad.yaml") {
        Err(WorkspaceError::SpecNotUtf8 { path }) => assert_eq!(path, "specs/bad.yaml"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn ac03_j_not_utf8_and_too_large_files_are_still_listed() {
    let ws = workspace();
    let root = ws.path();
    let bad = b"title: \xff\xfe\n";
    put(root, "specs/bad.yaml", bad);
    put(root, "specs/big.yaml", b"");
    fs::File::options()
        .write(true)
        .open(root.join("specs/big.yaml"))
        .unwrap()
        .set_len(SPEC_FILE_LIMIT + 1)
        .unwrap();
    let list = list_specs(root).unwrap();
    assert_eq!(
        list,
        [
            SpecFile {
                path: "specs/bad.yaml".into(),
                bytes: bad.len() as u64,
            },
            SpecFile {
                path: "specs/big.yaml".into(),
                bytes: SPEC_FILE_LIMIT + 1,
            },
        ]
    );
    assert!(is_revision(&spec_revision(bad)));
    assert_ne!(spec_revision(bad), spec_revision(TEXT.as_bytes()));
}

#[test]
fn ac04_a_save_writes_text_atomically_with_a_new_revision() {
    let ws = workspace();
    let root = ws.path();
    put(root, "specs/pets.yaml", TEXT.as_bytes());
    let (_, old) = read_spec(root, "specs/pets.yaml").unwrap();
    let text2 = format!("{TEXT}# more\n");
    let new = write_spec(root, "specs/pets.yaml", &text2, Some(&old)).unwrap();
    assert_ne!(new, old);
    assert!(is_revision(&new), "{new}");
    assert_eq!(
        fs::read(root.join("specs/pets.yaml")).unwrap(),
        text2.as_bytes()
    );
    assert_eq!(read_spec(root, "specs/pets.yaml").unwrap(), (text2, new));
    assert_eq!(tmp_files(&root.join("specs")), Vec::<String>::new());
}

#[test]
fn ac04_b_save_keeps_comments_key_order_and_anchors() {
    let ws = workspace();
    let root = ws.path();
    put(root, "specs/pets.yaml", TEXT.as_bytes());
    let (_, rev) = read_spec(root, "specs/pets.yaml").unwrap();
    let text2 = "# keep me\nzeta: &a 1\nalpha: *a\nopenapi: 3.1.0 # trailing\n";
    write_spec(root, "specs/pets.yaml", text2, Some(&rev)).unwrap();
    assert_eq!(
        fs::read(root.join("specs/pets.yaml")).unwrap(),
        text2.as_bytes()
    );
}

#[test]
fn ac04_c_save_over_an_outside_change_is_refused() {
    let ws = workspace();
    let root = ws.path();
    put(root, "specs/pets.yaml", TEXT.as_bytes());
    let (_, rev) = read_spec(root, "specs/pets.yaml").unwrap();
    put(root, "specs/pets.yaml", b"changed: outside\n");
    match write_spec(root, "specs/pets.yaml", "mine: 1\n", Some(&rev)) {
        Err(WorkspaceError::SpecChangedOnDisk { path }) => assert_eq!(path, "specs/pets.yaml"),
        other => panic!("{other:?}"),
    }
    assert_eq!(
        fs::read(root.join("specs/pets.yaml")).unwrap(),
        b"changed: outside\n"
    );
}

#[test]
fn ac04_d_save_without_revision_overwrites() {
    let ws = workspace();
    let root = ws.path();
    put(root, "specs/pets.yaml", TEXT.as_bytes());
    put(root, "specs/pets.yaml", b"changed: outside\n");
    let rev = write_spec(root, "specs/pets.yaml", "mine: 1\n", None).unwrap();
    assert_eq!(
        fs::read(root.join("specs/pets.yaml")).unwrap(),
        b"mine: 1\n"
    );
    assert_eq!(rev, spec_revision(b"mine: 1\n"));
}

#[test]
fn ac04_f_create_slugs_the_name_and_dedups() {
    let ws = workspace();
    let root = ws.path();
    let first = create_spec(root, "Users API", TEXT).unwrap();
    assert_eq!(first, "specs/users-api.yaml");
    let second = create_spec(root, "Users API", TEXT).unwrap();
    assert_eq!(second, "specs/users-api-2.yaml");
    for p in [&first, &second] {
        assert_eq!(fs::read(root.join(p)).unwrap(), TEXT.as_bytes());
    }
    // Sorted by path: `-` sorts before `.`.
    assert_eq!(paths(root), [second, first]);
}

#[test]
fn ac04_g_rename_keeps_the_extension() {
    let ws = workspace();
    let root = ws.path();
    let path = create_spec(root, "Users API", TEXT).unwrap();
    let renamed = rename_spec(root, &path, "Accounts").unwrap();
    assert_eq!(renamed, "specs/accounts.yaml");
    assert_eq!(fs::read(root.join(&renamed)).unwrap(), TEXT.as_bytes());
    assert_eq!(paths(root), [renamed]);

    put(root, "specs/users.openapi.yaml", TEXT.as_bytes());
    match rename_spec(root, "specs/users.openapi.yaml", "Accounts") {
        Err(WorkspaceError::SpecExists { path }) => assert_eq!(path, "specs/accounts.yaml"),
        other => panic!("{other:?}"),
    }
    fs::remove_file(root.join("specs/accounts.yaml")).unwrap();
    assert_eq!(
        rename_spec(root, "specs/users.openapi.yaml", "Accounts").unwrap(),
        "specs/accounts.yaml"
    );
    match rename_spec(root, "specs/missing.yaml", "Other") {
        Err(WorkspaceError::SpecNotFound { path }) => assert_eq!(path, "specs/missing.yaml"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn ac04_h_trash_moves_the_spec_out_of_specs() {
    let ws = workspace();
    let root = ws.path().join("ws");
    let bin_dir = ws.path().join("bin");
    fs::create_dir_all(&bin_dir).unwrap();
    put(&root, "specs/pets.yaml", TEXT.as_bytes());
    put(&root, "specs/users.yaml", TEXT.as_bytes());
    let bin = DirBin(bin_dir.clone(), Mutex::new(vec![]));
    trash_spec(&root, "specs/pets.yaml", Some(&bin)).unwrap();
    assert!(!root.join("specs/pets.yaml").exists());
    assert_eq!(
        fs::read(bin_dir.join("pets.yaml")).unwrap(),
        TEXT.as_bytes()
    );
    assert_eq!(bin.1.lock().unwrap().len(), 1);
    assert_eq!(paths(&root), ["specs/users.yaml"]);
}

#[test]
fn ac04_i_bad_names_are_invalid_for_create_and_rename() {
    let ws = workspace();
    let root = ws.path();
    put(root, "specs/pets.yaml", TEXT.as_bytes());
    for name in ["", "  ", "../x", "a/b", "a\\b", "a\u{7}b"] {
        match create_spec(root, name, TEXT) {
            Err(WorkspaceError::SpecPathInvalid { path }) => assert_eq!(path, name),
            other => panic!("create {name:?}: {other:?}"),
        }
        match rename_spec(root, "specs/pets.yaml", name) {
            Err(WorkspaceError::SpecPathInvalid { path }) => assert_eq!(path, name),
            other => panic!("rename {name:?}: {other:?}"),
        }
    }
    assert_eq!(paths(root), ["specs/pets.yaml"]);
}

#[test]
fn ac04_d_save_without_revision_recreates_a_spec_deleted_outside() {
    let ws = workspace();
    let root = ws.path();
    put(root, "specs/pets.yaml", TEXT.as_bytes());
    fs::remove_dir_all(root.join("specs")).unwrap();
    match write_spec(
        root,
        "specs/pets.yaml",
        "mine: 1\n",
        Some(&spec_revision(TEXT.as_bytes())),
    ) {
        Err(WorkspaceError::SpecNotFound { path }) => assert_eq!(path, "specs/pets.yaml"),
        other => panic!("{other:?}"),
    }
    let rev = write_spec(root, "specs/pets.yaml", "mine: 1\n", None).unwrap();
    assert_eq!(rev, spec_revision(b"mine: 1\n"));
    let rev = write_spec(root, "specs/team/users.yaml", "mine: 2\n", None).unwrap();
    assert_eq!(rev, spec_revision(b"mine: 2\n"));
    assert_eq!(read_spec(root, "specs/pets.yaml").unwrap().0, "mine: 1\n");
    assert_eq!(
        read_spec(root, "specs/team/users.yaml").unwrap().0,
        "mine: 2\n"
    );
    assert_eq!(paths(root), ["specs/pets.yaml", "specs/team/users.yaml"]);
    match write_spec(root, "specs/../x.yaml", "mine: 3\n", None) {
        Err(WorkspaceError::SpecPathInvalid { path }) => assert_eq!(path, "specs/../x.yaml"),
        other => panic!("{other:?}"),
    }
}

#[cfg(unix)]
fn assert_invalid<T: std::fmt::Debug>(got: Result<T, WorkspaceError>) {
    assert!(
        matches!(got, Err(WorkspaceError::SpecPathInvalid { .. })),
        "{got:?}"
    );
}

#[cfg(unix)]
#[test]
fn ac03_g_specs_folder_symlinked_out_of_root_is_refused_by_every_op() {
    let ws = workspace();
    let root = ws.path().join("ws");
    let outside = ws.path().join("outside");
    put(&outside, "secret.yaml", TEXT.as_bytes());
    fs::create_dir_all(&root).unwrap();
    std::os::unix::fs::symlink(&outside, root.join("specs")).unwrap();
    let rev = spec_revision(TEXT.as_bytes());

    assert_eq!(list_specs(&root).unwrap(), []);
    assert_invalid(read_spec(&root, "specs/secret.yaml"));
    assert_invalid(write_spec(&root, "specs/secret.yaml", "x: 1\n", Some(&rev)));
    assert_invalid(write_spec(&root, "specs/secret.yaml", "x: 1\n", None));
    assert_invalid(write_spec(&root, "specs/new.yaml", "x: 1\n", None));
    assert_invalid(write_spec(&root, "specs/deep/new.yaml", "x: 1\n", None));
    assert_invalid(create_spec(&root, "Pwn", TEXT));
    assert_invalid(rename_spec(&root, "specs/secret.yaml", "Moved"));
    assert_invalid(trash_spec(&root, "specs/secret.yaml", None));

    let mut left: Vec<String> = fs::read_dir(&outside)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    left.sort();
    assert_eq!(left, ["secret.yaml"]);
    assert_eq!(
        fs::read(outside.join("secret.yaml")).unwrap(),
        TEXT.as_bytes()
    );
}

#[cfg(unix)]
#[test]
fn ac03_g_sub_folder_symlinked_out_of_root_is_refused() {
    let ws = workspace();
    let root = ws.path().join("ws");
    let outside = ws.path().join("outside");
    put(&outside, "secret.yaml", TEXT.as_bytes());
    put(&root, "specs/pets.yaml", TEXT.as_bytes());
    std::os::unix::fs::symlink(&outside, root.join("specs/sub")).unwrap();

    assert_invalid(read_spec(&root, "specs/sub/secret.yaml"));
    assert_invalid(write_spec(&root, "specs/sub/secret.yaml", "x: 1\n", None));
    assert_invalid(write_spec(&root, "specs/sub/deep/new.yaml", "x: 1\n", None));
    assert_invalid(trash_spec(&root, "specs/sub/secret.yaml", None));
    assert_eq!(paths(&root), ["specs/pets.yaml"]);
    assert!(!outside.join("deep").exists());
    assert_eq!(
        fs::read(outside.join("secret.yaml")).unwrap(),
        TEXT.as_bytes()
    );
}

#[cfg(unix)]
#[test]
fn ac04_h_trash_of_a_symlinked_spec_removes_the_link_not_its_target() {
    let ws = workspace();
    let root = ws.path().join("ws");
    let bin_dir = ws.path().join("bin");
    fs::create_dir_all(&bin_dir).unwrap();
    put(&root, "shared/pets.yaml", TEXT.as_bytes());
    fs::create_dir_all(root.join("specs")).unwrap();
    for link in ["specs/a.yaml", "specs/b.yaml"] {
        std::os::unix::fs::symlink(root.join("shared/pets.yaml"), root.join(link)).unwrap();
    }
    assert_eq!(paths(&root), ["specs/a.yaml", "specs/b.yaml"]);

    let bin = DirBin(bin_dir.clone(), Mutex::new(vec![]));
    trash_spec(&root, "specs/a.yaml", Some(&bin)).unwrap();
    assert!(
        bin_dir
            .join("a.yaml")
            .symlink_metadata()
            .unwrap()
            .is_symlink()
    );
    trash_spec(&root, "specs/b.yaml", None).unwrap();

    assert_eq!(paths(&root), Vec::<String>::new());
    assert!(root.join("specs/b.yaml").symlink_metadata().is_err());
    assert_eq!(
        fs::read(root.join("shared/pets.yaml")).unwrap(),
        TEXT.as_bytes()
    );
}

#[test]
fn ac03_a_is_spec_file_is_the_list_rule() {
    for yes in [
        "specs/a.yaml",
        "specs/a.yml",
        "specs/sub/a.json",
        "specs/a.openapi.yaml",
    ] {
        assert!(is_spec_file(yes), "{yes}");
    }
    for no in [
        "specs/a.txt",
        "specs/yaml",
        "specs/.a.yaml",
        "specs/.git/a.yaml",
        "specs/.tmpX.yaml",
        "specs//a.yaml",
        "other/a.yaml",
        "specsx/a.yaml",
        "a.yaml",
    ] {
        assert!(!is_spec_file(no), "{no}");
    }
}
