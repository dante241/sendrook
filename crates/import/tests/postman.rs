//! Postman v2.0/v2.1 collections, environments and globals (`postman`).

use crate::common;

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use sendrook_import::{ImportError, ImportFormat, Imported, ImportedSecret, parse};
use sendrook_model::{
    Auth, AuthPlacement, Body, Collection, Diagnostic, Folder, Id, Item, KeyValue, PartValue,
    RawLang, Request, Scripts, SecretScope, Variable,
};

fn fixture_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/postman")
        .join(name)
}

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(fixture_path(name)).unwrap()
}

fn fixture_json(name: &str) -> serde_json::Value {
    serde_json::from_slice(&fixture(name)).unwrap()
}

fn shop() -> Imported {
    parse(ImportFormat::PostmanCollection, &fixture("shop_api.json")).unwrap()
}

fn only_collection(imported: &Imported) -> &Collection {
    assert_eq!(
        imported.collections.len(),
        1,
        "collections: {:?}",
        imported.collections
    );
    &imported.collections[0]
}

fn folder<'a>(items: &'a [Item], name: &str) -> &'a Folder {
    items
        .iter()
        .find_map(|i| match i {
            Item::Folder(f) if f.name == name => Some(f),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no folder {name} in {items:?}"))
}

fn request<'a>(items: &'a [Item], name: &str) -> &'a Request {
    items
        .iter()
        .find_map(|i| match i {
            Item::Request(r) if r.name == name => Some(r),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no request {name} in {items:?}"))
}

fn names(items: &[Item]) -> Vec<&str> {
    items
        .iter()
        .map(|i| match i {
            Item::Folder(f) => f.name.as_str(),
            Item::Request(r) => r.name.as_str(),
        })
        .collect()
}

fn shop_request<'a>(imported: &'a Imported, folder_name: &str, name: &str) -> &'a Request {
    request(
        &folder(&only_collection(imported).items, folder_name).items,
        name,
    )
}

/// `(key, value, enabled)` of each row; other row fields are not part of the contract.
fn rows(rows: &[KeyValue]) -> Vec<(&str, &str, bool)> {
    rows.iter()
        .map(|r| (r.key.as_str(), r.value.as_str(), r.enabled))
        .collect()
}

fn vars(rows: &[Variable]) -> Vec<(&str, &str, bool, bool)> {
    rows.iter()
        .map(|v| (v.key.as_str(), v.value.as_str(), v.enabled, v.secret))
        .collect()
}

fn warning<'a>(warnings: &'a [Diagnostic], code: &str, location: &str) -> &'a Diagnostic {
    warnings
        .iter()
        .find(|w| w.code == code && w.args.get("location").map(String::as_str) == Some(location))
        .unwrap_or_else(|| panic!("no {code} at {location:?} in {warnings:?}"))
}

fn arg<'a>(w: &'a Diagnostic, key: &str) -> Option<&'a str> {
    w.args.get(key).map(String::as_str)
}

fn collect_ids(items: &[Item], out: &mut Vec<Id>) {
    for item in items {
        match item {
            Item::Folder(f) => {
                out.push(f.id);
                collect_ids(&f.items, out);
            }
            Item::Request(r) => out.push(r.id),
        }
    }
}

fn all_ids(imported: &Imported) -> Vec<Id> {
    let mut ids = Vec::new();
    for c in &imported.collections {
        ids.push(c.id);
        collect_ids(&c.items, &mut ids);
    }
    ids.extend(imported.environments.iter().map(|e| e.id));
    ids.extend(imported.examples.iter().map(|e| e.example.id));
    ids
}

fn collection_json(json: &str) -> Result<Imported, ImportError> {
    parse(ImportFormat::PostmanCollection, json.as_bytes())
}

#[test]
fn ac_01_a_tree_in_file_order_with_fresh_distinct_ids() {
    let imported = shop();
    let collection = only_collection(&imported);
    assert_eq!(collection.name, "Shop API");
    assert_eq!(names(&collection.items), ["Auth", "Orders"]);
    assert!(
        collection
            .items
            .iter()
            .all(|i| matches!(i, Item::Folder(_))),
        "top level holds the two folders: {:?}",
        collection.items
    );
    assert_eq!(
        names(&folder(&collection.items, "Orders").items),
        [
            "List orders",
            "Get order",
            "Upload receipt",
            "Create order",
            "Legacy"
        ]
    );
    assert_eq!(
        names(&folder(&collection.items, "Auth").items),
        [
            "Login",
            "Profile basic",
            "Profile api key",
            "Profile digest",
            "Avatar",
            "Me query"
        ]
    );

    let ids = all_ids(&imported);
    let unique: HashSet<Id> = ids.iter().copied().collect();
    assert_eq!(unique.len(), ids.len(), "ids repeat: {ids:?}");

    let again: HashSet<Id> = all_ids(&shop()).into_iter().collect();
    assert!(
        unique.is_disjoint(&again),
        "every parse mints new ids: {unique:?} vs {again:?}"
    );
}

#[test]
fn ac_01_b_disabled_query_and_header_rows_keep_enabled_false() {
    let imported = shop();
    let req = shop_request(&imported, "Orders", "List orders");
    assert_eq!(req.method, "GET");
    assert_eq!(req.url, "{{baseUrl}}/orders");
    assert_eq!(
        rows(&req.params),
        [("page", "1", true), ("debug", "1", false)]
    );
    assert_eq!(
        rows(&req.headers),
        [
            ("Accept", "application/json", true),
            ("X-Trace", "1", false)
        ]
    );
}

#[test]
fn ac_01_c_url_variables_become_path_params() {
    let imported = shop();
    let req = shop_request(&imported, "Orders", "Get order");
    assert_eq!(req.url, "{{baseUrl}}/orders/:id");
    assert_eq!(rows(&req.path_params), [("id", "42", true)]);
}

#[test]
fn ac_01_d_raw_json_body() {
    let imported = shop();
    match &shop_request(&imported, "Auth", "Login").body {
        Body::Raw { lang, text, .. } => {
            assert_eq!(*lang, RawLang::Json);
            assert_eq!(text, r#"{"user":"a"}"#);
        }
        other => panic!("Login body: {other:?}"),
    }
}

#[test]
fn ac_01_d_urlencoded_body() {
    let imported = shop();
    match &shop_request(&imported, "Orders", "Create order").body {
        Body::FormUrlencoded { fields, .. } => assert_eq!(rows(fields), [("a", "1", true)]),
        other => panic!("Create order body: {other:?}"),
    }
}

#[test]
fn ac_01_d_formdata_body_and_file_outside_workspace_warning() {
    let imported = shop();
    match &shop_request(&imported, "Orders", "Upload receipt").body {
        Body::Multipart { parts, .. } => {
            assert_eq!(parts.len(), 2, "parts: {parts:?}");
            assert_eq!(parts[0].name, "note");
            assert!(parts[0].enabled);
            assert!(
                matches!(&parts[0].value, PartValue::Text { value, .. } if value == "hi"),
                "note part: {:?}",
                parts[0]
            );
            assert_eq!(parts[1].name, "receipt");
            assert!(parts[1].enabled);
            assert!(
                matches!(&parts[1].value, PartValue::File { path, .. } if path == "/tmp/r.png"),
                "receipt part: {:?}",
                parts[1]
            );
        }
        other => panic!("Upload receipt body: {other:?}"),
    }
    let w = warning(
        &imported.warnings,
        "import.file_outside_workspace",
        "Shop API / Orders / Upload receipt",
    );
    assert_eq!(arg(w, "path"), Some("/tmp/r.png"));
}

#[test]
fn ac_01_d_file_body_is_binary() {
    let imported = shop();
    let body = &shop_request(&imported, "Auth", "Avatar").body;
    assert!(matches!(body, Body::Binary { .. }), "Avatar body: {body:?}");
}

#[test]
fn ac_01_d_graphql_body_is_graphql_without_warning() {
    let imported = shop();
    let request = shop_request(&imported, "Auth", "Me query");
    assert_eq!(request.kind, sendrook_model::RequestKind::Graphql);
    match &request.body {
        Body::Graphql {
            query, variables, ..
        } => {
            assert_eq!(query, "query { me { id } }");
            assert_eq!(variables, "{\"a\":1}");
        }
        other => panic!("Me query body: {other:?}"),
    }
    assert!(
        !imported
            .warnings
            .iter()
            .any(|w| w.code == "import.graphql_as_raw"),
        "{:?}",
        imported.warnings
    );
}

#[test]
fn ac_01_e_auth_kinds_map_with_same_values() {
    let imported = shop();
    match &only_collection(&imported).auth {
        Auth::Bearer(b) => assert_eq!(b.token, "{{token}}"),
        other => panic!("collection auth: {other:?}"),
    }
    assert_eq!(shop_request(&imported, "Auth", "Login").auth, Auth::None);
    assert_eq!(
        shop_request(&imported, "Orders", "List orders").auth,
        Auth::Inherit
    );
    match &shop_request(&imported, "Auth", "Profile basic").auth {
        Auth::Basic(b) => {
            assert_eq!(b.username, "alice");
            assert_eq!(b.password, "{{password}}");
        }
        other => panic!("basic auth: {other:?}"),
    }
    match &shop_request(&imported, "Auth", "Profile api key").auth {
        Auth::ApiKey(k) => {
            assert_eq!(k.key, "X-Api-Key");
            assert_eq!(k.value, "{{apiKey}}");
            assert_eq!(k.add_to, AuthPlacement::Header);
        }
        other => panic!("api key auth: {other:?}"),
    }
    match &shop_request(&imported, "Auth", "Profile digest").auth {
        Auth::Digest(d) => {
            assert_eq!(d.username, "bob");
            assert_eq!(d.password, "pw");
        }
        other => panic!("digest auth: {other:?}"),
    }
}

#[test]
fn ac_01_f_unsupported_auth_is_none_with_warning() {
    let imported = shop();
    assert_eq!(shop_request(&imported, "Orders", "Legacy").auth, Auth::None);
    let w = warning(
        &imported.warnings,
        "import.auth_unsupported",
        "Shop API / Orders / Legacy",
    );
    assert_eq!(arg(w, "kind"), Some("ntlm"));
}

#[test]
fn ac_01_g_events_become_typed_scripts_without_warning() {
    let imported = shop();
    let source = fixture_json("shop_api.json");
    let typed = |events: &serde_json::Value| Scripts::from_postman_events(events).unwrap().0;
    let collection = only_collection(&imported);
    assert_eq!(collection.scripts, typed(&source["event"]));
    assert!(!collection.scripts.pre_request.is_empty());
    let auth = folder(&collection.items, "Auth");
    assert_eq!(auth.scripts, typed(&source["item"][0]["event"]));
    let create = request(&folder(&collection.items, "Orders").items, "Create order");
    assert_eq!(
        create.scripts,
        typed(&source["item"][1]["item"][3]["event"])
    );
    for extra in [&collection.extra, &auth.extra, &create.extra] {
        assert!(!extra.contains_key("scripts"), "{extra:?}");
    }
    assert!(
        !imported
            .warnings
            .iter()
            .any(|w| w.code == "import.script_kept"),
        "{:?}",
        imported.warnings
    );
}

#[test]
fn ac_01_h_response_becomes_example_with_body() {
    let imported = shop();
    let create_id = shop_request(&imported, "Orders", "Create order").id;
    assert_eq!(
        imported.examples.len(),
        1,
        "examples: {:?}",
        imported.examples
    );
    let example = &imported.examples[0];
    assert_eq!(example.example.request_id, create_id);
    assert_eq!(example.example.name, "Created");
    assert_eq!(example.example.response.status, 201);
    assert_eq!(example.body, br#"{"id":1}"#);
}

#[test]
fn ac_01_i_collection_variables_and_unknown_keys_in_extra() {
    let imported = shop();
    let source = fixture_json("shop_api.json");
    let collection = only_collection(&imported);
    assert_eq!(
        vars(&collection.variables),
        [("baseUrl", "https://shop.example.com", true, false)]
    );
    assert_eq!(
        collection.extra.get("_postman_id"),
        Some(&source["info"]["_postman_id"])
    );
    let list = request(&folder(&collection.items, "Orders").items, "List orders");
    assert_eq!(
        list.extra.get("protocolProfileBehavior"),
        Some(&source["item"][1]["item"][0]["protocolProfileBehavior"])
    );
    let mentions = |w: &Diagnostic| {
        w.args
            .values()
            .chain([&w.message])
            .any(|v| v.contains("_postman_id") || v.contains("protocolProfileBehavior"))
    };
    assert!(
        !imported.warnings.iter().any(mentions),
        "unknown keys are kept silently: {:?}",
        imported.warnings
    );
}

#[test]
fn ac_01_j_v2_0_matches_v2_1_after_renumbering() {
    let v21 = common::renumber(shop());
    let v20 = common::renumber(
        parse(
            ImportFormat::PostmanCollection,
            &fixture("shop_api_v20.json"),
        )
        .unwrap(),
    );
    assert_eq!(v21.collections.len(), 1, "v2.1 imports the collection");
    assert_eq!(v20, v21);
}

#[test]
fn ac_01_j_v1_collection_is_unsupported_version() {
    let err = parse(ImportFormat::PostmanCollection, &fixture("v1.json")).unwrap_err();
    assert_eq!(err.code(), "import.unsupported_version");
    let args = err.args();
    assert_eq!(args.get("format").map(String::as_str), Some("postman"));
    assert_eq!(args.get("version").map(String::as_str), Some("1"));
}

#[test]
fn ac_01_k_collection_goldens() {
    for (name, format) in [
        ("shop_api", ImportFormat::PostmanCollection),
        ("shop_api_v20", ImportFormat::PostmanCollection),
        ("dev_env", ImportFormat::PostmanEnvironment),
        ("globals", ImportFormat::PostmanGlobals),
    ] {
        let imported = parse(format, &fixture(&format!("{name}.json"))).unwrap();
        common::assert_golden(
            &fixture_path(&format!("{name}.expected.yaml")),
            &common::renumber(imported),
        );
    }
}

#[test]
fn ac_01_l_disabled_body_is_dropped_with_warning() {
    let imported = collection_json(
        r#"{
            "info": {
                "name": "C",
                "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json"
            },
            "item": [
                {
                    "name": "R",
                    "request": {
                        "method": "POST",
                        "header": [],
                        "body": {"mode": "raw", "raw": "x", "disabled": true},
                        "url": "https://h/p"
                    }
                }
            ]
        }"#,
    )
    .unwrap();
    let req = request(&only_collection(&imported).items, "R");
    assert_eq!(req.body, Body::None);
    warning(&imported.warnings, "import.body_disabled", "C / R");
}

#[test]
fn ac_01_m_item_not_an_array_is_invalid_at_collection() {
    let err = collection_json(
        r#"{
            "info": {
                "name": "Broken",
                "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json"
            },
            "item": {}
        }"#,
    )
    .unwrap_err();
    assert_eq!(err.code(), "import.invalid");
    assert_eq!(
        err.args().get("location").map(String::as_str),
        Some("Broken")
    );
}

#[test]
fn ac_02_a_environment_with_secret_row_and_imported_secret() {
    let imported = parse(ImportFormat::PostmanEnvironment, &fixture("dev_env.json")).unwrap();
    assert_eq!(
        imported.environments.len(),
        1,
        "environments: {:?}",
        imported.environments
    );
    let env = &imported.environments[0];
    assert_eq!(env.name, "Dev");
    assert_eq!(
        vars(&env.variables),
        [
            ("baseUrl", "https://dev.shop.example.com", true, false),
            ("token", "", true, true),
            ("old", "x", false, false),
        ]
    );
    assert_eq!(
        imported.secrets,
        [ImportedSecret {
            scope: SecretScope::Environment { id: env.id },
            key: "token".into(),
            value: "s3cr3t".into(),
        }]
    );
    assert!(
        imported.globals.is_empty(),
        "globals: {:?}",
        imported.globals
    );
}

#[test]
fn ac_02_b_globals_with_secret_row_and_imported_secret() {
    let imported = parse(ImportFormat::PostmanGlobals, &fixture("globals.json")).unwrap();
    assert_eq!(
        vars(&imported.globals),
        [("region", "eu", true, false), ("apiKey", "", true, true)]
    );
    assert_eq!(
        imported.secrets,
        [ImportedSecret {
            scope: SecretScope::Globals,
            key: "apiKey".into(),
            value: "g-s3cr3t".into(),
        }]
    );
    assert!(
        imported.environments.is_empty(),
        "environments: {:?}",
        imported.environments
    );
}
