//! AC-02: a Bruno collection folder through `bruno::parse_collection(&[(rel_path, bytes)])`.

use sendrook_import::{Imported, bruno::parse_collection};
use sendrook_model::{Auth, Item};

use crate::helpers::{arg, err_of, folder, kv_row, kvs, names, request, with_code};
use crate::m4c::drop::{BRUNO_JSON, auth_files};
use crate::m4c::support::*;

fn files(list: &[(&str, &str)]) -> Vec<(String, Vec<u8>)> {
    list.iter()
        .map(|(p, t)| (p.to_string(), t.as_bytes().to_vec()))
        .collect()
}

fn collection_of(files: &[(String, Vec<u8>)]) -> Imported {
    parse_collection(files).unwrap_or_else(|e| panic!("{e:?}"))
}

fn auth() -> Imported {
    collection_of(&auth_files())
}

fn named(name: &str, seq: Option<u32>) -> String {
    let seq = seq.map(|s| format!("  seq: {s}\n")).unwrap_or_default();
    format!(
        "meta {{\n  name: {name}\n{seq}}}\n\nget {{\n  url: https://x.test/{name}\n  body: none\n  auth: none\n}}\n"
    )
}

#[test]
fn ac02_a_collection_named_from_bruno_json_with_collection_bru_headers_and_auth() {
    let imported = auth();
    assert_eq!(imported.collections.len(), 1);
    let c = &imported.collections[0];
    assert_eq!(c.name, "Auth");
    assert_eq!(kvs(&c.headers), [kv_row("X-Client", "sendrook", true)]);
    assert!(
        matches!(&c.auth, Auth::Bearer(b) if b.token == "{{token}}"),
        "{:?}",
        c.auth
    );
}

#[test]
fn ac02_b_subfolder_is_folder_before_root_requests() {
    let imported = auth();
    let c = &imported.collections[0];
    assert_eq!(names(&c.items), ["Users", "Login"]);
    assert!(matches!(c.items[0], Item::Folder(_)));
    assert_eq!(names(&folder(&c.items, "Users").items), ["List users"]);
    let list = request(c, "List users");
    assert_eq!(
        kvs(&list.params),
        [kv_row("page", "1", true), kv_row("limit", "10", false)]
    );
    assert!(matches!(list.auth, Auth::Inherit));
}

#[test]
fn ac02_c_requests_by_seq_then_file_name_unsequenced_last() {
    let (z, a, x, m, c) = (
        named("Z1", Some(1)),
        named("A2", Some(2)),
        named("X2", Some(2)),
        named("M", None),
        named("C", None),
    );
    let imported = collection_of(&files(&[
        ("bruno.json", BRUNO_JSON),
        ("m.bru", &m),
        ("x.bru", &x),
        ("c.bru", &c),
        ("a.bru", &a),
        ("z.bru", &z),
    ]));
    assert_eq!(
        names(&imported.collections[0].items),
        ["Z1", "A2", "X2", "C", "M"]
    );
}

#[test]
fn ac02_d_environment_with_empty_secret_and_warning_no_imported_secret() {
    let imported = auth();
    assert_eq!(imported.environments.len(), 1);
    let env = &imported.environments[0];
    assert_eq!(env.name, "Local");
    let base = env.variables.iter().find(|v| v.key == "baseUrl").unwrap();
    assert_eq!(base.value, "http://127.0.0.1:3000");
    assert!(!base.secret);
    let token = env.variables.iter().find(|v| v.key == "token").unwrap();
    assert!(token.secret);
    assert_eq!(token.value, "");
    let empty = with_code(&imported.warnings, "import.bruno_secret_empty");
    assert_eq!(empty.len(), 1, "{:?}", imported.warnings);
    assert_eq!(arg(empty[0], "key"), "token");
    assert!(imported.secrets.is_empty());
}

#[test]
fn ac02_e_non_bru_warned_ignored_and_hidden_silently_skipped() {
    let mut list = auth_files();
    list.push((
        "node_modules/x.bru".into(),
        named("NodeMod", None).into_bytes(),
    ));
    list.push((".hidden.bru".into(), named("Hidden", None).into_bytes()));
    let imported = collection_of(&list);
    let skipped = with_code(&imported.warnings, "import.file_skipped");
    assert_eq!(skipped.len(), 1, "{:?}", imported.warnings);
    assert_eq!(arg(skipped[0], "file"), "README.md");
    assert_eq!(arg(skipped[0], "reason"), "not_bru");
    let all = requests(&imported);
    assert_eq!(all.len(), 2, "{all:?}");
    let text = format!("{:?}", imported.warnings);
    assert!(
        !text.contains("node_modules") && !text.contains("hidden"),
        "{text}"
    );
}

#[test]
fn ac02_f_vars_pre_request_become_collection_and_folder_variables() {
    let imported = collection_of(&files(&[
        ("bruno.json", BRUNO_JSON),
        ("collection.bru", "vars:pre-request {\n  tenant: acme\n}\n"),
        (
            "users/folder.bru",
            "meta {\n  name: Users\n}\n\nvars:pre-request {\n  team: core\n}\n",
        ),
        ("users/list.bru", &named("List", Some(1))),
    ]));
    let c = &imported.collections[0];
    assert!(
        c.variables
            .iter()
            .any(|v| v.key == "tenant" && v.value == "acme"),
        "{:?}",
        c.variables
    );
    let users = folder(&c.items, "Users");
    assert!(
        users
            .variables
            .iter()
            .any(|v| v.key == "team" && v.value == "core"),
        "{:?}",
        users.variables
    );
}

#[test]
fn ac02_g_folder_without_folder_bru_named_after_directory() {
    let imported = collection_of(&files(&[
        ("bruno.json", BRUNO_JSON),
        ("orders/get.bru", &named("Get order", Some(1))),
    ]));
    assert_eq!(names(&imported.collections[0].items), ["orders"]);
}

#[test]
fn ac02_h_missing_bruno_json_is_invalid() {
    let list: Vec<(String, Vec<u8>)> = auth_files()
        .into_iter()
        .filter(|(p, _)| p != "bruno.json")
        .collect();
    let (code, _) = err_of(parse_collection(&list));
    assert_eq!(code, "import.invalid");
}

#[test]
fn ac02_i_broken_bru_names_its_relative_path() {
    let list: Vec<(String, Vec<u8>)> = auth_files()
        .into_iter()
        .map(|(p, b)| {
            if p == "users/list.bru" {
                (p, b"meta {\n  name: L\n}\n\nget {\n  url: x\n".to_vec())
            } else {
                (p, b)
            }
        })
        .collect();
    let (code, args) = err_of(parse_collection(&list));
    assert_eq!(code, "import.bru_syntax");
    assert_eq!(args.get("file").map(String::as_str), Some("users/list.bru"));
    assert!(args.contains_key("line"), "{args:?}");
}
