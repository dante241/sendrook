//! Collections → Postman v2.1 collection JSON (`export::postman`).

use crate::common;

use std::path::Path;

use sendrook_import::export::postman::{ExampleIn, export};
use sendrook_import::{Imported, postman};
use sendrook_model::{
    ApiKeyAuth, AssertOp, AssertTarget, Assertion, Auth, AuthPlacement, BearerAuth, Collection,
    Diagnostic, Example, ExampleBody, ExampleResponse, Exported, Extra, HttpVersion, Id, Item,
    Request, RequestSettings, from_yaml,
};
use serde_json::Value;

const SCHEMA: &str = "https://schema.getpostman.com/json/collection/v2.1.0/collection.json";
const MASKED_LOCATION: &str = "Shop API / Auth / Login.auth.password";
const DROPPED: &str = "export.assertions_dropped";

/// Two assertion rows whose data is easy to spot in the export.
fn assertion_rows(enabled: bool) -> Vec<Assertion> {
    let row = |target, op, expected: &str| Assertion {
        target,
        op,
        expected: expected.into(),
        enabled,
        extra: Extra::new(),
    };
    vec![
        row(AssertTarget::Status, AssertOp::Eq, "299"),
        row(
            AssertTarget::JsonPath {
                path: "$.sentinel_path".into(),
            },
            AssertOp::Contains,
            "sentinel-value",
        ),
    ]
}

/// Locations of the `export.assertions_dropped` warnings.
fn dropped_locations(exported: &Exported) -> Vec<&str> {
    exported
        .warnings
        .iter()
        .filter(|w| w.code == DROPPED)
        .map(|w| w.args.get("location").map_or("", String::as_str))
        .collect()
}

/// `location` names `request` in the form of the other export warnings.
fn names_request(location: &str, request: &str) -> bool {
    location == request || location.starts_with(&format!("{request}."))
}

#[test]
fn ac10_a_postman_drops_assertions_with_one_warning_per_request() {
    let mut collection = shop();
    find_mut(&mut collection.items, "Login").unwrap().assertions = assertion_rows(true);
    find_mut(&mut collection.items, "Get order")
        .unwrap()
        .assertions = assertion_rows(true);
    let exported = export(&collection, &[]);
    assert!(!exported.text.contains("sentinel"), "{}", exported.text);
    assert!(!exported.text.contains("assertions"), "{}", exported.text);
    let at = dropped_locations(&exported);
    assert_eq!(at.len(), 2, "{:?}", exported.warnings);
    for request in ["Shop API / Auth / Login", "Shop API / Orders / Get order"] {
        let hits = at.iter().filter(|l| names_request(l, request)).count();
        assert_eq!(hits, 1, "{request}: {at:?}");
    }
}

#[test]
fn ac10_c_postman_no_assertions_no_warning_and_disabled_rows_still_warn() {
    let plain = export(&shop(), &[]);
    assert!(dropped_locations(&plain).is_empty(), "{:?}", plain.warnings);

    let mut collection = shop();
    find_mut(&mut collection.items, "Get order")
        .unwrap()
        .assertions = assertion_rows(false);
    let exported = export(&collection, &[]);
    assert!(!exported.text.contains("sentinel"), "{}", exported.text);
    let at = dropped_locations(&exported);
    assert_eq!(at.len(), 1, "{:?}", exported.warnings);
    assert!(
        names_request(at[0], "Shop API / Orders / Get order"),
        "{at:?}"
    );
}

fn shop() -> Collection {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/postman_export/shop_api.yaml");
    from_yaml(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn find<'a>(items: &'a [Item], name: &str) -> Option<&'a Request> {
    items.iter().find_map(|i| match i {
        Item::Request(r) if r.name == name => Some(r),
        Item::Request(_) => None,
        Item::Folder(f) => find(&f.items, name),
    })
}

fn find_mut<'a>(items: &'a mut [Item], name: &str) -> Option<&'a mut Request> {
    items.iter_mut().find_map(|i| match i {
        Item::Request(r) if r.name == name => Some(r),
        Item::Request(_) => None,
        Item::Folder(f) => find_mut(&mut f.items, name),
    })
}

fn created_example(request_id: Id) -> Example {
    Example {
        id: Id::new(),
        request_id,
        name: "Created".into(),
        response: ExampleResponse {
            status: 201,
            reason: "Created".into(),
            version: HttpVersion::Http11,
            headers: vec![("Content-Type".into(), "application/json".into())],
            body: ExampleBody::File {
                path: "examples/created.json".into(),
            },
            extra: Extra::new(),
        },
        extra: Extra::new(),
    }
}

fn export_shop() -> (Collection, Exported) {
    let collection = shop();
    let create = find(&collection.items, "Create order").unwrap().id;
    let example = created_example(create);
    let exported = export(
        &collection,
        &[ExampleIn {
            example: &example,
            body: Some(r#"{"id":1}"#),
        }],
    );
    (collection, exported)
}

fn json(exported: &Exported) -> Value {
    serde_json::from_str(&exported.text)
        .unwrap_or_else(|e| panic!("export is not JSON: {e}\n{}", exported.text))
}

fn item<'a>(list: &'a Value, name: &str) -> &'a Value {
    list.as_array()
        .unwrap_or_else(|| panic!("not an item array: {list}"))
        .iter()
        .find(|i| i["name"] == name)
        .unwrap_or_else(|| panic!("no item {name} in {list}"))
}

fn names(list: &Value) -> Vec<&str> {
    list.as_array()
        .unwrap_or_else(|| panic!("not an item array: {list}"))
        .iter()
        .map(|i| i["name"].as_str().unwrap_or_default())
        .collect()
}

fn row<'a>(rows: &'a Value, key: &str) -> &'a Value {
    rows.as_array()
        .unwrap_or_else(|| panic!("not a row array: {rows}"))
        .iter()
        .find(|r| r["key"] == key)
        .unwrap_or_else(|| panic!("no row {key} in {rows}"))
}

fn request_json<'a>(v: &'a Value, folder: &str, name: &str) -> &'a Value {
    &item(&item(&v["item"], folder)["item"], name)["request"]
}

/// Value of `field` in a v2.1 auth parameter list (`auth.<type>: [{key, value}]`).
fn auth_param<'a>(auth: &'a Value, field: &str) -> &'a Value {
    let kind = auth["type"].as_str().unwrap_or_default();
    &row(&auth[kind], field)["value"]
}

fn masked_at<'a>(warnings: &'a [Diagnostic], location: &str) -> Option<&'a Diagnostic> {
    warnings.iter().find(|w| {
        w.code == "export.credential_masked"
            && w.args.get("location").map(String::as_str) == Some(location)
    })
}

#[test]
fn ac_12_a_info_schema_is_v2_1_0() {
    let v = json(&export_shop().1);
    assert_eq!(v["info"]["schema"], SCHEMA);
}

#[test]
fn ac_12_a_info_name_is_collection_name() {
    let v = json(&export_shop().1);
    assert_eq!(v["info"]["name"], "Shop API");
}

#[test]
fn ac_12_a_info_postman_id_is_collection_id() {
    let (collection, exported) = export_shop();
    assert_eq!(
        json(&exported)["info"]["_postman_id"],
        collection.id.to_string()
    );
}

#[test]
fn ac_12_a_first_item_is_auth_folder() {
    let v = json(&export_shop().1);
    assert_eq!(v["item"][0]["name"], "Auth");
}

#[test]
fn ac_12_a_folder_requests_keep_order() {
    let v = json(&export_shop().1);
    assert_eq!(
        names(&v["item"][1]["item"]),
        [
            "List orders",
            "Get order",
            "Upload receipt",
            "Create order",
            "Download",
            "Legacy"
        ]
    );
}

#[test]
fn ac_12_a_text_is_pretty_json_with_two_space_indent() {
    let text = export_shop().1.text;
    let second = text.lines().nth(1).unwrap_or_default();
    assert!(
        second.starts_with("  \"") && !second.starts_with("   "),
        "second line {second:?} of\n{text}"
    );
}

#[test]
fn ac_12_b_url_raw_leaves_out_disabled_query() {
    let v = json(&export_shop().1);
    let url = &request_json(&v, "Orders", "List orders")["url"];
    assert_eq!(url["raw"], "{{baseUrl}}/orders?page=1");
}

#[test]
fn ac_12_b_disabled_query_row_marked_disabled() {
    let v = json(&export_shop().1);
    let url = &request_json(&v, "Orders", "List orders")["url"];
    assert_eq!(row(&url["query"], "debug")["disabled"], true);
}

#[test]
fn ac_12_b_disabled_header_marked_disabled() {
    let v = json(&export_shop().1);
    let req = request_json(&v, "Orders", "List orders");
    assert_eq!(row(&req["header"], "X-Trace")["disabled"], true);
}

#[test]
fn ac_12_b_path_params_become_url_variables() {
    let v = json(&export_shop().1);
    let url = &request_json(&v, "Orders", "Get order")["url"];
    assert_eq!(row(&url["variable"], "id")["value"], "42");
}

#[test]
fn ac_12_b_collection_variables_exported() {
    let v = json(&export_shop().1);
    assert_eq!(
        row(&v["variable"], "baseUrl")["value"],
        "https://api.shop.test"
    );
}

#[test]
fn ac_12_b_secret_variable_value_is_empty() {
    let (_, exported) = export_shop();
    let v = json(&exported);
    assert_eq!(row(&v["variable"], "apiSecret")["value"], "");
    assert!(
        !exported.text.contains("hunter2"),
        "secret value leaked:\n{}",
        exported.text
    );
}

#[test]
fn ac_12_b_template_strings_kept_verbatim() {
    let v = json(&export_shop().1);
    let req = request_json(&v, "Orders", "Get order");
    assert_eq!(req["url"]["raw"], "{{baseUrl}}/orders/:id");
}

#[test]
fn ac_12_c_literal_basic_password_masked() {
    let (_, exported) = export_shop();
    let v = json(&exported);
    let auth = &request_json(&v, "Auth", "Login")["auth"];
    assert_eq!(auth_param(auth, "password"), "***");
    assert!(
        !exported.text.contains("p4ss"),
        "literal password leaked:\n{}",
        exported.text
    );
}

#[test]
fn ac_12_c_masked_password_warns_with_location() {
    let (_, exported) = export_shop();
    assert!(
        masked_at(&exported.warnings, MASKED_LOCATION).is_some(),
        "no credential_masked at {MASKED_LOCATION} in {:?}",
        exported.warnings
    );
}

#[test]
fn ac_12_c_template_password_kept_without_warning() {
    let (_, exported) = export_shop();
    let v = json(&exported);
    let auth = &request_json(&v, "Auth", "Profile")["auth"];
    assert_eq!(auth_param(auth, "password"), "{{pw}}");
    assert!(
        masked_at(
            &exported.warnings,
            "Shop API / Auth / Profile.auth.password"
        )
        .is_none(),
        "{:?}",
        exported.warnings
    );
}

#[test]
fn d16_literal_bearer_token_masked_with_warning() {
    let mut collection = shop();
    collection.auth = Auth::Bearer(BearerAuth {
        token: "abc123".into(),
        prefix: None,
        extra: Extra::new(),
    });
    let exported = export(&collection, &[]);
    assert_eq!(auth_param(&json(&exported)["auth"], "token"), "***");
    assert!(
        masked_at(&exported.warnings, "Shop API.auth.token").is_some(),
        "{:?}",
        exported.warnings
    );
}

#[test]
fn d16_literal_api_key_value_masked_with_warning() {
    let mut collection = shop();
    find_mut(&mut collection.items, "Download").unwrap().auth = Auth::ApiKey(ApiKeyAuth {
        key: "api_key".into(),
        value: "k-123".into(),
        add_to: AuthPlacement::Query,
        extra: Extra::new(),
    });
    let exported = export(&collection, &[]);
    let v = json(&exported);
    let auth = &request_json(&v, "Orders", "Download")["auth"];
    assert_eq!(auth_param(auth, "value"), "***");
    assert!(
        masked_at(
            &exported.warnings,
            "Shop API / Orders / Download.auth.value"
        )
        .is_some(),
        "{:?}",
        exported.warnings
    );
}

#[test]
fn ac_12_e_example_becomes_response_with_code_name_body() {
    let v = json(&export_shop().1);
    let responses = &item(&item(&v["item"], "Orders")["item"], "Create order")["response"];
    let created = item(responses, "Created");
    assert_eq!(created["code"], 201);
    assert_eq!(created["body"], r#"{"id":1}"#);
}

#[test]
fn ac_12_e_scripts_become_event() {
    let (collection, exported) = export_shop();
    let v = json(&exported);
    let create = find(&collection.items, "Create order").unwrap();
    assert!(!create.scripts.post_response.is_empty());
    assert_eq!(
        item(&item(&v["item"], "Orders")["item"], "Create order")["event"],
        Value::Array(create.scripts.to_postman_events())
    );
}

#[test]
fn ac_12_f_round_trip_through_postman_parse() {
    let (collection, exported) = export_shop();
    let back = postman::parse(exported.text.as_bytes()).unwrap();
    assert_eq!(back.collections.len(), 1, "{back:?}");

    let mut want = collection;
    // Masked on export: the literal password and the secret variable value.
    match &mut find_mut(&mut want.items, "Login").unwrap().auth {
        Auth::Basic(b) => b.password = "***".into(),
        other => panic!("fixture Login auth: {other:?}"),
    }
    for var in want.variables.iter_mut().filter(|v| v.secret) {
        var.value = String::new();
    }
    let mut got = back.collections[0].clone();
    // `info._postman_id` carries the collection id, which renumbering covers.
    got.extra.remove("_postman_id");

    let renumber = |c: Collection| {
        common::renumber(Imported {
            collections: vec![c],
            ..Imported::default()
        })
        .collections
    };
    assert_eq!(renumber(got), renumber(want));
}

#[test]
fn ac_12_g_folder_exported_as_collection_named_after_it() {
    let shop = shop();
    let orders = shop
        .items
        .iter()
        .find_map(|i| match i {
            Item::Folder(f) if f.name == "Orders" => Some(f.clone()),
            _ => None,
        })
        .unwrap();
    let as_collection = Collection {
        id: orders.id,
        name: orders.name.clone(),
        auth: orders.auth.clone(),
        settings: RequestSettings::default(),
        description: orders.description.clone(),
        variables: orders.variables.clone(),
        headers: orders.headers.clone(),
        items: orders.items.clone(),
        extra: orders.extra.clone(),
        scripts: Default::default(),
    };
    let v = json(&export(&as_collection, &[]));
    assert_eq!(v["info"]["name"], "Orders");
    let want: Vec<&str> = orders
        .items
        .iter()
        .map(|i| match i {
            Item::Request(r) => r.name.as_str(),
            Item::Folder(f) => f.name.as_str(),
        })
        .collect();
    assert_eq!(names(&v["item"]), want);
}
