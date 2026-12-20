//! OpenAPI 3.0/3.1 documents (`openapi`).

use crate::common;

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

/// `PETS_V1` of the shared fixtures, verbatim.
const PETS_V1: &str = r#"openapi: 3.0.3
info:
  title: Pets API
  version: 1.0.0
  description: Pets of the **demo** store.
servers:
  - url: https://pets.example.test/v1
tags:
  - name: pets
    description: Pet operations
paths:
  /pets:
    get:
      tags: [pets]
      operationId: listPets
      summary: List pets
      parameters:
        - name: limit
          in: query
          schema:
            type: integer
      responses:
        '200':
          description: OK
          content:
            application/json:
              example: [{id: 1, name: Rex}]
    post:
      tags: [pets]
      operationId: createPet
      summary: Create pet
      requestBody:
        content:
          application/json:
            example: {name: Rex}
      responses:
        '201':
          description: Created
  /pets/{id}:
    get:
      tags: [pets]
      operationId: getPet
      summary: Get pet
      parameters:
        - name: id
          in: path
          required: true
          schema:
            type: string
      responses:
        '200':
          description: OK
"#;

/// `PETS_V1` decoded with `openapi::decode`, the public decoder the contract names
/// (Hợp đồng chung › Crate `sendrook-spec`: "decode qua `sendrook_import::openapi::decode`").
fn pets_v1() -> serde_json::Value {
    openapi::decode(PETS_V1.as_bytes()).unwrap()
}

/// A document whose `components.schemas` are `schemas`.
fn with_schemas(schemas: serde_json::Value) -> serde_json::Value {
    serde_json::json!({
        "openapi": "3.0.3",
        "info": {"title": "T", "version": "1"},
        "paths": {},
        "components": {"schemas": schemas}
    })
}

// AC-10.g
#[test]
fn refs_resolve_follows_local_and_reports_missing_cycle_external() {
    let root = with_schemas(serde_json::json!({
        "Pet": {"type": "object"},
        "Alias": {"$ref": "#/components/schemas/Pet"},
        "A": {"$ref": "#/components/schemas/B"},
        "B": {"$ref": "#/components/schemas/A"}
    }));
    assert_eq!(
        openapi::resolve(&root, "#/components/schemas/Alias"),
        Ok(&serde_json::json!({"type": "object"}))
    );
    assert_eq!(
        openapi::resolve(&root, "#/nope"),
        Err(openapi::RefIssue::Missing)
    );
    assert_eq!(
        openapi::resolve(&root, "#/components/schemas/A"),
        Err(openapi::RefIssue::Cycle)
    );
    assert_eq!(
        openapi::resolve(&root, "./x.yaml#/a"),
        Err(openapi::RefIssue::External)
    );
}

// AC-09.a, AC-09.d: a broken `$ref` in a component nobody uses is still reported.
#[test]
fn refs_missing_target_in_unused_component() {
    let root = with_schemas(serde_json::json!({
        "Unused": {"type": "object", "properties": {"x": {"$ref": "#/components/schemas/Nope"}}}
    }));
    assert_eq!(
        openapi::refs(&root),
        vec![(
            "/components/schemas/Unused/properties/x".to_owned(),
            "#/components/schemas/Nope".to_owned(),
            openapi::RefIssue::Missing
        )]
    );
}

// AC-09.b: one issue per `$ref` node of the loop.
#[test]
fn refs_cycle_reports_each_node_of_the_loop() {
    let root = with_schemas(serde_json::json!({
        "A": {"$ref": "#/components/schemas/B"},
        "B": {"$ref": "#/components/schemas/A"}
    }));
    let mut got = openapi::refs(&root);
    got.sort_by(|a, b| a.0.cmp(&b.0));
    let want = vec![
        (
            "/components/schemas/A".to_owned(),
            "#/components/schemas/B".to_owned(),
            openapi::RefIssue::Cycle,
        ),
        (
            "/components/schemas/B".to_owned(),
            "#/components/schemas/A".to_owned(),
            openapi::RefIssue::Cycle,
        ),
    ];
    assert_eq!(got, want);
}

// AC-09.c
#[test]
fn refs_external_is_reported_without_reading_it() {
    let root = with_schemas(serde_json::json!({
        "Ext": {"$ref": "./common.yaml#/X"}
    }));
    assert_eq!(
        openapi::refs(&root),
        vec![(
            "/components/schemas/Ext".to_owned(),
            "./common.yaml#/X".to_owned(),
            openapi::RefIssue::External
        )]
    );
}

// AC-09.e: a percent-encoded `$ref` to a real path resolves; a valid recursive schema is fine.
#[test]
fn refs_percent_encoded_and_recursive_refs_are_not_broken() {
    let mut root = pets_v1();
    root["components"] = serde_json::json!({
        "schemas": {
            "Node": {"type": "object", "properties": {"next": {"$ref": "#/components/schemas/Node"}}}
        },
        "pathItems": {"Alias": {"$ref": "#/paths/~1pets~1%7Bid%7D"}}
    });
    assert_eq!(openapi::refs(&root), vec![]);
    assert_eq!(
        openapi::resolve(&root, "#/paths/~1pets~1%7Bid%7D"),
        Ok(&root["paths"]["/pets/{id}"])
    );
}

// AC-10.c
#[test]
fn operations_follow_paths_then_method_order() {
    let root = pets_v1();
    let ops = openapi::operations(&root);
    let got: Vec<_> = ops
        .iter()
        .map(|o| (o.method, o.path.as_str(), o.pointer.as_str()))
        .collect();
    assert_eq!(
        got,
        vec![
            ("get", "/pets", "/paths/~1pets/get"),
            ("post", "/pets", "/paths/~1pets/post"),
            ("get", "/pets/{id}", "/paths/~1pets~1{id}/get"),
        ]
    );
    assert_eq!(ops[0].op, &root["paths"]["/pets"]["get"]);
}

// AC-10.f
#[test]
fn operations_include_a_referenced_path_item() {
    let root = serde_json::json!({
        "openapi": "3.1.0",
        "info": {"title": "T", "version": "1"},
        "paths": {"/things": {"$ref": "#/components/pathItems/P"}},
        "components": {"pathItems": {"P": {"get": {"responses": {"200": {"description": "OK"}}}}}}
    });
    let ops = openapi::operations(&root);
    let got: Vec<_> = ops.iter().map(|o| (o.method, o.path.as_str())).collect();
    assert_eq!(got, vec![("get", "/things")]);
    assert_eq!(ops[0].op, &root["components"]["pathItems"]["P"]["get"]);
}

// AC-10.e
#[test]
fn operations_key_is_upper_method_and_path() {
    assert_eq!(
        openapi::operation_key("get", "/users/{id}"),
        "GET /users/{id}"
    );
}

// AC-10.b
#[test]
fn generate_imported_equals_from_value() {
    let root = pets_v1();
    let generated = openapi::generate(&root).unwrap().imported;
    let imported = openapi::from_value(&root).unwrap();
    assert_eq!(common::renumber(generated), common::renumber(imported));
}

// AC-10.d
#[test]
fn generate_links_requests_to_operations_and_folders_to_tags() {
    let generated = openapi::generate(&pets_v1()).unwrap();
    let collection = only_collection(&generated.imported);
    let id_of = |name: &str| request(&generated.imported, name).id;
    let origins: HashSet<_> = generated.origins.iter().cloned().collect();
    let want: HashSet<_> = [
        (id_of("List pets"), "GET /pets".to_owned()),
        (id_of("Create pet"), "POST /pets".to_owned()),
        (id_of("Get pet"), "GET /pets/{id}".to_owned()),
    ]
    .into_iter()
    .collect();
    assert_eq!(generated.origins.len(), 3);
    assert_eq!(origins, want);
    let folder = collection
        .items
        .iter()
        .find_map(|i| match i {
            Item::Folder(f) if f.name == "pets" => Some(f.id),
            _ => None,
        })
        .unwrap();
    assert_eq!(generated.tags, vec![(folder, "pets".to_owned())]);
}

// AC-10.h
#[test]
fn export_har_and_openapi_ignore_openapi_extra() {
    fn mark(items: &mut [Item]) {
        for item in items {
            match item {
                Item::Folder(f) => {
                    f.extra
                        .insert("openapi".into(), serde_json::json!({"tag": "pets"}));
                    mark(&mut f.items);
                }
                Item::Request(r) => {
                    r.extra.insert(
                        "openapi".into(),
                        serde_json::json!({"operation": "GET /pets"}),
                    );
                }
            }
        }
    }
    let generated = openapi::generate(&pets_v1()).unwrap();
    let mut collection = only_collection(&generated.imported).clone();
    collection.extra.insert(
        "openapi".into(),
        serde_json::json!({"spec": "specs/pets.yaml", "spec_hash": "0123456789abcdef"}),
    );
    mark(&mut collection.items);
    for exported in [
        sendrook_import::export::har::export(&collection, &[]),
        sendrook_import::export::openapi::export(&collection, &[]),
    ] {
        let dropped: Vec<_> = exported
            .warnings
            .iter()
            // The `format` arg names the exporter (`openapi3`), not the dropped field: every
            // other arg and the message must not mention `openapi`.
            .filter(|d| {
                d.code == "export.field_dropped"
                    && (d.message.contains("openapi")
                        || d.args
                            .iter()
                            .any(|(k, v)| k != "format" && v.contains("openapi")))
            })
            .collect();
        assert!(dropped.is_empty(), "{dropped:?}");
    }
}

// AC-10.a: the derives of the contract.
#[test]
fn generate_public_types_have_the_contract_derives() {
    fn clone_debug<T: Clone + std::fmt::Debug>(_: &T) {}
    fn copy_eq<T: Copy + PartialEq + Eq + std::fmt::Debug>(_: T) {}
    copy_eq(openapi::RefIssue::Missing);
    let root = pets_v1();
    clone_debug(&openapi::operations(&root)[0]);
    clone_debug(&openapi::generate(&root).unwrap());
}

// AC-10.a: `Resolver::parameters` derefs path item + operation parameters, the operation
// winning on the same `name` + `in`; `Resolver::example` reads the media example.
#[test]
fn generate_resolver_parameters_and_example() {
    let root = serde_json::json!({
        "openapi": "3.0.3",
        "info": {"title": "T", "version": "1"},
        "paths": {"/pets/{id}": {
            "parameters": [
                {"$ref": "#/components/parameters/Limit"},
                {"name": "id", "in": "path", "description": "shared"}
            ],
            "get": {
                "parameters": [{"name": "id", "in": "path", "description": "own"}],
                "responses": {"200": {"description": "OK"}}
            }
        }},
        "components": {"parameters": {"Limit": {"name": "limit", "in": "query"}}}
    });
    let item = &root["paths"]["/pets/{id}"];
    let mut resolver = openapi::Resolver::new(&root);
    // No order is set by the contract: compare membership only.
    let params = resolver.parameters(item, &item["get"]);
    assert_eq!(params.len(), 2, "{params:?}");
    for want in [
        serde_json::json!({"name": "limit", "in": "query"}),
        serde_json::json!({"name": "id", "in": "path", "description": "own"}),
    ] {
        assert!(params.contains(&&want), "{want} not in {params:?}");
    }
    let media = serde_json::json!({"example": {"name": "Rex"}});
    assert_eq!(
        resolver.example(&media),
        Some(serde_json::json!({"name": "Rex"}))
    );
}

#[test]
fn resolver_examples_in_declaration_order_with_refs_resolved() {
    let root = serde_json::json!({
        "openapi": "3.1.0",
        "info": {"title": "Refs", "version": "1"},
        "paths": {},
        "components": {"examples": {"Bob": {"value": {"name": "Bob"}}}}
    });
    let media = serde_json::json!({
        "example": {"name": "ignored"},
        "examples": {
            "zed": {"value": {"name": "Zed"}},
            "broken": {"$ref": "#/components/examples/Missing"},
            "novalue": {"summary": "no value"},
            "bob": {"$ref": "#/components/examples/Bob"}
        }
    });
    assert_eq!(
        openapi::Resolver::new(&root).examples(&media),
        vec![
            ("zed".to_owned(), serde_json::json!({"name": "Zed"})),
            ("bob".to_owned(), serde_json::json!({"name": "Bob"})),
        ]
    );
}

#[test]
fn resolver_examples_of_a_media_without_examples_is_empty() {
    let root = serde_json::json!({});
    let media = serde_json::json!({"example": {"name": "Rex"}});
    assert!(openapi::Resolver::new(&root).examples(&media).is_empty());
}

#[test]
fn resolver_generate_ignores_examples_and_follows_refs() {
    let root = serde_json::json!({
        "components": {"schemas": {"Pet": {
            "type": "object",
            "properties": {"id": {"type": "integer"}, "tag": {"type": "string"}}
        }}}
    });
    let schema =
        serde_json::json!({"type": "array", "items": {"$ref": "#/components/schemas/Pet"}});
    assert_eq!(
        openapi::Resolver::new(&root).generate(&schema),
        serde_json::json!([{"id": 0, "tag": "string"}])
    );
}
