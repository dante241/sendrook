//! Bruno `@file(...)` paths that leave the collection get the same
//! `import.file_outside_workspace` warning the Postman importer gives.
//!
//! Clause map (contract: code and args as Postman's existing warning —
//! `import.file_outside_workspace` with `location` and `path`):
//! - `body:file` with an absolute path → one warning, `path` = that path, `location` set
//! - `body:file` with a `..` component → one warning, `path` = that path
//! - `body:multipart-form` `@file(...)` absolute / `..` / Windows drive → one warning each
//! - multipart `@file(a|b)` checks every path, warns only for the escaping one
//! - a relative path inside the collection → no warning (body:file and multipart)

use crate::bruno_support;

use bruno_support as s;
use sendrook_import::Imported;

const CODE: &str = "import.file_outside_workspace";

fn file_body(path: &str) -> Imported {
    s::import(&s::with_body(
        "file",
        "file",
        &[&format!("file: @file({path})")],
    ))
}

fn multipart(path: &str) -> Imported {
    let rows = ["note: hi".to_owned(), format!("avatar: @file({path})")];
    let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
    s::import(&s::with_body("multipartForm", "multipart-form", &rows))
}

/// Exactly one outside-workspace warning, carrying `path` and a non-empty `location`.
fn assert_one_warning(imported: &Imported, path: &str) {
    let warned = s::warnings(imported, CODE);
    assert_eq!(warned.len(), 1, "{:?}", imported.warnings);
    assert_eq!(s::arg(warned[0], "path"), path);
    assert!(!s::arg(warned[0], "location").is_empty(), "{:?}", warned[0]);
}

#[test]
fn file_body_with_absolute_path_warns() {
    let path = "/Users/x/.ssh/id_rsa";
    assert_one_warning(&file_body(path), path);
}

#[test]
fn file_body_with_parent_dir_warns() {
    let path = "../../secret.bin";
    assert_one_warning(&file_body(path), path);
}

#[test]
fn multipart_file_with_absolute_path_warns() {
    let path = "/etc/passwd";
    assert_one_warning(&multipart(path), path);
}

#[test]
fn multipart_file_with_parent_dir_warns() {
    let path = "files/../../secret.txt";
    assert_one_warning(&multipart(path), path);
}

#[test]
fn multipart_file_with_windows_drive_path_warns() {
    let path = r"C:\Users\x\key.pem";
    assert_one_warning(&multipart(path), path);
}

#[test]
fn multipart_multi_path_warns_only_for_the_escaping_one() {
    let imported = multipart("files/a.png|../b.png");
    assert_one_warning(&imported, "../b.png");
}

#[test]
fn relative_paths_inside_the_collection_do_not_warn() {
    for imported in [file_body("files/a.bin"), multipart("files/a.png")] {
        assert!(
            s::warnings(&imported, CODE).is_empty(),
            "{:?}",
            imported.warnings
        );
    }
}
