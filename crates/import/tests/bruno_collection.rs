//! Bruno collection folders (`bruno::parse_collection`).

use crate::bruno_support;

use bruno_support as s;
use sendrook_import::{Imported, bruno};
use sendrook_model::{Auth, Item};

fn auth_collection() -> Imported {
    bruno::parse_collection(&s::auth_collection()).unwrap()
}

fn variable<'a>(vars: &'a [sendrook_model::Variable], key: &str) -> &'a sendrook_model::Variable {
    vars.iter()
        .find(|v| v.key == key)
        .unwrap_or_else(|| panic!("no variable {key} in {vars:?}"))
}

#[test]
fn ac_02_a_collection_from_bruno_json_and_collection_bru() {
    let imported = auth_collection();
    assert_eq!(imported.collections.len(), 1);
    let c = &imported.collections[0];
    assert_eq!(c.name, "Auth");
    assert_eq!(s::rows(&c.headers), [("X-Client", "sendrook", true)]);
    assert!(
        matches!(&c.auth, Auth::Bearer(b) if b.token == "{{token}}"),
        "{:?}",
        c.auth
    );
}

#[test]
fn ac_02_b_subfolder_becomes_folder_before_requests() {
    let imported = auth_collection();
    let items = &imported.collections[0].items;
    let users = s::folder(items, "Users");
    assert_eq!(s::names(&users.items), ["List users"]);
    s::request(items, "Login");
    let first_request = items
        .iter()
        .position(|i| matches!(i, Item::Request(_)))
        .unwrap();
    assert!(
        items[first_request..]
            .iter()
            .all(|i| matches!(i, Item::Request(_))),
        "{:?}",
        s::names(items)
    );
}

#[test]
fn ac_02_c_requests_ordered_by_seq_then_file_name() {
    let (zeta, alpha, beta, nos, aaa) = (
        s::named("Zeta", Some(1)),
        s::named("Alpha", Some(2)),
        s::named("Beta", Some(2)),
        s::named("Nos", None),
        s::named("Aaa", None),
    );
    let files = s::files(&[
        (
            "bruno.json",
            r#"{"version":"1","name":"Order","type":"collection"}"#,
        ),
        ("nos.bru", &nos),
        ("beta.bru", &beta),
        ("aaa.bru", &aaa),
        ("zeta.bru", &zeta),
        ("alpha.bru", &alpha),
    ]);
    let imported = bruno::parse_collection(&files).unwrap();
    assert_eq!(
        s::names(&imported.collections[0].items),
        ["Zeta", "Alpha", "Beta", "Aaa", "Nos"]
    );
}

#[test]
fn ac_02_d_environment_with_empty_secret_and_warning() {
    let imported = auth_collection();
    assert_eq!(imported.environments.len(), 1);
    let env = &imported.environments[0];
    assert_eq!(env.name, "Local");
    let base = variable(&env.variables, "baseUrl");
    assert_eq!(
        (base.value.as_str(), base.secret),
        ("http://127.0.0.1:3000", false)
    );
    let token = variable(&env.variables, "token");
    assert_eq!((token.value.as_str(), token.secret), ("", true));
    let empty = s::warnings(&imported, "import.bruno_secret_empty");
    assert_eq!(empty.len(), 1, "{:?}", imported.warnings);
    assert_eq!(s::arg(empty[0], "key"), "token");
    assert!(imported.secrets.is_empty());
}

#[test]
fn ac_02_e_non_bru_warned_ignored_and_hidden_skipped_silently() {
    let imported = auth_collection();
    let skipped = s::warnings(&imported, "import.file_skipped");
    assert_eq!(skipped.len(), 1, "{:?}", imported.warnings);
    assert_eq!(s::arg(skipped[0], "file"), "README.md");
    assert_eq!(s::arg(skipped[0], "reason"), "not_bru");
    let tree = format!("{:?}", imported.collections);
    assert!(
        !tree.contains("Ignored") && !tree.contains("Hidden"),
        "{tree}"
    );
    assert!(!tree.contains("node_modules"), "{tree}");
    let warned = format!("{:?}", imported.warnings);
    assert!(
        !warned.contains("node_modules") && !warned.contains(".hidden"),
        "{warned}"
    );
}

#[test]
fn ac_02_f_collection_and_folder_variables_from_pre_request_vars() {
    let imported = auth_collection();
    let c = &imported.collections[0];
    assert_eq!(variable(&c.variables, "tenant").value, "acme");
    let users = s::folder(&c.items, "Users");
    assert_eq!(variable(&users.variables, "scope").value, "users");
}

#[test]
fn ac_02_g_folder_without_folder_bru_named_after_directory() {
    let imported = auth_collection();
    let misc = s::folder(&imported.collections[0].items, "misc");
    assert_eq!(s::names(&misc.items), ["Ping"]);
}

#[test]
fn ac_02_h_missing_bruno_json_is_invalid() {
    let files: Vec<_> = s::auth_collection()
        .into_iter()
        .filter(|(path, _)| path != "bruno.json")
        .collect();
    let err = bruno::parse_collection(&files).unwrap_err();
    assert_eq!(err.code(), "import.invalid");
}

#[test]
fn ac_02_i_broken_bru_names_its_relative_path() {
    let mut files = s::auth_collection();
    files.push(("users/broken.bru".into(), s::UNCLOSED.as_bytes().to_vec()));
    let err = bruno::parse_collection(&files).unwrap_err();
    assert_eq!(err.code(), "import.bru_syntax");
    assert_eq!(
        err.args().get("file").map(String::as_str),
        Some("users/broken.bru")
    );
}
