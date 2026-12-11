//! AC-04: OpenAPI 3.0 / 3.1 → `Imported` through `openapi::parse` (petstore from the
//! OpenAPI Initiative + a hand-built edge document), and AC-15.c (petstore source and
//! license recorded next to the shared OpenAPI fixtures).

use sendrook_import::{ImportFormat, Imported, openapi};
use sendrook_model::{
    ApiKeyAuth, Auth, AuthPlacement, BasicAuth, BearerAuth, Body, Collection, RawLang, Request,
};
use serde_json::json;

use crate::helpers::*;

fn petstore() -> Imported {
    openapi::parse(&fixture("petstore.yaml")).unwrap_or_else(|e| panic!("petstore: {e:?}"))
}

fn edge() -> Imported {
    openapi::parse(&fixture("edge.openapi.yaml")).unwrap_or_else(|e| panic!("edge: {e:?}"))
}

fn json_body(r: &Request) -> serde_json::Value {
    match &r.body {
        Body::Raw { lang, text, .. } => {
            assert_eq!(*lang, RawLang::Json, "{}", r.name);
            serde_json::from_str(text).unwrap_or_else(|e| panic!("{}: {e}: {text}", r.name))
        }
        other => panic!("{}: body {other:?}", r.name),
    }
}

fn base_url(c: &Collection) -> &str {
    c.variables
        .iter()
        .find(|v| v.key == "baseUrl")
        .map(|v| v.value.as_str())
        .unwrap_or_else(|| panic!("no baseUrl in {:?}", c.variables))
}

fn assert_petstore_shape(imported: &Imported) {
    assert_eq!(imported.collections.len(), 1);
    let c = &imported.collections[0];
    assert_eq!(c.name, "Swagger Petstore");
    assert_eq!(base_url(c), "http://petstore.swagger.io/v1");
    let pets = folder(&c.items, "pets");
    assert_eq!(
        names(&pets.items),
        ["List all pets", "Create a pet", "Info for a specific pet"]
    );
    let methods: Vec<&str> = all_requests(&pets.items)
        .iter()
        .map(|r| r.method.as_str())
        .collect();
    assert_eq!(methods, ["GET", "POST", "GET"]);
}

#[test]
fn ac04_a_petstore_collection_base_url_tag_folder_and_summary_names() {
    assert_petstore_shape(&petstore());
}

#[test]
fn ac04_a_name_falls_back_to_operation_id_then_method_path() {
    let imported = edge();
    let c = &imported.collections[0];
    assert_eq!(request(c, "listNodes").method, "GET");
    assert_eq!(request(c, "GET /health").method, "GET");
}

#[test]
fn ac04_b_path_params_and_query_params() {
    let imported = petstore();
    let c = &imported.collections[0];
    let info = request(c, "Info for a specific pet");
    assert_eq!(info.url, "{{baseUrl}}/pets/:petId");
    let keys: Vec<&str> = info.path_params.iter().map(|p| p.key.as_str()).collect();
    assert_eq!(keys, ["petId"]);

    let list = request(c, "List all pets");
    assert_eq!(list.url, "{{baseUrl}}/pets");
    assert_eq!(kvs(&list.params), [kv_row("limit", "", false)]);

    let edge = edge();
    let ext = request(&edge.collections[0], "External");
    assert_eq!(kvs(&ext.params), [kv_row("limit", "20", true)]);
}

#[test]
fn ac04_c_local_refs_resolved_and_body_from_example_or_schema() {
    let imported = petstore();
    let create = request(&imported.collections[0], "Create a pet");
    assert_eq!(
        json_body(create),
        json!({"id": 0, "name": "string", "tag": "string"})
    );
    assert!(
        create
            .headers
            .iter()
            .any(|h| h.key.eq_ignore_ascii_case("Content-Type") && h.value == "application/json"),
        "{:?}",
        create.headers
    );

    let edge = edge();
    let c = &edge.collections[0];
    let node = request(c, "Create node");
    assert_eq!(json_body(node), json!({"name": "root"}));
    assert!(
        node.headers
            .iter()
            .any(|h| h.key.eq_ignore_ascii_case("Content-Type") && h.value == "application/json"),
        "{:?}",
        node.headers
    );
    let ext = request(c, "External");
    assert!(
        ext.headers.iter().any(|h| h.key == "X-Req"),
        "header parameter: {:?}",
        ext.headers
    );
}

#[test]
fn ac04_d_response_examples_and_description() {
    let imported = edge();
    let node = request(&imported.collections[0], "Create node");
    assert_eq!(node.description, "Creates a node.");
    let of_node: Vec<_> = imported
        .examples
        .iter()
        .filter(|e| e.example.request_id == node.id)
        .collect();
    assert_eq!(of_node.len(), 1, "{:?}", imported.examples.len());
    assert_eq!(of_node[0].example.response.status, 201);
    let body: serde_json::Value = serde_json::from_slice(&of_node[0].body).unwrap();
    assert_eq!(body, json!({"id": 7}));
}

#[test]
fn ac04_e_openapi_3_1_same_requests_and_nullable_type_as_string() {
    let imported = openapi::parse(&fixture("petstore31.yaml")).unwrap();
    assert_petstore_shape(&imported);
    let create = request(&imported.collections[0], "Create a pet");
    assert_eq!(
        json_body(create),
        json!({"id": 0, "name": "string", "tag": "string"})
    );
    let via = sendrook_import::parse(ImportFormat::OpenApi3, &fixture("petstore31.yaml")).unwrap();
    assert_petstore_shape(&via);
}

#[test]
fn ac04_f_cycle_external_ref_second_server_and_untagged_operation() {
    let imported = edge();
    let c = &imported.collections[0];
    let cycle = warning_where(
        &imported.warnings,
        "import.ref_cycle",
        "ref",
        "#/components/schemas/Node",
    );
    assert!(!arg(cycle, "location").is_empty());
    let ext = warning_where(
        &imported.warnings,
        "import.external_ref",
        "ref",
        "other.yaml#/X",
    );
    assert!(!arg(ext, "location").is_empty());
    warning_where(
        &imported.warnings,
        "import.server_ignored",
        "url",
        "https://backup.edge.test/v1",
    );
    assert_eq!(base_url(c), "https://api.edge.test/v1");
    assert!(
        names(&c.items).contains(&"GET /health"),
        "untagged operation at the root: {:?}",
        names(&c.items)
    );
    assert!(
        matches!(request(c, "Plant tree").body, Body::Raw { .. }),
        "{:?}",
        request(c, "Plant tree").body
    );
}

#[test]
fn ac04_g_security_schemes_to_auth() {
    let imported = edge();
    let c = &imported.collections[0];
    assert!(
        matches!(&c.auth, Auth::Bearer(BearerAuth { token, .. }) if token.is_empty()),
        "root security: {:?}",
        c.auth
    );
    assert!(
        matches!(&request(c, "External").auth,
            Auth::Basic(BasicAuth { username, password, .. }) if username.is_empty() && password.is_empty()),
        "{:?}",
        request(c, "External").auth
    );
    assert!(
        matches!(&request(c, "Keys").auth,
            Auth::ApiKey(ApiKeyAuth { key, value, add_to: AuthPlacement::Query, .. })
                if key == "api_key" && value.is_empty()),
        "{:?}",
        request(c, "Keys").auth
    );
    assert_eq!(request(c, "OAuth").auth, Auth::None);
    warning_where(
        &imported.warnings,
        "import.auth_unsupported",
        "kind",
        "oauth2",
    );
    assert_eq!(request(c, "Create node").auth, Auth::None);
    assert_eq!(request(c, "listNodes").auth, Auth::Inherit);
}

#[test]
fn ac04_h_swagger_2_is_not_openapi_3() {
    let bytes = fixture("swagger2.json");
    let (code, args) = err_of(openapi::parse(&bytes));
    assert_eq!(code, "import.unsupported_version");
    assert_eq!(args.get("format").map(String::as_str), Some("swagger"));
    assert_eq!(args.get("version").map(String::as_str), Some("2.0"));
    assert_eq!(
        sendrook_import::detect(&bytes, "swagger.json").unwrap(),
        sendrook_import::ImportFormat::Swagger2
    );
}

#[test]
fn ac15_c_openapi_fixture_source_and_license_recorded() {
    let path = shared_fixture("openapi/SOURCE.txt");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert!(
        text.contains("https://"),
        "no source URL in {}",
        path.display()
    );
    assert!(
        text.contains("petstore"),
        "petstore not named in {}",
        path.display()
    );
    assert!(
        text.contains("Apache-2.0"),
        "no license in {}",
        path.display()
    );
}
