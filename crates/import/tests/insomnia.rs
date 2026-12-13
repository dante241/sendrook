//! Insomnia v4 JSON / v5 YAML exports → `Imported` (AC-03).

mod common;

use std::path::Path;

use sendrook_import::{ImportError, Imported, insomnia};
use sendrook_model::{
    Auth, Body, Collection, Diagnostic, Item, KeyValue, PartValue, RawLang, Request, Variable,
};

const TAG: &str = "{% response 'body', 'req_1', '$.token' %}";

fn parse_fixture(name: &str) -> Imported {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/insomnia")
        .join(name);
    let bytes = std::fs::read(path).unwrap();
    insomnia::parse(&bytes).unwrap()
}

fn shop(imported: &Imported) -> &Collection {
    imported
        .collections
        .iter()
        .find(|c| c.name == "Shop")
        .unwrap_or_else(|| panic!("no collection Shop in {:?}", imported.collections))
}

fn names(items: &[Item]) -> Vec<&str> {
    items
        .iter()
        .map(|item| match item {
            Item::Folder(f) => f.name.as_str(),
            Item::Request(r) => r.name.as_str(),
        })
        .collect()
}

fn folder_items<'a>(items: &'a [Item], name: &str) -> &'a [Item] {
    items
        .iter()
        .find_map(|item| match item {
            Item::Folder(f) if f.name == name => Some(f.items.as_slice()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no folder {name} in {:?}", names(items)))
}

/// The request reached by `path` (folder names, then the request name) from the collection root.
fn request<'a>(collection: &'a Collection, path: &[&str]) -> &'a Request {
    let (last, folders) = path.split_last().unwrap();
    let mut items = collection.items.as_slice();
    for name in folders {
        items = folder_items(items, name);
    }
    items
        .iter()
        .find_map(|item| match item {
            Item::Request(r) if r.name == *last => Some(r),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no request {last} in {:?}", names(items)))
}

fn warnings<'a>(imported: &'a Imported, code: &str) -> Vec<&'a Diagnostic> {
    imported
        .warnings
        .iter()
        .filter(|w| w.code == code)
        .collect()
}

fn arg<'a>(warning: &'a Diagnostic, key: &str) -> Option<&'a str> {
    warning.args.get(key).map(String::as_str)
}

/// The `code` warning whose `key` arg is `value`; it must carry a `location`.
fn warning_with<'a>(imported: &'a Imported, code: &str, key: &str, value: &str) -> &'a Diagnostic {
    let warning = warnings(imported, code)
        .into_iter()
        .find(|w| arg(w, key) == Some(value))
        .unwrap_or_else(|| panic!("no {code} with {key}={value} in {:?}", imported.warnings));
    assert!(
        arg(warning, "location").is_some_and(|l| !l.is_empty()),
        "warning without location: {warning:?}"
    );
    warning
}

fn variable<'a>(vars: &'a [Variable], key: &str) -> Option<&'a str> {
    vars.iter().find(|v| v.key == key).map(|v| v.value.as_str())
}

fn enabled(rows: &[KeyValue], key: &str) -> bool {
    rows.iter()
        .find(|kv| kv.key == key)
        .unwrap_or_else(|| panic!("no row {key} in {rows:?}"))
        .enabled
}

fn top_level<'a>(collection: &'a Collection, name: &str) -> &'a Item {
    collection
        .items
        .iter()
        .find(|item| match item {
            Item::Folder(f) => f.name == name,
            Item::Request(r) => r.name == name,
        })
        .unwrap_or_else(|| panic!("no top-level {name} in {:?}", names(&collection.items)))
}

const SKIPPED_KINDS: [&str; 4] = ["grpc", "cookie_jar", "unit_test_suite", "api_spec"];

// AC-03.a

#[test]
fn ac_03_a_workspace_shop_becomes_collection_shop() {
    let imported = parse_fixture("shop.v4.json");
    assert!(
        imported.collections.iter().any(|c| c.name == "Shop"),
        "no collection Shop in {:?}",
        imported.collections
    );
}

#[test]
fn ac_03_a_request_group_orders_becomes_folder() {
    let imported = parse_fixture("shop.v4.json");
    assert!(
        matches!(top_level(shop(&imported), "Orders"), Item::Folder(_)),
        "Orders must be a folder"
    );
}

#[test]
fn ac_03_a_create_100_before_list_200_by_meta_sort_key() {
    let imported = parse_fixture("shop.v4.json");
    let orders = names(folder_items(&shop(&imported).items, "Orders"));
    let pos = |name: &str| {
        orders
            .iter()
            .position(|n| *n == name)
            .unwrap_or_else(|| panic!("no {name} in Orders: {orders:?}"))
    };
    assert!(
        pos("Create") < pos("List"),
        "Create (100) before List (200): {orders:?}"
    );
}

#[test]
fn ac_03_a_parent_id_links_requests_to_their_folder() {
    // Create/List/Legacy/Hawk have parentId fld_orders → direct children of folder Orders.
    let imported = parse_fixture("shop.v4.json");
    let orders = folder_items(&shop(&imported).items, "Orders");
    for name in ["Create", "List", "Legacy", "Hawk"] {
        assert!(
            orders
                .iter()
                .any(|item| matches!(item, Item::Request(r) if r.name == name)),
            "{name} must be a request directly in Orders: {:?}",
            names(orders)
        );
    }
}

#[test]
fn ac_03_a_parent_id_links_workspace_children_to_collection_root() {
    // Orders/Login/Upload have parentId wrk_shop → top-level items of collection Shop.
    let imported = parse_fixture("shop.v4.json");
    let collection = shop(&imported);
    top_level(collection, "Orders");
    assert!(matches!(top_level(collection, "Login"), Item::Request(_)));
    assert!(matches!(top_level(collection, "Upload"), Item::Request(_)));
}

// AC-03.b

#[test]
fn ac_03_b_example_underscore_base_url_unwrapped() {
    // Create: `{{ _.baseUrl }}/orders` → `{{baseUrl}}/orders`.
    let imported = parse_fixture("shop.v4.json");
    assert_eq!(
        request(shop(&imported), &["Orders", "Create"]).url,
        "{{baseUrl}}/orders"
    );
}

#[test]
fn ac_03_b_existing_base_url_stays_unchanged() {
    // List already has `{{baseUrl}}/orders` in the export; it must stay byte-identical.
    let imported = parse_fixture("shop.v4.json");
    assert_eq!(
        request(shop(&imported), &["Orders", "List"]).url,
        "{{baseUrl}}/orders"
    );
}

#[test]
fn ac_03_b_template_tag_kept_verbatim() {
    let imported = parse_fixture("shop.v4.json");
    match &request(shop(&imported), &["Orders", "Create"]).auth {
        Auth::Bearer(bearer) => assert_eq!(bearer.token, TAG),
        other => panic!("bearer expected, got {other:?}"),
    }
}

#[test]
fn ac_03_b_template_tag_warning_with_location_and_tag_response() {
    let imported = parse_fixture("shop.v4.json");
    warning_with(&imported, "import.template_tag", "tag", "response");
}

// AC-03.c

#[test]
fn ac_03_c_base_env_base_url_becomes_collection_variable() {
    let imported = parse_fixture("shop.v4.json");
    assert_eq!(
        variable(&shop(&imported).variables, "baseUrl"),
        Some("https://api.shop.test")
    );
}

#[test]
fn ac_03_c_nested_base_env_flattened_to_db_host() {
    let imported = parse_fixture("shop.v4.json");
    assert_eq!(variable(&shop(&imported).variables, "db.host"), Some("h"));
}

#[test]
fn ac_03_c_var_flattened_warning_with_location_and_key_db_host() {
    let imported = parse_fixture("shop.v4.json");
    warning_with(&imported, "import.var_flattened", "key", "db.host");
}

#[test]
fn ac_03_c_sub_environment_prod_becomes_environment_named_prod() {
    let imported = parse_fixture("shop.v4.json");
    assert!(
        imported.environments.iter().any(|e| e.name == "Prod"),
        "no Environment {{name: \"Prod\"}} in {:?}",
        imported.environments
    );
}

// AC-03.d

#[test]
fn ac_03_d_json_body_becomes_raw_json() {
    let imported = parse_fixture("shop.v4.json");
    match &request(shop(&imported), &["Orders", "Create"]).body {
        Body::Raw { lang, text, .. } => {
            assert_eq!(*lang, RawLang::Json);
            assert_eq!(text, r#"{"sku":"A1"}"#);
        }
        other => panic!("raw json expected, got {other:?}"),
    }
}

#[test]
fn ac_03_d_form_urlencoded_body_becomes_form_urlencoded() {
    let imported = parse_fixture("shop.v4.json");
    match &request(shop(&imported), &["Login"]).body {
        Body::FormUrlencoded { fields, .. } => {
            assert!(
                fields.iter().any(|f| f.key == "user" && f.value == "a"),
                "field user=a expected: {fields:?}"
            );
        }
        other => panic!("form-urlencoded expected, got {other:?}"),
    }
}

#[test]
fn ac_03_d_multipart_with_file_becomes_multipart_with_file_part() {
    let imported = parse_fixture("shop.v4.json");
    match &request(shop(&imported), &["Upload"]).body {
        Body::Multipart { parts, .. } => {
            assert!(
                parts.iter().any(|p| p.name == "receipt"
                    && matches!(&p.value, PartValue::File { path, .. } if path == "/tmp/r.png")),
                "file part receipt expected: {parts:?}"
            );
        }
        other => panic!("multipart expected, got {other:?}"),
    }
}

#[test]
fn ac_03_d_basic_auth_becomes_basic() {
    let imported = parse_fixture("shop.v4.json");
    match &request(shop(&imported), &["Orders", "List"]).auth {
        Auth::Basic(basic) => {
            assert_eq!(basic.username, "a");
            assert_eq!(basic.password, "p");
        }
        other => panic!("basic expected, got {other:?}"),
    }
}

#[test]
fn ac_03_d_bearer_auth_becomes_bearer() {
    let imported = parse_fixture("shop.v4.json");
    let auth = &request(shop(&imported), &["Orders", "Create"]).auth;
    assert!(
        matches!(auth, Auth::Bearer(_)),
        "bearer expected, got {auth:?}"
    );
}

#[test]
fn ac_03_d_ntlm_auth_becomes_none_with_auth_unsupported_warning() {
    let imported = parse_fixture("shop.v4.json");
    assert_eq!(
        request(shop(&imported), &["Orders", "Legacy"]).auth,
        Auth::None
    );
    warning_with(&imported, "import.auth_unsupported", "kind", "ntlm");
}

#[test]
fn ac_03_d_hawk_auth_becomes_none_with_auth_unsupported_warning() {
    let imported = parse_fixture("shop.v4.json");
    assert_eq!(
        request(shop(&imported), &["Orders", "Hawk"]).auth,
        Auth::None
    );
    warning_with(&imported, "import.auth_unsupported", "kind", "hawk");
}

#[test]
fn ac_03_d_disabled_header_becomes_enabled_false() {
    let imported = parse_fixture("shop.v4.json");
    let list = request(shop(&imported), &["Orders", "List"]);
    assert!(!enabled(&list.headers, "X-Trace"));
    assert!(enabled(&list.headers, "Accept"));
}

#[test]
fn ac_03_d_disabled_param_becomes_enabled_false() {
    let imported = parse_fixture("shop.v4.json");
    let list = request(shop(&imported), &["Orders", "List"]);
    assert!(!enabled(&list.params, "debug"));
    assert!(enabled(&list.params, "page"));
}

// AC-03.e

#[test]
fn ac_03_e_edge_grpc_request_skipped_with_kind_grpc() {
    let imported = parse_fixture("shop.v4.json");
    warning_with(&imported, "import.resource_skipped", "kind", "grpc");
}

#[test]
fn websocket_request_imports_as_websocket() {
    let imported = parse_fixture("shop.v4.json");
    let feed = request(shop(&imported), &["Feed"]);
    assert_eq!(feed.kind, sendrook_model::RequestKind::Websocket);
    assert_eq!(feed.url, "wss://api.shop.test/feed");
}

#[test]
fn ac_03_e_each_unsupported_resource_has_one_resource_skipped_warning_with_location() {
    // The fixture holds exactly one resource of each unsupported kind.
    let imported = parse_fixture("shop.v4.json");
    for kind in SKIPPED_KINDS {
        warning_with(&imported, "import.resource_skipped", "kind", kind);
        let count = warnings(&imported, "import.resource_skipped")
            .iter()
            .filter(|w| arg(w, "kind") == Some(kind))
            .count();
        assert_eq!(count, 1, "one warning per {kind} resource");
    }
}

#[test]
fn ac_03_e_rest_still_imports() {
    let imported = parse_fixture("shop.v4.json");
    let collection = shop(&imported);
    for path in [
        &["Login"][..],
        &["Upload"],
        &["Orders", "Create"],
        &["Orders", "List"],
        &["Orders", "Legacy"],
        &["Orders", "Hawk"],
    ] {
        request(collection, path);
    }
}

// AC-03.f

#[test]
fn ac_03_f_v5_yaml_collections_equal_v4_after_renumbering() {
    let v4 = common::renumber(parse_fixture("shop.v4.json"));
    let v5 = common::renumber(parse_fixture("shop.v5.yaml"));
    assert!(!v4.collections.is_empty(), "v4 imported nothing");
    assert_eq!(v5.collections, v4.collections);
}

#[test]
fn ac_03_f_v5_yaml_environments_equal_v4_after_renumbering() {
    let v4 = common::renumber(parse_fixture("shop.v4.json"));
    let v5 = common::renumber(parse_fixture("shop.v5.yaml"));
    assert!(!v4.environments.is_empty(), "v4 imported no environment");
    assert_eq!(v5.environments, v4.environments);
}

// AC-03.g

#[test]
fn ac_03_g_edge_export_format_3_is_unsupported_version() {
    let bytes = br#"{"_type": "export", "__export_format": 3, "__export_date": "2018-01-01T00:00:00.000Z", "__export_source": "insomnia.desktop.app:v5.12.0", "resources": []}"#;
    let err: ImportError = match insomnia::parse(bytes) {
        Ok(imported) => panic!("format 3 must be rejected, got {imported:?}"),
        Err(err) => err,
    };
    assert_eq!(err.code(), "import.unsupported_version");
    let args = err.args();
    assert_eq!(args.get("format").map(String::as_str), Some("insomnia"));
    assert_eq!(args.get("version").map(String::as_str), Some("3"));
}
