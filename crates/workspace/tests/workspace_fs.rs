//! Workspace layout on disk: create, save, rename/delete, load order, errors.

mod common;

use std::fs;
use std::path::Path;

use common::{changed, collection, folder_item, req_item, request, snapshot};
use sendrook_model::{Body, Id, Item, RawLang, Workspace};
use sendrook_workspace::{MANIFEST, Opened, create, open, read_request_file, save};

const AUTH_DIR: &str = "collections/users-service/auth";

/// Sample tree: "Demo" → collection "Users Service" → folder "Auth" → given requests.
fn demo(dir: &Path, requests: Vec<Item>) -> Opened {
    let mut o = create(dir, "Demo").unwrap();
    o.workspace.collections.push(collection(
        "Users Service",
        vec![folder_item("Auth", requests)],
    ));
    save(&o.workspace, dir, &mut o.file_index).unwrap();
    o
}

fn auth_items(ws: &Workspace) -> &Vec<Item> {
    match &ws.collections[0].items[0] {
        Item::Folder(f) => &f.items,
        Item::Request(_) => panic!("expected folder Auth"),
    }
}

fn auth_items_mut(ws: &mut Workspace) -> &mut Vec<Item> {
    match &mut ws.collections[0].items[0] {
        Item::Folder(f) => &mut f.items,
        Item::Request(_) => panic!("expected folder Auth"),
    }
}

fn item_id(item: &Item) -> Id {
    match item {
        Item::Folder(f) => f.id,
        Item::Request(r) => r.id,
    }
}

fn ids(items: &[Item]) -> Vec<Id> {
    items.iter().map(item_id).collect()
}

fn auth_path(dir: &Path, file: &str) -> std::path::PathBuf {
    dir.join("collections")
        .join("users-service")
        .join("auth")
        .join(file)
}

/// Opens a workspace and requires success (Opened is not required to be Debug).
fn open_ok(dir: &Path) -> Opened {
    match open(dir) {
        Ok(o) => o,
        Err(e) => panic!("open failed: [{}] {e}", e.code()),
    }
}

// ---------------------------------------------------------------- create + layout

#[test]
fn ac01_create_and_save_writes_expected_layout() {
    let dir = tempfile::tempdir().unwrap();
    let saved = demo(dir.path(), vec![req_item("Login")]);

    let files: Vec<String> = snapshot(dir.path()).into_keys().collect();
    assert_eq!(
        files,
        vec![
            ".gitignore".to_string(),
            "collections/users-service/_collection.yaml".to_string(),
            format!("{AUTH_DIR}/_folder.yaml"),
            format!("{AUTH_DIR}/login.req.yaml"),
            MANIFEST.to_string(),
        ],
        "exact file set (also proves no leftover temp files)"
    );
    assert_eq!(MANIFEST, "sendrook.yaml");

    let manifest = fs::read_to_string(dir.path().join(MANIFEST)).unwrap();
    assert!(
        manifest.lines().any(|l| l.trim() == "format_version: 1"),
        "manifest:\n{manifest}"
    );
    let gitignore = fs::read_to_string(dir.path().join(".gitignore")).unwrap();
    assert!(
        gitignore.lines().any(|l| l.trim() == ".sendrook/"),
        ".gitignore:\n{gitignore}"
    );

    let opened = open_ok(dir.path());
    assert_eq!(opened.workspace, saved.workspace);
    assert!(!opened.read_only);
    assert!(opened.warnings.is_empty(), "{:?}", opened.warnings);
}

#[test]
fn ac01_slug_edge_cases_give_distinct_safe_files() {
    let names = [
        "List",
        "List",
        "List 2",
        "Đăng nhập",
        "登录",
        "!!!",
        "CON",
        "API",
        "api",
    ];
    let dir = tempfile::tempdir().unwrap();
    let saved = demo(dir.path(), names.iter().map(|n| req_item(n)).collect());

    let mut stems = Vec::new();
    let mut by_id = std::collections::HashMap::new();
    for entry in fs::read_dir(auth_path(dir.path(), "")).unwrap() {
        let path = entry.unwrap().path();
        let file = path.file_name().unwrap().to_str().unwrap().to_string();
        let Some(stem) = file.strip_suffix(".req.yaml") else {
            continue;
        };
        let stem = stem.to_string();
        assert!(!stem.is_empty(), "empty slug: {file}");
        assert!(
            stem.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'),
            "slug not [a-z0-9-]: {file}"
        );
        let r = read_request_file(&path).unwrap();
        by_id.insert(r.id, (r.name, stem.clone()));
        stems.push(stem);
    }
    assert_eq!(stems.len(), names.len(), "one file per request: {stems:?}");
    let mut lower: Vec<String> = stems.iter().map(|s| s.to_lowercase()).collect();
    lower.sort();
    lower.dedup();
    assert_eq!(
        lower.len(),
        names.len(),
        "case-insensitive collision: {stems:?}"
    );

    const RESERVED: [&str; 22] = [
        "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
        "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
    ];
    for stem in &stems {
        assert!(
            !RESERVED.contains(&stem.to_lowercase().as_str()),
            "Windows reserved name: {stem}"
        );
    }

    // Every saved request maps to exactly one file; check the named ones.
    for item in auth_items(&saved.workspace) {
        let Item::Request(r) = item else {
            unreachable!()
        };
        let (name, stem) = by_id.get(&r.id).expect("request has a file");
        assert_eq!(name, &r.name);
        if r.name == "Đăng nhập" {
            assert_eq!(stem, "dang-nhap");
        }
    }

    let opened = open_ok(dir.path());
    assert_eq!(opened.workspace, saved.workspace);
}

// ---------------------------------------------------------------- save on disk

fn rich_workspace(dir: &Path) -> Opened {
    let mut o = create(dir, "Demo").unwrap();
    let mut raw = request("Create user");
    raw.method = "POST".into();
    raw.body = Body::raw(RawLang::Json, "a\nb");
    o.workspace.collections.push(collection(
        "Users Service",
        vec![
            folder_item(
                "Auth",
                vec![
                    req_item("Login"),
                    folder_item("Nested", vec![req_item("Deep")]),
                ],
            ),
            Item::Request(raw),
            req_item("List users"),
        ],
    ));
    o.workspace
        .collections
        .push(collection("Billing", vec![req_item("Invoices")]));
    save(&o.workspace, dir, &mut o.file_index).unwrap();
    o
}

#[test]
fn ac02_open_then_save_is_byte_identical() {
    let dir = tempfile::tempdir().unwrap();
    let saved = rich_workspace(dir.path());
    let before = snapshot(dir.path());
    for (path, bytes) in &before {
        assert!(bytes.ends_with(b"\n"), "{path} must end with LF");
        assert!(!bytes.contains(&b'\r'), "{path} must not contain CR");
    }

    let mut opened = open_ok(dir.path());
    assert_eq!(opened.workspace, saved.workspace);
    save(&opened.workspace, dir.path(), &mut opened.file_index).unwrap();

    let after = snapshot(dir.path());
    assert_eq!(changed(&before, &after), Vec::<String>::new());
}

#[test]
fn ac02_unknown_key_in_request_file_survives_save() {
    let dir = tempfile::tempdir().unwrap();
    demo(dir.path(), vec![req_item("Login")]);
    let login = auth_path(dir.path(), "login.req.yaml");
    let mut text = fs::read_to_string(&login).unwrap();
    text.push_str("x-custom: 1\n");
    fs::write(&login, &text).unwrap();

    let mut opened = open_ok(dir.path());
    // Change something else in the same file so it really gets rewritten.
    let Item::Request(r) = &mut auth_items_mut(&mut opened.workspace)[0] else {
        unreachable!()
    };
    r.url = "http://127.0.0.1:1/changed".into();
    save(&opened.workspace, dir.path(), &mut opened.file_index).unwrap();

    let after = fs::read_to_string(&login).unwrap();
    assert!(
        after.contains("/changed"),
        "file was not rewritten:\n{after}"
    );
    assert!(
        after.lines().any(|l| l == "x-custom: 1"),
        "x-custom lost:\n{after}"
    );
}

#[test]
fn ac02_newer_format_version_opens_read_only_and_refuses_save() {
    let dir = tempfile::tempdir().unwrap();
    demo(dir.path(), vec![req_item("Login")]);
    let manifest = dir.path().join(MANIFEST);
    let text = fs::read_to_string(&manifest).unwrap();
    assert!(text.contains("format_version: 1"));
    fs::write(
        &manifest,
        text.replace(
            "format_version: 1",
            &format!(
                "format_version: {}",
                sendrook_model::CURRENT_FORMAT_VERSION + 1
            ),
        ),
    )
    .unwrap();
    let before = snapshot(dir.path());

    let mut opened = open_ok(dir.path());
    assert!(opened.read_only);

    let Item::Request(r) = &mut auth_items_mut(&mut opened.workspace)[0] else {
        unreachable!()
    };
    r.name = "Sign in".into();
    let err = save(&opened.workspace, dir.path(), &mut opened.file_index)
        .expect_err("save must fail on newer format");
    assert_eq!(err.code(), "workspace.format_too_new");
    assert_eq!(
        changed(&before, &snapshot(dir.path())),
        Vec::<String>::new()
    );
}

#[test]
fn ac02_save_leaves_no_temp_files() {
    let dir = tempfile::tempdir().unwrap();
    let mut o = demo(dir.path(), vec![req_item("Login"), req_item("Logout")]);
    let Item::Request(r) = &mut auth_items_mut(&mut o.workspace)[0] else {
        unreachable!()
    };
    r.url = "http://127.0.0.1:1/other".into();
    save(&o.workspace, dir.path(), &mut o.file_index).unwrap();

    let files: Vec<String> = snapshot(dir.path()).into_keys().collect();
    assert_eq!(
        files,
        vec![
            ".gitignore".to_string(),
            "collections/users-service/_collection.yaml".to_string(),
            format!("{AUTH_DIR}/_folder.yaml"),
            format!("{AUTH_DIR}/login.req.yaml"),
            format!("{AUTH_DIR}/logout.req.yaml"),
            MANIFEST.to_string(),
        ]
    );
}

// ---------------------------------------------------------------- open, order, errors

#[test]
fn ac03_reorder_changes_only_folder_file() {
    let dir = tempfile::tempdir().unwrap();
    let mut o = demo(
        dir.path(),
        vec![req_item("a"), req_item("b"), req_item("c")],
    );
    let before = snapshot(dir.path());

    let items = auth_items_mut(&mut o.workspace);
    items.rotate_right(1); // [c, a, b]
    let want = ids(items);
    save(&o.workspace, dir.path(), &mut o.file_index).unwrap();

    let after = snapshot(dir.path());
    assert_eq!(
        changed(&before, &after),
        vec![format!("{AUTH_DIR}/_folder.yaml")]
    );
    let opened = open_ok(dir.path());
    assert_eq!(ids(auth_items(&opened.workspace)), want);
    assert_eq!(opened.workspace, o.workspace);
}

#[test]
fn ac03_reorder_same_named_requests_changes_only_folder_file() {
    let dir = tempfile::tempdir().unwrap();
    let mut o = demo(dir.path(), vec![req_item("List"), req_item("List")]);
    let before = snapshot(dir.path());

    let items = auth_items_mut(&mut o.workspace);
    items.swap(0, 1);
    let want = ids(items);
    save(&o.workspace, dir.path(), &mut o.file_index).unwrap();

    let after = snapshot(dir.path());
    assert_eq!(
        changed(&before, &after),
        vec![format!("{AUTH_DIR}/_folder.yaml")]
    );
    let opened = open_ok(dir.path());
    assert_eq!(ids(auth_items(&opened.workspace)), want);
}

#[test]
fn ac03_rename_moves_file_and_keeps_id() {
    let dir = tempfile::tempdir().unwrap();
    let mut o = demo(dir.path(), vec![req_item("Login")]);
    let Item::Request(r) = &mut auth_items_mut(&mut o.workspace)[0] else {
        unreachable!()
    };
    r.name = "Sign in".into();
    let id = r.id;
    save(&o.workspace, dir.path(), &mut o.file_index).unwrap();

    assert!(!auth_path(dir.path(), "login.req.yaml").exists());
    let moved = read_request_file(&auth_path(dir.path(), "sign-in.req.yaml")).unwrap();
    assert_eq!(moved.id, id);
    assert_eq!(moved.name, "Sign in");
    assert_eq!(open_ok(dir.path()).workspace, o.workspace);
}

#[test]
fn ac03_removed_request_file_is_deleted() {
    let dir = tempfile::tempdir().unwrap();
    let mut o = demo(dir.path(), vec![req_item("Login"), req_item("Logout")]);
    auth_items_mut(&mut o.workspace).remove(1);
    save(&o.workspace, dir.path(), &mut o.file_index).unwrap();

    assert!(auth_path(dir.path(), "login.req.yaml").exists());
    assert!(!auth_path(dir.path(), "logout.req.yaml").exists());
    assert_eq!(open_ok(dir.path()).workspace, o.workspace);
}

#[test]
fn ac03_hand_added_file_not_in_order_is_appended_last() {
    let dir = tempfile::tempdir().unwrap();
    let o = demo(dir.path(), vec![req_item("Login"), req_item("Logout")]);
    let Item::Request(login) = &auth_items(&o.workspace)[0] else {
        unreachable!()
    };
    let new_id = Id::new();
    let text = fs::read_to_string(auth_path(dir.path(), "login.req.yaml"))
        .unwrap()
        .replace(&login.id.to_string(), &new_id.to_string());
    fs::write(auth_path(dir.path(), "z.req.yaml"), text).unwrap();

    let opened = open_ok(dir.path());
    let got = ids(auth_items(&opened.workspace));
    let mut want = ids(auth_items(&o.workspace));
    want.push(new_id);
    assert_eq!(got, want);
}

#[test]
fn ac03_order_entry_without_file_is_skipped_with_one_warning() {
    let dir = tempfile::tempdir().unwrap();
    let o = demo(dir.path(), vec![req_item("Login"), req_item("Logout")]);
    fs::remove_file(auth_path(dir.path(), "login.req.yaml")).unwrap();

    let opened = open_ok(dir.path());
    assert_eq!(opened.warnings.len(), 1, "{:?}", opened.warnings);
    assert_eq!(
        ids(auth_items(&opened.workspace)),
        vec![item_id(&auth_items(&o.workspace)[1])]
    );
}

#[test]
fn ac03_duplicate_id_keeps_first_with_one_warning() {
    let dir = tempfile::tempdir().unwrap();
    let o = demo(dir.path(), vec![req_item("Login"), req_item("Logout")]);
    let text = fs::read_to_string(auth_path(dir.path(), "login.req.yaml"))
        .unwrap()
        .replace("Login", "Dupe");
    fs::write(auth_path(dir.path(), "zz-dupe.req.yaml"), text).unwrap();

    let opened = open_ok(dir.path());
    assert_eq!(opened.warnings.len(), 1, "{:?}", opened.warnings);
    let items = auth_items(&opened.workspace);
    assert_eq!(ids(items), ids(auth_items(&o.workspace)));
    let Item::Request(kept) = &items[0] else {
        unreachable!()
    };
    assert_eq!(kept.name, "Login");
}

#[test]
fn ac03_broken_yaml_is_parse_error_with_path_and_line() {
    let dir = tempfile::tempdir().unwrap();
    demo(dir.path(), vec![req_item("Login")]);
    let login = auth_path(dir.path(), "login.req.yaml");
    // Syntax error confined to line 3 (`GET: x` — mapping value not allowed here).
    let text = format!("id: {}\nname: b\nmethod: GET: x\nurl: y\n", Id::new());
    fs::write(&login, text).unwrap();

    let check = |err_code: &str, msg: String| {
        assert_eq!(err_code, "workspace.parse", "{msg}");
        assert!(msg.contains("login.req.yaml"), "no file path: {msg}");
        let rest = msg
            .replace(&login.display().to_string(), "")
            .replace("login.req.yaml", "");
        assert!(
            rest.split(|c: char| !c.is_ascii_digit()).any(|n| n == "3"),
            "no line number: {msg}"
        );
    };

    let err = open(dir.path()).expect_err("open must fail");
    check(err.code(), err.to_string());
    let err = read_request_file(&login).expect_err("read must fail");
    check(err.code(), err.to_string());
}

#[test]
fn hand_added_file_with_case_only_slug_difference_is_renamed() {
    let dir = tempfile::tempdir().unwrap();
    let o = demo(dir.path(), vec![req_item("Logout")]);
    let Item::Request(logout) = &auth_items(&o.workspace)[0] else {
        unreachable!()
    };
    let id = Id::new();
    let text = fs::read_to_string(auth_path(dir.path(), "logout.req.yaml"))
        .unwrap()
        .replace(&logout.id.to_string(), &id.to_string())
        .replace("Logout", "Login");
    fs::write(auth_path(dir.path(), "Login.req.yaml"), text).unwrap();

    let mut opened = open_ok(dir.path());
    assert!(opened.warnings.is_empty(), "{:?}", opened.warnings);
    save(&opened.workspace, dir.path(), &mut opened.file_index).unwrap();

    let names: Vec<String> = fs::read_dir(auth_path(dir.path(), ""))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.to_lowercase() == "login.req.yaml")
        .collect();
    assert_eq!(names, vec!["login.req.yaml".to_string()]);
    assert_eq!(
        opened.file_index.path(id),
        Some(Path::new(AUTH_DIR).join("login.req.yaml").as_path())
    );
    assert_eq!(
        read_request_file(&auth_path(dir.path(), "login.req.yaml"))
            .unwrap()
            .id,
        id
    );

    let before = snapshot(dir.path());
    let mut reopened = open_ok(dir.path());
    assert!(reopened.warnings.is_empty(), "{:?}", reopened.warnings);
    assert_eq!(reopened.workspace, opened.workspace);
    save(&reopened.workspace, dir.path(), &mut reopened.file_index).unwrap();
    assert_eq!(
        changed(&before, &snapshot(dir.path())),
        Vec::<String>::new()
    );
}

#[cfg(unix)]
#[test]
fn save_keeps_existing_permissions_and_new_files_follow_umask() {
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;

    let dir = tempfile::tempdir().unwrap();
    // What a plain 0o666 create gets under the current umask.
    let probe = dir.path().join("probe");
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o666)
        .open(&probe)
        .unwrap();
    let expected = mode(&probe);
    fs::remove_file(&probe).unwrap();

    let mut o = demo(dir.path(), vec![req_item("Login")]);
    let login = auth_path(dir.path(), "login.req.yaml");
    assert_eq!(mode(&login), expected);
    assert_eq!(mode(&dir.path().join(MANIFEST)), expected);

    fs::set_permissions(&login, fs::Permissions::from_mode(0o640)).unwrap();
    let Item::Request(r) = &mut auth_items_mut(&mut o.workspace)[0] else {
        unreachable!()
    };
    r.url = "http://127.0.0.1:1/changed".into();
    save(&o.workspace, dir.path(), &mut o.file_index).unwrap();
    assert!(fs::read_to_string(&login).unwrap().contains("/changed"));
    assert_eq!(mode(&login), 0o640);
}

#[test]
fn rename_chain_keeps_every_request_content() {
    let dir = tempfile::tempdir().unwrap();
    let mut o = demo(
        dir.path(),
        vec![req_item("a"), req_item("b"), req_item("c")],
    );
    // a → "b" (B's slug), b → "c" (C's slug), c → "d" (new).
    for (item, (name, url)) in auth_items_mut(&mut o.workspace).iter_mut().zip([
        ("b", "/was-a"),
        ("c", "/was-b"),
        ("d", "/was-c"),
    ]) {
        let Item::Request(r) = item else {
            unreachable!()
        };
        r.name = name.into();
        r.url = format!("http://127.0.0.1:1{url}");
    }
    save(&o.workspace, dir.path(), &mut o.file_index).unwrap();

    let files: Vec<String> = snapshot(dir.path())
        .into_keys()
        .filter(|k| k.ends_with(".req.yaml"))
        .collect();
    assert_eq!(
        files,
        ["b", "c", "d"].map(|s| format!("{AUTH_DIR}/{s}.req.yaml"))
    );
    for item in auth_items(&o.workspace) {
        let Item::Request(want) = item else {
            unreachable!()
        };
        let rel = o.file_index.path(want.id).unwrap();
        assert_eq!(&read_request_file(&dir.path().join(rel)).unwrap(), want);
    }
    let opened = open_ok(dir.path());
    assert!(opened.warnings.is_empty(), "{:?}", opened.warnings);
    assert_eq!(opened.workspace, o.workspace);
}

// ---------------------------------------------------------------- protocol kinds + format version

mod m7a {
    use super::*;
    use sendrook_model::{CURRENT_FORMAT_VERSION, Request, RequestKind};
    use sendrook_workspace::{PROTOCOLS_FORMAT_VERSION, uses_protocols};

    /// `format_version` as written in the manifest on disk.
    fn manifest_version(dir: &Path) -> u32 {
        let text = fs::read_to_string(dir.join(MANIFEST)).unwrap();
        text.lines()
            .find_map(|l| l.strip_prefix("format_version: "))
            .unwrap_or_else(|| panic!("no format_version in manifest:\n{text}"))
            .trim()
            .parse()
            .unwrap()
    }

    /// Rewrites the manifest's `format_version` line by hand.
    fn set_manifest_version(dir: &Path, version: u32) {
        let path = dir.join(MANIFEST);
        let text = fs::read_to_string(&path).unwrap();
        let out: Vec<String> = text
            .lines()
            .map(|l| {
                if l.starts_with("format_version: ") {
                    format!("format_version: {version}")
                } else {
                    l.to_owned()
                }
            })
            .collect();
        fs::write(&path, out.join("\n") + "\n").unwrap();
    }

    /// Hand edit: inserts `line` right after the `name:` line of a request file.
    fn insert_after_name(path: &Path, line: &str) {
        let text = fs::read_to_string(path).unwrap();
        let mut out = vec![];
        let mut done = false;
        for l in text.lines() {
            out.push(l.to_owned());
            if !done && l.starts_with("name: ") {
                out.push(line.to_owned());
                done = true;
            }
        }
        assert!(done, "no name line in {}:\n{text}", path.display());
        fs::write(path, out.join("\n") + "\n").unwrap();
    }

    /// HTTP-only workspace on disk at format 6, reopened.
    fn http_only_v6(dir: &Path) -> Opened {
        demo(dir, vec![req_item("Login"), req_item("Logout")]);
        set_manifest_version(dir, 6);
        open_ok(dir)
    }

    #[test]
    fn ac02_protocols_format_version_is_7() {
        assert_eq!(PROTOCOLS_FORMAT_VERSION, 7);
        assert_eq!(CURRENT_FORMAT_VERSION, 7);
    }

    #[test]
    fn ac02_a_http_only_workspace_stays_at_6_after_save() {
        let dir = tempfile::tempdir().unwrap();
        let mut o = http_only_v6(dir.path());
        assert!(!uses_protocols(&o.workspace));
        let Item::Request(r) = &mut auth_items_mut(&mut o.workspace)[0] else {
            unreachable!()
        };
        r.url = "http://127.0.0.1:1/changed".into();
        save(&o.workspace, dir.path(), &mut o.file_index).unwrap();
        assert_eq!(manifest_version(dir.path()), 6);
    }

    #[test]
    fn ac02_b_non_http_kind_raises_to_7_and_removing_it_never_lowers() {
        for kind in [
            RequestKind::Graphql,
            RequestKind::Websocket,
            RequestKind::Sse,
        ] {
            let dir = tempfile::tempdir().unwrap();
            let mut o = http_only_v6(dir.path());
            auth_items_mut(&mut o.workspace)
                .push(Item::Request(Request::new_of_kind("Countries", kind)));
            assert!(uses_protocols(&o.workspace), "{kind:?}");
            save(&o.workspace, dir.path(), &mut o.file_index).unwrap();
            assert_eq!(manifest_version(dir.path()), 7, "{kind:?}");

            auth_items_mut(&mut o.workspace).pop();
            assert!(!uses_protocols(&o.workspace), "{kind:?}");
            save(&o.workspace, dir.path(), &mut o.file_index).unwrap();
            assert_eq!(manifest_version(dir.path()), 7, "{kind:?}");
        }
    }

    #[test]
    fn ac02_c_http_kind_with_graphql_body_raises_to_7() {
        let dir = tempfile::tempdir().unwrap();
        let mut o = http_only_v6(dir.path());
        let Item::Request(r) = &mut auth_items_mut(&mut o.workspace)[0] else {
            unreachable!()
        };
        assert_eq!(r.kind, RequestKind::Http);
        r.body = Body::Graphql {
            query: String::new(),
            variables: String::new(),
            operation_name: None,
            extra: Default::default(),
        };
        assert!(uses_protocols(&o.workspace));
        save(&o.workspace, dir.path(), &mut o.file_index).unwrap();
        assert_eq!(manifest_version(dir.path()), 7);
    }

    #[test]
    fn ac02_d_newer_manifest_with_protocol_request_is_read_only_and_refuses_save() {
        let dir = tempfile::tempdir().unwrap();
        let mut o = demo(dir.path(), vec![req_item("Login")]);
        auth_items_mut(&mut o.workspace).push(Item::Request(Request::new_of_kind(
            "Countries",
            RequestKind::Graphql,
        )));
        save(&o.workspace, dir.path(), &mut o.file_index).unwrap();
        set_manifest_version(dir.path(), CURRENT_FORMAT_VERSION + 1);
        let before = snapshot(dir.path());

        let mut opened = open_ok(dir.path());
        assert!(opened.read_only);
        assert!(
            opened
                .warnings
                .iter()
                .any(|w| w.code == "workspace.format_too_new"),
            "{:?}",
            opened.warnings
        );

        let Item::Request(r) = &mut auth_items_mut(&mut opened.workspace)[0] else {
            unreachable!()
        };
        r.name = "Sign in".into();
        let err = save(&opened.workspace, dir.path(), &mut opened.file_index)
            .expect_err("save must fail on newer format");
        assert_eq!(err.code(), "workspace.format_too_new");
        assert_eq!(
            changed(&before, &snapshot(dir.path())),
            Vec::<String>::new()
        );
    }

    /// Four requests; `edit` hand-edits the third one's file. The open must
    /// succeed with one `workspace.parse` warning naming that file, and the
    /// other three requests loaded.
    fn one_bad_file_is_a_warning(edit: impl Fn(&Path)) {
        let dir = tempfile::tempdir().unwrap();
        let o = demo(
            dir.path(),
            vec![
                req_item("Login"),
                req_item("Logout"),
                req_item("Me"),
                req_item("Refresh"),
            ],
        );
        let bad = &auth_items(&o.workspace)[2];
        let rel = o.file_index.path(item_id(bad)).unwrap().to_path_buf();
        edit(&dir.path().join(&rel));

        let opened = open_ok(dir.path());
        let parse: Vec<_> = opened
            .warnings
            .iter()
            .filter(|w| w.code == "workspace.parse")
            .collect();
        assert_eq!(parse.len(), 1, "{:?}", opened.warnings);
        let path = parse[0].args.get("path").expect("path arg");
        assert!(
            Path::new(path).ends_with(&rel),
            "warning path {path} does not name {}",
            rel.display()
        );
        let mut want = ids(auth_items(&o.workspace));
        want.remove(2);
        assert_eq!(ids(auth_items(&opened.workspace)), want);
    }

    #[test]
    fn ac02_e_unknown_kind_is_parse_warning_for_that_file_only() {
        one_bad_file_is_a_warning(|p| insert_after_name(p, "kind: grpc"));
    }

    #[test]
    fn ac02_e_unknown_body_type_is_parse_warning_for_that_file_only() {
        one_bad_file_is_a_warning(|p| {
            let mut text = fs::read_to_string(p).unwrap();
            text.push_str("body:\n  type: soap\n  text: x\n");
            fs::write(p, text).unwrap();
        });
    }

    #[test]
    fn ac03_f_hand_edited_graphql_kind_with_raw_body_opens_without_rewrite() {
        let dir = tempfile::tempdir().unwrap();
        let mut raw = request("Create user");
        raw.method = "POST".into();
        raw.body = Body::raw(RawLang::Json, "{\"a\": 1}");
        let o = demo(dir.path(), vec![Item::Request(raw.clone())]);
        let rel = o.file_index.path(raw.id).unwrap().to_path_buf();
        insert_after_name(&dir.path().join(&rel), "kind: graphql");
        let before = snapshot(dir.path());

        let opened = open_ok(dir.path());
        assert_eq!(
            changed(&before, &snapshot(dir.path())),
            Vec::<String>::new()
        );
        let Item::Request(r) = &auth_items(&opened.workspace)[0] else {
            unreachable!()
        };
        assert_eq!(r.kind, RequestKind::Graphql);
        assert_eq!(r.body, raw.body);
    }
}
