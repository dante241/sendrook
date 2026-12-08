//! OpenAPI 3.0/3.1 documents (`openapi`).

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use sendrook_import::{Imported, openapi};
use sendrook_model::{Auth, AuthPlacement, Body, Collection, Diagnostic, Item, RawLang, Request};

fn fixture_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/openapi")
        .join(name)
}

fn fixture(name: &str) -> Imported {
    openapi::parse(&std::fs::read(fixture_path(name)).unwrap()).unwrap()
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

fn folder_items<'a>(items: &'a [Item], name: &str) -> &'a [Item] {
    items
        .iter()
        .find_map(|i| match i {
            Item::Folder(f) if f.name == name => Some(f.items.as_slice()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no folder {name} in {items:?}"))
}

fn requests(items: &[Item]) -> Vec<&Request> {
    items
        .iter()
        .filter_map(|i| match i {
            Item::Request(r) => Some(r),
            Item::Folder(_) => None,
        })
        .collect()
}

/// The request named `name` anywhere in the collection tree.
fn find<'a>(items: &'a [Item], name: &str) -> Option<&'a Request> {
    items.iter().find_map(|i| match i {
        Item::Request(r) if r.name == name => Some(r),
        Item::Request(_) => None,
        Item::Folder(f) => find(&f.items, name),
    })
}

fn request<'a>(imported: &'a Imported, name: &str) -> &'a Request {
    let collection = only_collection(imported);
    find(&collection.items, name)
        .unwrap_or_else(|| panic!("no request {name} in {:?}", collection.items))
}

fn method_and_names(items: &[Item]) -> HashSet<(String, String)> {
    requests(items)
        .into_iter()
        .map(|r| (r.name.clone(), r.method.clone()))
        .collect()
}

fn raw_json(req: &Request) -> serde_json::Value {
    match &req.body {
        Body::Raw { lang, text, .. } => {
            assert_eq!(*lang, RawLang::Json, "{}: body lang", req.name);
            serde_json::from_str(text)
                .unwrap_or_else(|e| panic!("{}: body {text:?} is not JSON: {e}", req.name))
        }
        other => panic!("{}: expected raw JSON body, got {other:?}", req.name),
    }
}

fn assert_json_content_type(req: &Request) {
    assert!(
        req.headers
            .iter()
            .any(|h| h.key.eq_ignore_ascii_case("Content-Type") && h.value == "application/json"),
        "{}: no Content-Type: application/json in {:?}",
        req.name,
        req.headers
    );
}

/// The warning with `code` whose `arg` equals `value`; its `location` must be non-empty.
fn warning<'a>(imported: &'a Imported, code: &str, arg: &str, value: &str) -> &'a Diagnostic {
    let w = imported
        .warnings
        .iter()
        .find(|w| w.code == code && w.args.get(arg).map(String::as_str) == Some(value))
        .unwrap_or_else(|| panic!("no {code} with {arg}={value} in {:?}", imported.warnings));
    assert!(
        w.args.get("location").is_some_and(|l| !l.is_empty()),
        "{code} has no location: {w:?}"
    );
    w
}

fn param<'a>(req: &'a Request, key: &str) -> &'a sendrook_model::KeyValue {
    req.params
        .iter()
        .find(|p| p.key == key)
        .unwrap_or_else(|| panic!("{}: no param {key} in {:?}", req.name, req.params))
}

fn base_url(collection: &Collection) -> Option<&str> {
    collection
        .variables
        .iter()
        .find(|v| v.key == "baseUrl")
        .map(|v| v.value.as_str())
}

fn pets_requests() -> HashSet<(String, String)> {
    [
        ("List all pets", "GET"),
        ("Create a pet", "POST"),
        ("Info for a specific pet", "GET"),
    ]
    .into_iter()
    .map(|(n, m)| (n.to_owned(), m.to_owned()))
    .collect()
}

#[test]
fn ac_04_a_petstore_collection_named_after_info_title() {
    let imported = fixture("petstore.yaml");
    assert_eq!(only_collection(&imported).name, "Swagger Petstore");
}

#[test]
fn ac_04_a_petstore_base_url_variable_from_first_server() {
    let imported = fixture("petstore.yaml");
    assert_eq!(
        base_url(only_collection(&imported)),
        Some("http://petstore.swagger.io/v1")
    );
}

#[test]
fn ac_04_a_petstore_folder_pets_holds_three_requests_named_by_summary() {
    let imported = fixture("petstore.yaml");
    let pets = folder_items(&only_collection(&imported).items, "pets");
    assert_eq!(requests(pets).len(), 3, "pets: {pets:?}");
    assert_eq!(method_and_names(pets), pets_requests());
}

#[test]
fn ac_04_a_without_summary_name_is_operation_id() {
    let imported = fixture("edge.yaml");
    assert_eq!(request(&imported, "listThings").method, "GET");
}

#[test]
fn ac_04_a_without_summary_or_operation_id_name_is_method_and_path() {
    let imported = fixture("edge.yaml");
    assert_eq!(request(&imported, "GET /health").method, "GET");
}

#[test]
fn ac_04_b_path_template_becomes_colon_param_with_path_params() {
    let imported = fixture("petstore.yaml");
    let req = request(&imported, "Info for a specific pet");
    assert_eq!(req.url, "{{baseUrl}}/pets/:petId");
    assert!(
        req.path_params.iter().any(|p| p.key == "petId"),
        "path_params: {:?}",
        req.path_params
    );
}

#[test]
fn ac_04_b_query_without_example_or_default_is_empty_and_optional_disabled() {
    let imported = fixture("petstore.yaml");
    let limit = param(request(&imported, "List all pets"), "limit");
    assert_eq!(limit.value, "");
    assert!(!limit.enabled, "optional query is disabled: {limit:?}");
}

#[test]
fn ac_04_b_query_value_prefers_example_over_default() {
    let imported = fixture("edge.yaml");
    let page = param(request(&imported, "listThings"), "page");
    assert_eq!(page.value, "2");
    assert!(!page.enabled, "required: false → disabled: {page:?}");
}

#[test]
fn ac_04_b_query_value_falls_back_to_default_and_required_is_enabled() {
    let imported = fixture("edge.yaml");
    let size = param(request(&imported, "listThings"), "size");
    assert_eq!(size.value, "20");
    assert!(size.enabled, "required: true → enabled: {size:?}");
}

#[test]
fn ac_04_b_query_without_example_default_or_required_is_empty_disabled() {
    let imported = fixture("edge.yaml");
    let q = param(request(&imported, "listThings"), "q");
    assert_eq!(q.value, "");
    assert!(!q.enabled, "{q:?}");
}

#[test]
fn ac_04_c_schema_ref_body_generated_with_content_type() {
    let imported = fixture("petstore.yaml");
    let req = request(&imported, "Create a pet");
    let body = raw_json(req);
    assert_eq!(body["id"], 0, "Pet.id integer → 0: {body}");
    assert_eq!(
        body["name"], "string",
        "Pet.name string → \"string\": {body}"
    );
    assert_json_content_type(req);
}

#[test]
fn ac_04_c_generated_body_scalar_and_array_values() {
    let imported = fixture("edge.yaml");
    let req = request(&imported, "Replace thing");
    let body = raw_json(req);
    assert_eq!(body["name"], "string", "{body}");
    assert_eq!(body["count"].as_f64(), Some(0.0), "integer → 0: {body}");
    assert_eq!(body["price"].as_f64(), Some(0.0), "number → 0: {body}");
    assert_eq!(body["active"], false, "{body}");
    assert_eq!(body["labels"], serde_json::json!(["string"]), "{body}");
    assert_json_content_type(req);
}

#[test]
fn ac_04_c_request_bodies_ref_resolved_and_example_used() {
    let imported = fixture("edge.yaml");
    let req = request(&imported, "Create thing");
    assert_eq!(
        raw_json(req),
        serde_json::json!({"name": "widget", "count": 3})
    );
    assert_json_content_type(req);
}

#[test]
fn ac_04_c_parameters_ref_resolved() {
    let imported = fixture("edge.yaml");
    param(request(&imported, "listThings"), "page");
}

#[test]
fn ac_04_c_responses_ref_resolved_into_examples() {
    let imported = fixture("edge.yaml");
    let id = request(&imported, "Get thing").id;
    let ok: Vec<_> = imported
        .examples
        .iter()
        .filter(|e| e.example.request_id == id && e.example.response.status == 200)
        .collect();
    assert_eq!(ok.len(), 2, "one per media of the $ref'd 200: {ok:?}");
    assert!(
        ok.iter().any(
            |e| serde_json::from_slice::<serde_json::Value>(&e.body).ok()
                == Some(serde_json::json!({"id": 1}))
        ),
        "200 application/json example body: {ok:?}"
    );
}

#[test]
fn ac_04_d_one_example_per_status_and_media_with_body() {
    let imported = fixture("edge.yaml");
    let id = request(&imported, "Get thing").id;
    let mine: Vec<_> = imported
        .examples
        .iter()
        .filter(|e| e.example.request_id == id)
        .collect();
    let mut statuses: Vec<u16> = mine.iter().map(|e| e.example.response.status).collect();
    statuses.sort_unstable();
    assert_eq!(statuses, [200, 200, 404], "examples: {mine:?}");
    assert!(
        mine.iter().all(|e| !e.body.is_empty()),
        "every example has a body: {mine:?}"
    );
    assert!(
        mine.iter().any(|e| e.example.response.status == 404
            && serde_json::from_slice::<serde_json::Value>(&e.body).ok()
                == Some(serde_json::json!({"code": 404}))),
        "404 example body: {mine:?}"
    );
}

#[test]
fn ac_04_d_operation_description_becomes_request_description() {
    let imported = fixture("edge.yaml");
    assert_eq!(
        request(&imported, "Get thing").description,
        "Fetch one thing."
    );
}

#[test]
fn ac_04_e_petstore_3_1_has_the_same_three_requests() {
    let imported = fixture("petstore-3.1.yaml");
    let collection = only_collection(&imported);
    let all: HashSet<_> = {
        let mut out = HashSet::new();
        let mut stack: Vec<&[Item]> = vec![&collection.items];
        while let Some(items) = stack.pop() {
            for item in items {
                match item {
                    Item::Request(r) => {
                        out.insert((r.name.clone(), r.method.clone()));
                    }
                    Item::Folder(f) => stack.push(&f.items),
                }
            }
        }
        out
    };
    assert_eq!(all, pets_requests());
}

#[test]
fn ac_04_e_nullable_string_type_list_treated_as_string() {
    let imported = fixture("petstore-3.1.yaml");
    let body = raw_json(request(&imported, "Create a pet"));
    assert_eq!(
        body["name"], "string",
        "[\"string\", \"null\"] → string: {body}"
    );
}

#[test]
fn ac_04_f_schema_cycle_terminates_with_ref_cycle_warning() {
    let imported = fixture("edge.yaml");
    request(&imported, "Create node");
    warning(
        &imported,
        "import.ref_cycle",
        "ref",
        "#/components/schemas/Node",
    );
}

#[test]
fn ac_04_f_external_ref_warns() {
    let imported = fixture("edge.yaml");
    warning(&imported, "import.external_ref", "ref", "other.yaml#/X");
}

#[test]
fn ac_04_f_two_servers_use_first_and_warn_about_second() {
    let imported = fixture("edge.yaml");
    assert_eq!(
        base_url(only_collection(&imported)),
        Some("https://api.edge.test/v1")
    );
    warning(
        &imported,
        "import.server_ignored",
        "url",
        "https://staging.edge.test/v1",
    );
}

#[test]
fn ac_04_f_untagged_operation_sits_at_collection_root() {
    let imported = fixture("edge.yaml");
    let root = requests(&only_collection(&imported).items);
    assert!(
        root.iter().any(|r| r.name == "GET /health"),
        "root requests: {root:?}"
    );
}

#[test]
fn ac_04_g_root_security_http_basic_is_empty_collection_basic() {
    let imported = fixture("edge.yaml");
    match &only_collection(&imported).auth {
        Auth::Basic(b) => {
            assert_eq!(b.username, "");
            assert_eq!(b.password, "");
        }
        other => panic!("collection auth: {other:?}"),
    }
}

#[test]
fn ac_04_g_http_bearer_is_empty_bearer() {
    let imported = fixture("edge.yaml");
    match &request(&imported, "Create thing").auth {
        Auth::Bearer(b) => assert_eq!(b.token, ""),
        other => panic!("bearer auth: {other:?}"),
    }
}

#[test]
fn ac_04_g_api_key_in_header() {
    let imported = fixture("edge.yaml");
    match &request(&imported, "Get thing").auth {
        Auth::ApiKey(k) => {
            assert_eq!(k.key, "X-Api-Key");
            assert_eq!(k.value, "");
            assert_eq!(k.add_to, AuthPlacement::Header);
        }
        other => panic!("api key auth: {other:?}"),
    }
}

#[test]
fn ac_04_g_api_key_in_query() {
    let imported = fixture("edge.yaml");
    match &request(&imported, "Replace thing").auth {
        Auth::ApiKey(k) => {
            assert_eq!(k.key, "api_key");
            assert_eq!(k.value, "");
            assert_eq!(k.add_to, AuthPlacement::Query);
        }
        other => panic!("api key auth: {other:?}"),
    }
}

#[test]
fn ac_04_g_oauth2_is_none_with_auth_unsupported() {
    let imported = fixture("edge.yaml");
    assert_eq!(request(&imported, "Create node").auth, Auth::None);
    warning(&imported, "import.auth_unsupported", "kind", "oauth2");
}

#[test]
fn ac_04_g_open_id_connect_is_none_with_auth_unsupported() {
    let imported = fixture("edge.yaml");
    assert_eq!(request(&imported, "External").auth, Auth::None);
    warning(
        &imported,
        "import.auth_unsupported",
        "kind",
        "openIdConnect",
    );
}

#[test]
fn ac_04_g_mutual_tls_is_none_with_auth_unsupported() {
    let imported = fixture("edge.yaml");
    assert_eq!(request(&imported, "Mutual").auth, Auth::None);
    warning(&imported, "import.auth_unsupported", "kind", "mutualTLS");
}

#[test]
fn ac_04_g_empty_operation_security_is_none() {
    let imported = fixture("edge.yaml");
    assert_eq!(request(&imported, "listThings").auth, Auth::None);
}

#[test]
fn ac_04_g_undeclared_operation_security_inherits() {
    let imported = fixture("edge.yaml");
    assert_eq!(request(&imported, "Legacy").auth, Auth::Inherit);
}

#[test]
fn ac_04_h_swagger_2_0_is_unsupported_version() {
    let err = openapi::parse(
        br#"{"swagger": "2.0", "info": {"title": "Old", "version": "1"}, "paths": {}}"#,
    )
    .unwrap_err();
    assert_eq!(err.code(), "import.unsupported_version");
    let args = err.args();
    assert_eq!(args.get("format").map(String::as_str), Some("swagger"));
    assert_eq!(args.get("version").map(String::as_str), Some("2.0"));
}

#[test]
fn ac_15_c_source_file_names_url_and_license() {
    let source = std::fs::read_to_string(fixture_path("SOURCE.txt")).unwrap();
    assert!(
        source.contains("https://github.com/OAI/OpenAPI-Specification"),
        "{source}"
    );
    assert!(source.contains("Apache-2.0"), "{source}");
}
