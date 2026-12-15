use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::*;
use crate::{Diagnostic, KeyValue, Request, RequestKind};

fn assert_wire<T>(value: &T, wire: Value)
where
    T: Serialize + DeserializeOwned + PartialEq + std::fmt::Debug,
{
    assert_eq!(serde_json::to_value(value).unwrap(), wire);
    assert_eq!(&serde_json::from_value::<T>(wire).unwrap(), value);
}

fn round_trip<T>(value: &T) -> Value
where
    T: Serialize + DeserializeOwned + PartialEq + std::fmt::Debug,
{
    let wire = serde_json::to_value(value).unwrap();
    let text = serde_json::to_string(value).unwrap();
    assert_eq!(&serde_json::from_str::<T>(&text).unwrap(), value);
    wire
}

fn snippet() -> SnippetDef {
    SnippetDef {
        name: "Auth headers".to_string(),
        description: Some("Common headers".to_string()),
        headers: vec![KeyValue::new("Accept", "application/json")],
        body: Some("{\"id\": 1}".to_string()),
    }
}

fn request_info() -> TemplateInfo {
    TemplateInfo {
        path: "templates/paginated-get.req.yaml".to_string(),
        name: "Paginated GET".to_string(),
        kind: TemplateKind::Request,
        method: Some("GET".to_string()),
        url: Some("{{baseUrl}}/items?page={{page}}&per_page=50".to_string()),
        request_kind: Some(RequestKind::Http),
        headers: 2,
        has_body: false,
        description: None,
    }
}

fn snippet_info() -> TemplateInfo {
    TemplateInfo {
        path: "templates/auth-headers.snippet.yaml".to_string(),
        name: "Auth headers".to_string(),
        kind: TemplateKind::Snippet,
        method: None,
        url: None,
        request_kind: None,
        headers: 1,
        has_body: true,
        description: Some("Common headers".to_string()),
    }
}

fn warning() -> Diagnostic {
    Diagnostic::new("request_template.parse", "Template could not be read")
        .arg("path", "templates/broken.req.yaml")
}

#[test]
fn ac01_b_template_kind_is_a_snake_case_string() {
    assert_wire(&TemplateKind::Request, json!("request"));
    assert_wire(&TemplateKind::Snippet, json!("snippet"));
    assert!(serde_json::from_value::<TemplateKind>(json!("Request")).is_err());
}

#[test]
fn ac01_b_template_content_is_tagged_by_kind() {
    let content = TemplateContent::Snippet { snippet: snippet() };
    assert_wire(
        &content,
        json!({
            "kind": "snippet",
            "snippet": {
                "name": "Auth headers",
                "description": "Common headers",
                "headers": [{"key": "Accept", "value": "application/json"}],
                "body": "{\"id\": 1}"
            }
        }),
    );

    let request = TemplateContent::Request {
        request: Request::new_of_kind("Paginated GET", RequestKind::Http),
    };
    let wire = round_trip(&request);
    assert_eq!(wire["kind"], json!("request"));
    assert_eq!(wire["request"]["name"], json!("Paginated GET"));

    assert!(
        serde_json::from_value::<TemplateContent>(json!({"kind": "macro", "snippet": {}})).is_err()
    );
}

#[test]
fn ac01_b_snippet_def_omits_absent_fields() {
    let bare = SnippetDef {
        name: "Empty".to_string(),
        description: None,
        headers: Vec::new(),
        body: None,
    };
    assert_wire(&bare, json!({"name": "Empty"}));

    let body_only = SnippetDef {
        name: "Body".to_string(),
        description: None,
        headers: Vec::new(),
        body: Some("hello".to_string()),
    };
    assert_wire(&body_only, json!({"name": "Body", "body": "hello"}));

    round_trip(&snippet());
}

#[test]
fn ac01_c_template_dtos_round_trip_and_write_null_for_none() {
    let wire = round_trip(&snippet_info());
    assert_eq!(wire["method"], Value::Null);
    assert_eq!(wire["url"], Value::Null);
    assert_eq!(wire["request_kind"], Value::Null);
    assert_eq!(wire["kind"], json!("snippet"));
    assert_eq!(wire["headers"], json!(1));
    assert_eq!(wire["has_body"], json!(true));

    let wire = round_trip(&request_info());
    assert_eq!(wire["description"], Value::Null);
    assert_eq!(wire["request_kind"], json!("http"));
    assert_eq!(
        wire["url"],
        json!("{{baseUrl}}/items?page={{page}}&per_page=50")
    );

    let list = TemplateList {
        workspace: None,
        items: vec![snippet_info(), request_info()],
        warnings: vec![warning()],
    };
    assert_eq!(round_trip(&list)["workspace"], Value::Null);
    round_trip(&TemplateList {
        workspace: Some("Shop API".to_string()),
        ..list
    });

    round_trip(&TemplateSaved {
        info: request_info(),
        warnings: vec![
            Diagnostic::new("request_template.credential_dropped", "dropped")
                .arg("location", "header Authorization"),
        ],
    });

    let changed = TemplatesChanged {
        paths: vec!["templates/paginated-get.req.yaml".to_string()],
    };
    assert_wire(
        &changed,
        json!({"paths": ["templates/paginated-get.req.yaml"]}),
    );
}

#[test]
fn ac01_b_snippet_file_without_headers_reads_as_empty_list() {
    let read: SnippetDef = serde_json::from_value(json!({"name": "Body", "body": "x"})).unwrap();
    assert!(read.headers.is_empty());
    assert_eq!(read.description, None);
}
