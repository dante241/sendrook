//! A request draft takes its scripts through the same edit path as every other field:
//! `RequestEdit::Scripts` replaces the request's `scripts` (AC-19.f: typing in the Scripts tab
//! dirties the draft and the existing save writes it), arriving over IPC as `{"Scripts": {...}}`.
//! An edit back to empty blocks leaves nothing to write (AC-19 edge: clearing all text).

use sendrook_model::{
    Auth, Body, Extra, Id, Request, RequestEdit, RequestKind, RequestSettings, Scripts, from_yaml,
    to_yaml,
};
use serde_json::{Value, json};

fn request() -> Request {
    Request {
        id: Id::new(),
        name: "List users".into(),
        kind: RequestKind::Http,
        method: "GET".into(),
        url: "https://api.x/users".into(),
        params: vec![],
        path_params: vec![],
        headers: vec![],
        disabled_auto_headers: vec![],
        body: Body::None,
        realtime: None,
        grpc: None,
        mcp: None,
        graphql_ws: None,
        socketio: None,
        mqtt: None,
        soap: None,
        auth: Auth::Inherit,
        settings: RequestSettings::default(),
        description: String::new(),
        extra: Extra::new(),
        scripts: Scripts::default(),
        assertions: vec![],
    }
}

fn scripts(pre: &str, post: &str) -> Scripts {
    Scripts {
        pre_request: pre.into(),
        post_response: post.into(),
        ..Scripts::default()
    }
}

#[test]
fn scripts_edit_replaces_the_request_scripts_only() {
    let mut r = request();
    let before = r.clone();
    let post = "pm.test(\"ok\", () => pm.response.to.have.status(200));";
    r.apply(RequestEdit::Scripts(scripts("", post)));
    assert_eq!(r.scripts, scripts("", post));
    assert_eq!(
        Request {
            scripts: Scripts::default(),
            ..r.clone()
        },
        before
    );
    let yaml = to_yaml(&r).unwrap();
    let written: Value = from_yaml(&yaml).unwrap();
    assert_eq!(written["scripts"]["post_response"], json!(post));
}

#[test]
fn clearing_both_blocks_leaves_no_scripts_key() {
    let mut r = request();
    r.apply(RequestEdit::Scripts(scripts(
        "pm.variables.set(\"a\", \"1\");",
        "",
    )));
    r.apply(RequestEdit::Scripts(scripts("", "")));
    assert!(r.scripts.is_empty());
    let written: Value = from_yaml(&to_yaml(&r).unwrap()).unwrap();
    assert!(written.get("scripts").is_none(), "{written}");
}

#[test]
fn scripts_edit_arrives_from_ipc_as_a_tagged_object() {
    let edit: RequestEdit = serde_json::from_value(json!({
        "Scripts": { "pre_request": "pm.environment.get(\"t\");", "post_response": "" }
    }))
    .unwrap();
    assert_eq!(
        edit,
        RequestEdit::Scripts(scripts("pm.environment.get(\"t\");", ""))
    );
}
