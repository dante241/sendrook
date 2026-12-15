use std::collections::BTreeMap;

use sendrook_model::{Request, SyncGroup};
use serde_json::{Value, json};

use super::*;

const GROUPS: [SyncGroup; 8] = [
    SyncGroup::Name,
    SyncGroup::Url,
    SyncGroup::Params,
    SyncGroup::Headers,
    SyncGroup::Body,
    SyncGroup::Auth,
    SyncGroup::Description,
    SyncGroup::BaseUrl,
];

fn request() -> Request {
    serde_json::from_value(json!({
        "id": "01ARZ3NDEKTSV4RRFFQ69G5FAV",
        "name": "List pets",
        "method": "GET",
        "url": "{{baseUrl}}/pets",
    }))
    .unwrap()
}

fn link(operation_id: Option<&str>) -> RequestLink {
    RequestLink {
        operation: "GET /pets".into(),
        operation_id: operation_id.map(str::to_owned),
        sync: BTreeMap::from([
            (SyncGroup::Name, "00000000000000aa".to_owned()),
            (SyncGroup::BaseUrl, "00000000000000bb".to_owned()),
        ]),
    }
}

/// `request` written to JSON text and read back, as a workspace save and load do.
fn saved_and_loaded(request: &Request) -> Request {
    serde_json::from_str(&serde_json::to_string(request).unwrap()).unwrap()
}

#[test]
fn request_link_round_trips_operation_id() {
    let mut r = request();
    set_request_link(&mut r, &link(Some("listPets")));
    assert_eq!(r.extra["openapi"]["operation_id"], json!("listPets"));
    assert_eq!(request_link(&r), Some(link(Some("listPets"))));
    assert_eq!(
        request_link(&saved_and_loaded(&r)),
        Some(link(Some("listPets")))
    );
}

#[test]
fn request_link_without_operation_id_writes_no_key() {
    let mut r = request();
    set_request_link(&mut r, &link(Some("listPets")));
    set_request_link(&mut r, &link(None));
    let written = r.extra["openapi"].as_object().unwrap();
    assert!(!written.contains_key("operation_id"), "{written:?}");
    assert_eq!(request_link(&r), Some(link(None)));
    assert_eq!(request_link(&saved_and_loaded(&r)), Some(link(None)));
}

#[test]
fn group_name_is_the_serde_name() {
    for group in GROUPS {
        assert_eq!(
            Value::String(group_name(group).to_owned()),
            serde_json::to_value(group).unwrap()
        );
    }
}
