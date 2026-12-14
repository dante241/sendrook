//! Pure model logic: request editing, URL ⇄ params, bulk text, settings explain,
//! `Set-Cookie` parsing and the recent-workspaces list.

use proptest::prelude::*;
use sendrook_model::cookie::parse_set_cookie;
use sendrook_model::url::{compose_url, path_params, split_url};
use sendrook_model::{
    Auth, Body, Extra, Id, KeyValue, Request, RequestEdit, RequestSettings, SettingsLevel,
    UserSettings, bulk, explain,
};

fn request(url: &str) -> Request {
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
        name: "r".into(),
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
        assertions: vec![],
    }
}

fn off(key: &str, value: &str) -> KeyValue {
    KeyValue {
        enabled: false,
        ..KeyValue::new(key, value)
    }
}

/// URL bar text of a request: its URL plus the enabled query params.
fn url_bar(r: &Request) -> String {
    compose_url(&r.url, &r.params)
}

#[test]
fn ac_04_a_url_edit_splits_query_and_path_params() {
    let mut r = request("https://api.x/users/:id");
    r.apply(RequestEdit::Url(
        "https://api.x/users/:id?page=2&q=a%20b".into(),
    ));
    assert_eq!(r.url, "https://api.x/users/:id");
    assert_eq!(
        r.params,
        vec![KeyValue::new("page", "2"), KeyValue::new("q", "a b")]
    );
    assert_eq!(r.path_params, vec![KeyValue::new("id", "")]);
}

#[test]
fn ac_04_b_params_edit_updates_url_bar() {
    let mut r = request("https://api.x/users/:id");
    r.apply(RequestEdit::Url(
        "https://api.x/users/:id?page=2&q=a%20b".into(),
    ));
    r.apply(RequestEdit::Params(vec![KeyValue::new("page", "3")]));
    assert_eq!(r.params, vec![KeyValue::new("page", "3")]);
    assert_eq!(url_bar(&r), "https://api.x/users/:id?page=3");
}

#[test]
fn ac_04_d_port_is_not_a_path_param() {
    assert!(path_params("http://h:8080/a").is_empty());
    let mut r = request("https://api.x/users/:id");
    r.apply(RequestEdit::Url("http://h:8080/a".into()));
    assert!(r.path_params.is_empty());
}

#[test]
fn ac_04_e_disabled_param_left_out_of_url_bar() {
    let mut r = request("https://api.x/users/:id");
    r.apply(RequestEdit::Params(vec![
        KeyValue::new("page", "3"),
        off("debug", "1"),
    ]));
    assert_eq!(url_bar(&r), "https://api.x/users/:id?page=3");
    assert_eq!(
        compose_url("https://h/a", &[off("x", "1")]),
        "https://h/a",
        "only disabled params → no query"
    );
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn ac_04_f_split_inverts_compose(
        base in "https?://[a-z]{1,8}(\\.[a-z]{2,3})?(/[a-z0-9_:]{0,6}){0,3}",
        rows in prop::collection::vec((".{0,8}", ".{0,8}"), 0..5),
    ) {
        let params: Vec<KeyValue> = rows.iter().map(|(k, v)| KeyValue::new(k.as_str(), v.as_str())).collect();
        prop_assert_eq!(split_url(&compose_url(&base, &params)), (base.clone(), params));
    }
}

#[test]
fn contract_split_url_example() {
    assert_eq!(
        split_url("https://api.x/users/:id?page=2&q=a%20b"),
        (
            "https://api.x/users/:id".to_string(),
            vec![KeyValue::new("page", "2"), KeyValue::new("q", "a b")]
        )
    );
}

#[test]
fn contract_compose_url_encodes_reserved_chars() {
    let params = vec![
        KeyValue::new("a=b c", "1 2&3#4%5"),
        KeyValue::new("n", "100%25"),
    ];
    let url = compose_url("https://h/p", &params);
    let query = url
        .strip_prefix("https://h/p?")
        .unwrap_or_else(|| panic!("no query in {url}"));
    assert!(!query.contains(' ') && !query.contains('#'), "{url}");
    assert_eq!(query.split('&').count(), 2, "{url}");
    assert_eq!(split_url(&url), ("https://h/p".to_string(), params));
}

#[test]
fn contract_path_params_are_colon_segments() {
    assert_eq!(
        path_params("https://api.x/users/:id/posts/:post_ID9"),
        vec!["id".to_string(), "post_ID9".to_string()]
    );
    assert!(path_params("https://api.x/:/a:b/:x-y/:a.b").is_empty());
}

#[test]
fn contract_url_edit_keeps_path_param_values_by_name() {
    let mut r = request("https://api.x/users/:id");
    r.apply(RequestEdit::Url("https://api.x/users/:id".into()));
    r.apply(RequestEdit::PathParams(vec![KeyValue::new("id", "42")]));
    r.apply(RequestEdit::Url("https://api.x/orgs/:org/users/:id".into()));
    assert_eq!(
        r.path_params,
        vec![KeyValue::new("org", ""), KeyValue::new("id", "42")]
    );
}

#[test]
fn url_edit_keeps_query_param_description_and_extra_by_name_or_position() {
    let mut extra = Extra::new();
    extra.insert("type".into(), "text".into());
    let annotated = |key: &str, value: &str, note: &str| KeyValue {
        description: Some(note.into()),
        extra: extra.clone(),
        ..KeyValue::new(key, value)
    };
    let mut r = request("https://api.x/users");
    r.apply(RequestEdit::Params(vec![
        annotated("page", "1", "page number"),
        annotated("q", "a", "search"),
        annotated("sort", "asc", "order"),
    ]));
    // `page`/`sort` matched by key despite swapping; `q` renamed to `query` in place.
    r.apply(RequestEdit::Url(
        "https://api.x/users?sort=desc&query=b&page=2&new=1".into(),
    ));
    assert_eq!(
        r.params,
        vec![
            annotated("sort", "desc", "order"),
            annotated("query", "b", "search"),
            annotated("page", "2", "page number"),
            KeyValue::new("new", "1"),
        ]
    );
}

#[test]
fn contract_bulk_text() {
    assert_eq!(
        bulk::from_text("a: 1\n//b: 2"),
        vec![KeyValue::new("a", "1"), off("b", "2")]
    );
    let rows = vec![KeyValue::new("X-A", "x y"), off("X-B", "2")];
    let text = bulk::to_text(&rows);
    assert!(text.contains("X-A: x y"), "{text}");
    assert_eq!(bulk::from_text(&text), rows);
}

fn timeout(ms: u64) -> RequestSettings {
    RequestSettings {
        timeout_ms: Some(ms),
        ..RequestSettings::default()
    }
}

#[test]
fn ac_08_a_explain_reports_value_and_source() {
    let folder = Id::new();
    let req = Id::new();
    let no_tls = RequestSettings {
        verify_tls: Some(false),
        ..RequestSettings::default()
    };
    let e = explain(&[
        (SettingsLevel::User, "User".into(), timeout(30000)),
        (SettingsLevel::Workspace, "ws".into(), timeout(5000)),
        (SettingsLevel::Folder(folder), "f".into(), no_tls),
        (
            SettingsLevel::Request(req),
            "r".into(),
            RequestSettings::default(),
        ),
    ]);
    assert_eq!(e.effective.timeout_ms, 5000);
    assert_eq!(e.sources.timeout_ms, SettingsLevel::Workspace);
    assert!(!e.effective.verify_tls);
    assert_eq!(e.sources.verify_tls, SettingsLevel::Folder(folder));
    assert!(e.effective.follow_redirects);
    assert_eq!(e.sources.follow_redirects, SettingsLevel::Default);
    assert_eq!(e.effective.max_redirects, 10);
    assert_eq!(e.sources.max_redirects, SettingsLevel::Default);
}

#[test]
fn ac_08_e_workspace_without_timeout_falls_back_to_user() {
    let e = explain(&[
        (SettingsLevel::User, "User".into(), timeout(30000)),
        (
            SettingsLevel::Workspace,
            "ws".into(),
            RequestSettings::default(),
        ),
    ]);
    assert_eq!(e.effective.timeout_ms, 30000);
    assert_eq!(e.sources.timeout_ms, SettingsLevel::User);
}

#[test]
fn ac_09_d_parse_set_cookie() {
    let c = parse_set_cookie("sid=1; Path=/; HttpOnly").unwrap();
    assert_eq!(c.name, "sid");
    assert_eq!(c.value, "1");
    assert_eq!(c.path.as_deref(), Some("/"));
    assert!(c.http_only);
}

#[test]
fn ac_16_b_push_recent_caps_orders_and_dedups() {
    let mut s = UserSettings::default();
    for i in 0..12 {
        s.push_recent(&format!("/w{i}"));
    }
    let expected: Vec<String> = (2..12).rev().map(|i| format!("/w{i}")).collect();
    assert_eq!(s.recent_workspaces, expected);

    s.push_recent("/w5");
    assert_eq!(s.recent_workspaces.len(), 10);
    assert_eq!(s.recent_workspaces[0], "/w5");
    assert_eq!(
        s.recent_workspaces.iter().filter(|p| *p == "/w5").count(),
        1
    );
}
