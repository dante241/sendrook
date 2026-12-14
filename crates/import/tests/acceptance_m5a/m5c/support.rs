//! Bruno files with an `assert` block, and a `Shop` collection whose requests carry
//! assertion rows, for the import / export clauses.

#![allow(dead_code)]

use sendrook_import::{ImportFormat, Imported, parse};
use sendrook_model::{
    AssertOp, AssertTarget, Assertion, Auth, Body, Collection, Extra, Id, Item, Request,
    RequestSettings,
};

pub use crate::support::{arg, with_code};

/// A Bruno GET request `Checked` whose `assert` block holds `rows`.
pub fn bru_with_assert(rows: &[&str]) -> String {
    let rows: String = rows.iter().map(|r| format!("  {r}\n")).collect();
    format!(
        "meta {{\n  name: Checked\n  type: http\n}}\n\nget {{\n  url: https://api.example.com/items\n  body: none\n  auth: none\n}}\n\nassert {{\n{rows}}}\n"
    )
}

pub fn import_bru(text: &str) -> Imported {
    parse(ImportFormat::Bruno, text.as_bytes()).unwrap()
}

/// The one request of an import.
pub fn only_request(imported: &Imported) -> &Request {
    fn first(items: &[Item]) -> Option<&Request> {
        items.iter().find_map(|i| match i {
            Item::Request(r) => Some(r),
            Item::Folder(f) => first(&f.items),
        })
    }
    imported
        .collections
        .iter()
        .find_map(|c| first(&c.items))
        .expect("no request imported")
}

/// `(target, op, expected, enabled)` of each row.
pub fn rows_of(r: &Request) -> Vec<(AssertTarget, AssertOp, String, bool)> {
    r.assertions
        .iter()
        .map(|a| {
            (
                a.target.clone(),
                a.op.clone(),
                a.expected.clone(),
                a.enabled,
            )
        })
        .collect()
}

pub fn row(target: AssertTarget, op: AssertOp, expected: &str) -> Assertion {
    Assertion {
        target,
        op,
        expected: expected.into(),
        enabled: true,
        extra: Extra::new(),
    }
}

pub fn request(name: &str, url: &str, assertions: Vec<Assertion>) -> Request {
    Request {
        kind: Default::default(),
        realtime: None,
        grpc: None,
        mcp: None,
        graphql_ws: None,
        socketio: None,
        mqtt: None,
        soap: None,
        id: Id::new(),
        name: name.into(),
        method: "GET".into(),
        url: url.into(),
        params: vec![],
        path_params: vec![],
        headers: vec![],
        disabled_auto_headers: vec![],
        body: Body::None,
        auth: Auth::Inherit,
        settings: RequestSettings::default(),
        description: String::new(),
        extra: Extra::new(),
        scripts: Default::default(),
        assertions,
    }
}

/// `Shop`: `Get json` and `Get order` carry rows, `Plain` none.
pub fn shop(get_order_rows: Vec<Assertion>) -> Collection {
    let items = vec![
        request(
            "Get json",
            "https://api.example.com/json",
            vec![
                row(AssertTarget::Status, AssertOp::Eq, "200"),
                row(
                    AssertTarget::JsonPath {
                        path: "$.json.id".into(),
                    },
                    AssertOp::Eq,
                    "7",
                ),
            ],
        ),
        request(
            "Get order",
            "https://api.example.com/orders/A1",
            get_order_rows,
        ),
        request("Plain", "https://api.example.com/plain", vec![]),
    ];
    Collection {
        id: Id::new(),
        name: "Shop".into(),
        auth: Auth::Inherit,
        settings: RequestSettings::default(),
        items: items.into_iter().map(Item::Request).collect(),
        description: String::new(),
        variables: vec![],
        headers: vec![],
        extra: Extra::new(),
        scripts: Default::default(),
    }
}
