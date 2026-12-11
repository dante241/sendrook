//! The `CV API` collection, its example and lookups for the OpenAPI 3 export suite.

use std::path::{Path, PathBuf};

use sendrook_import::export::openapi::export;
use sendrook_import::export::postman::ExampleIn;
use sendrook_import::openapi;
use sendrook_model::{
    Collection, Diagnostic, Example, ExampleBody, ExampleResponse, Exported, Extra, HttpVersion,
    Id, Item, Request, from_yaml,
};
use serde_json::Value;

pub fn path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/openapi_export")
        .join(name)
}

pub fn cv_api() -> Collection {
    let text = std::fs::read_to_string(path("cv_api.yaml")).unwrap();
    from_yaml(&text).unwrap()
}

pub fn requests(items: &[Item]) -> Vec<&Request> {
    items
        .iter()
        .flat_map(|i| match i {
            Item::Request(r) => vec![r],
            Item::Folder(f) => requests(&f.items),
        })
        .collect()
}

pub fn request_id(collection: &Collection, name: &str) -> Id {
    requests(&collection.items)
        .into_iter()
        .find(|r| r.name == name)
        .unwrap_or_else(|| panic!("no request {name}"))
        .id
}

/// The "200 OK" JSON example saved for `List users`.
pub fn ok_example(request_id: Id) -> Example {
    Example {
        id: Id::new(),
        request_id,
        name: "200 OK".into(),
        response: ExampleResponse {
            status: 200,
            reason: "OK".into(),
            version: HttpVersion::Http11,
            headers: vec![("Content-Type".into(), "application/json".into())],
            body: ExampleBody::File {
                path: "examples/ok.json".into(),
            },
            extra: Extra::new(),
        },
        extra: Extra::new(),
    }
}

/// `collection` exported with the `List users` example.
pub fn export_with_example(collection: &Collection) -> Exported {
    let example = ok_example(request_id(collection, "List users"));
    export(
        collection,
        &[ExampleIn {
            example: &example,
            body: Some(r#"[{"id":1}]"#),
        }],
    )
}

/// The exported text decoded as YAML.
pub fn doc(exported: &Exported) -> Value {
    openapi::decode(exported.text.as_bytes())
        .unwrap_or_else(|e| panic!("export is not YAML: {e:?}\n{}", exported.text))
}

/// `paths.<path>.<method>` of `doc`.
pub fn operation<'a>(doc: &'a Value, path: &str, method: &str) -> &'a Value {
    doc.get("paths")
        .and_then(|p| p.get(path))
        .and_then(|p| p.get(method))
        .unwrap_or_else(|| panic!("no operation {method} {path} in {doc}"))
}

/// The parameter `name` declared `in` the given place on `op`.
pub fn parameter<'a>(op: &'a Value, name: &str, place: &str) -> &'a Value {
    op.get("parameters")
        .and_then(Value::as_array)
        .and_then(|ps| ps.iter().find(|p| p["name"] == name && p["in"] == place))
        .unwrap_or_else(|| panic!("no {place} parameter {name} in {op}"))
}

/// The security scheme an operation's single `security` requirement names.
pub fn scheme<'a>(doc: &'a Value, op: &Value) -> &'a Value {
    let requirement = op["security"]
        .as_array()
        .and_then(|r| r.first())
        .and_then(Value::as_object)
        .unwrap_or_else(|| panic!("no security on {op}"));
    let name = requirement.keys().next().map(String::as_str).unwrap_or("");
    doc.get("components")
        .and_then(|c| c.get("securitySchemes"))
        .and_then(|s| s.get(name))
        .unwrap_or_else(|| panic!("no security scheme {name} in {doc}"))
}

pub fn warnings<'a>(exported: &'a Exported, code: &str) -> Vec<&'a Diagnostic> {
    exported
        .warnings
        .iter()
        .filter(|w| w.code == code)
        .collect()
}

/// `METHOD /path` of a request URL: base (`{{var}}` or origin) and query left out.
pub fn route(request: &Request) -> (String, String) {
    let url = request.url.split('?').next().unwrap_or("");
    let path = if let Some(rest) = url.strip_prefix("{{") {
        rest.split_once("}}").map_or("", |(_, p)| p)
    } else if let Some((_, rest)) = url.split_once("://") {
        rest.find('/').map_or("", |i| &rest[i..])
    } else {
        url
    };
    (request.method.to_uppercase(), path.to_owned())
}
