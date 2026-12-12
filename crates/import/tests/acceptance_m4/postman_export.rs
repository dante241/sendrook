//! AC-12.a–c, e–g: the pure Postman v2.1 exporter `export::postman::export` — tree and
//! order, `url` with disabled rows, secret variables empty, literal auth credentials
//! masked with a warning, examples and scripts, round trip through `postman::parse`,
//! and a folder exported as its own collection.

use sendrook_import::export::postman::{ExampleIn, export};
use sendrook_import::{Imported, postman};
use sendrook_model::{Auth, BasicAuth, Collection, Exported, Extra, Item, Variable};
use serde_json::Value;

use crate::common::renumber;
use crate::helpers::*;

const SCHEMA: &str = "https://schema.getpostman.com/json/collection/v2.1.0/collection.json";

fn export_shop(imported: &Imported) -> Exported {
    let examples: Vec<ExampleIn<'_>> = imported
        .examples
        .iter()
        .map(|e| ExampleIn {
            example: &e.example,
            body: Some(std::str::from_utf8(&e.body).unwrap()),
        })
        .collect();
    export(&imported.collections[0], &examples)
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

fn item_names(list: &Value) -> Vec<String> {
    list.as_array()
        .unwrap()
        .iter()
        .map(|i| i["name"].as_str().unwrap().to_string())
        .collect()
}

fn with_basic(password: &str) -> Imported {
    let mut imported = shop();
    request_mut(&mut imported.collections[0].items, "Login").auth = Auth::Basic(BasicAuth {
        username: "alice".into(),
        password: password.into(),
        extra: Extra::new(),
    });
    imported
}

/// Serialized collection with the regenerated `_postman_id` identity removed.
fn comparable(c: &Collection) -> Value {
    fn strip(v: &mut Value) {
        match v {
            Value::Object(map) => {
                map.remove("_postman_id");
                map.values_mut().for_each(strip);
            }
            Value::Array(list) => list.iter_mut().for_each(strip),
            _ => {}
        }
    }
    let mut v = serde_json::to_value(c).unwrap();
    strip(&mut v);
    v
}

#[test]
fn ac12_a_schema_name_and_item_order() {
    let v = json(&export_shop(&shop()));
    assert_eq!(v["info"]["schema"], SCHEMA);
    assert_eq!(v["info"]["name"], "Shop API");
    assert_eq!(v["item"][0]["name"], "Auth");
    assert_eq!(v["item"][1]["name"], "Orders");
    assert_eq!(
        item_names(&v["item"][1]["item"]),
        [
            "List orders",
            "Get order",
            "Upload receipt",
            "Create order",
            "Legacy"
        ]
    );
}

#[test]
fn ac12_b_url_rows_path_variables_and_secret_variable_empty() {
    let mut imported = shop();
    imported.collections[0].variables.push(Variable {
        key: "apiSecret".into(),
        value: "must-not-leak".into(),
        enabled: true,
        prompt: false,
        secret: true,
        description: None,
        extra: Extra::new(),
    });
    let exported = export_shop(&imported);
    assert!(
        !exported.text.contains("must-not-leak"),
        "{}",
        exported.text
    );
    let v = json(&exported);
    let orders = &v["item"][1]["item"];

    let list = &item(orders, "List orders")["request"];
    assert_eq!(list["url"]["raw"], "{{baseUrl}}/orders?page=1");
    let query = list["url"]["query"].as_array().unwrap();
    let debug = query
        .iter()
        .find(|q| q["key"] == "debug")
        .expect("debug param");
    assert_eq!(debug["disabled"], true);
    let page = query
        .iter()
        .find(|q| q["key"] == "page")
        .expect("page param");
    assert_eq!(page["value"], "1");
    assert_ne!(page["disabled"], true);
    let trace = list["header"]
        .as_array()
        .unwrap()
        .iter()
        .find(|h| h["key"] == "X-Trace")
        .expect("X-Trace header");
    assert_eq!(trace["disabled"], true);

    let get = &item(orders, "Get order")["request"];
    let vars = get["url"]["variable"].as_array().expect("url.variable");
    assert!(
        vars.iter().any(|p| p["key"] == "id" && p["value"] == "42"),
        "{vars:?}"
    );

    let top = v["variable"].as_array().expect("variable[]");
    assert!(
        top.iter()
            .any(|x| x["key"] == "baseUrl" && x["value"] == "https://api.shop.test"),
        "{top:?}"
    );
    let secret = top
        .iter()
        .find(|x| x["key"] == "apiSecret")
        .expect("secret variable kept by key");
    assert_eq!(secret["value"], "");
}

#[test]
fn ac12_c_literal_auth_credential_masked_template_kept() {
    let exported = export_shop(&with_basic("p4ss"));
    assert!(!exported.text.contains("p4ss"), "{}", exported.text);
    let v = json(&exported);
    let login = &item(&v["item"][0]["item"], "Login")["request"];
    let basic = login["auth"]["basic"].as_array().expect("auth.basic");
    let password = basic
        .iter()
        .find(|e| e["key"] == "password")
        .expect("password entry");
    assert_eq!(password["value"], "***");
    warning_where(
        &exported.warnings,
        "export.credential_masked",
        "location",
        "Shop API / Auth / Login.auth.password",
    );

    let exported = export_shop(&with_basic("{{pw}}"));
    assert!(exported.text.contains("{{pw}}"), "{}", exported.text);
    assert!(
        with_code(&exported.warnings, "export.credential_masked").is_empty(),
        "{:?}",
        exported.warnings
    );
}

#[test]
fn ac12_e_examples_to_response_and_scripts_to_event() {
    let v = json(&export_shop(&shop()));
    let create = item(&v["item"][1]["item"], "Create order");
    let response = &create["response"][0];
    assert_eq!(response["code"], 201);
    assert_eq!(response["name"], "Created");
    assert_eq!(response["body"], "{\"id\":1}");

    let raw = fixture_json("shop.postman_collection.json");
    let login = item(&v["item"][0]["item"], "Login");
    let listen_exec = |events: &Value| -> Vec<(Value, Value)> {
        events
            .as_array()
            .unwrap()
            .iter()
            .map(|e| (e["listen"].clone(), e["script"]["exec"].clone()))
            .collect()
    };
    assert_eq!(
        listen_exec(&login["event"]),
        listen_exec(&raw["item"][0]["item"][0]["event"])
    );
}

#[test]
fn ac12_f_round_trip_through_postman_parse() {
    let original = shop();
    let exported = export_shop(&original);
    let back = postman::parse(exported.text.as_bytes())
        .unwrap_or_else(|e| panic!("{e:?}\n{}", exported.text));
    let (a, b) = (renumber(original), renumber(back));
    assert_eq!(comparable(&b.collections[0]), comparable(&a.collections[0]));
    assert_eq!(b.examples.len(), a.examples.len());
    assert_eq!(b.examples[0].example.name, a.examples[0].example.name);
    assert_eq!(b.examples[0].body, a.examples[0].body);
}

#[test]
fn ac12_g_folder_exported_as_collection_of_its_own() {
    let imported = shop();
    let c = &imported.collections[0];
    let orders = folder(&c.items, "Orders");
    let as_collection = Collection {
        id: orders.id,
        name: orders.name.clone(),
        auth: orders.auth.clone(),
        settings: orders.settings.clone(),
        items: orders.items.clone(),
        description: orders.description.clone(),
        variables: orders.variables.clone(),
        headers: orders.headers.clone(),
        extra: orders.extra.clone(),
        scripts: Default::default(),
    };
    let v = json(&export(&as_collection, &[]));
    assert_eq!(v["info"]["name"], "Orders");
    assert_eq!(
        item_names(&v["item"]),
        [
            "List orders",
            "Get order",
            "Upload receipt",
            "Create order",
            "Legacy"
        ]
    );
    assert!(
        orders.items.iter().all(|i| matches!(i, Item::Request(_))),
        "fixture: Orders holds requests only"
    );
}
