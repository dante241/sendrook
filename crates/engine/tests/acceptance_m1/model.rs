//! Pure model logic: URL ⇄ params ⇄ path params, bulk text, settings explain,
//! Set-Cookie parsing, recent workspaces.

use proptest::prelude::*;
use sendrook_engine::Engine;
use sendrook_model::{
    Id, KeyValue, RequestEdit, RequestSettings, SettingsLevel, UserSettings, bulk, cookie, explain,
    url,
};

use crate::m1::common::{kv, kv_off, pairs, request, rows};

#[test]
fn ac04_a_url_splits_params_and_path_params() {
    let mut r = request("Get user", "GET", "https://api.x/users/:id");
    r.apply(RequestEdit::Url(
        "https://api.x/users/:id?page=2&q=a%20b".into(),
    ));
    assert_eq!(r.url, "https://api.x/users/:id");
    assert_eq!(rows(&r.params), pairs(&[("page", "2"), ("q", "a b")]));
    assert_eq!(rows(&r.path_params), pairs(&[("id", "")]));

    let (base, params) = url::split_url("https://api.x/users/:id?page=2&q=a%20b");
    assert_eq!(base, "https://api.x/users/:id");
    assert_eq!(rows(&params), pairs(&[("page", "2"), ("q", "a b")]));
    assert_eq!(url::path_params("https://api.x/users/:id"), vec!["id"]);
}

#[test]
fn ac04_b_params_compose_url() {
    let mut r = request("Get user", "GET", "https://api.x/users/:id");
    r.apply(RequestEdit::Url(
        "https://api.x/users/:id?page=2&q=a%20b".into(),
    ));
    r.apply(RequestEdit::Params(vec![kv("page", "3")]));
    assert_eq!(
        url::compose_url(&r.url, &r.params),
        "https://api.x/users/:id?page=3"
    );
}

#[test]
fn ac04_b_path_param_value_kept_by_name_on_url_edit() {
    let mut r = request("Get user", "GET", "https://api.x/users/:id");
    r.apply(RequestEdit::PathParams(vec![kv("id", "42")]));
    r.apply(RequestEdit::Url("https://api.x/users/:id/posts".into()));
    assert_eq!(rows(&r.path_params), pairs(&[("id", "42")]));
}

#[test]
fn ac04_d_host_port_is_not_path_param() {
    assert!(url::path_params("http://h:8080/a").is_empty());
    let mut r = request("Port", "GET", "");
    r.apply(RequestEdit::Url("http://h:8080/a".into()));
    assert!(r.path_params.is_empty());
    assert_eq!(r.url, "http://h:8080/a");
}

#[test]
fn ac04_e_disabled_param_not_in_displayed_url() {
    let params = vec![kv("a", "1"), kv_off("b", "2"), kv("c", "3")];
    assert_eq!(
        url::compose_url("https://h/p", &params),
        "https://h/p?a=1&c=3"
    );
}

#[test]
fn ac04_e_compose_encodes_reserved_characters() {
    let params = vec![kv("k=y", "a b&c#d%e")];
    let composed = url::compose_url("https://h/p", &params);
    let query = composed.strip_prefix("https://h/p?").unwrap();
    assert!(!query.contains([' ', '&', '#']), "{composed}");
    assert_eq!(query.matches('=').count(), 1, "{composed}");
    assert_eq!(rows(&url::split_url(&composed).1), rows(&params));
}

fn param_text() -> impl Strategy<Value = String> {
    proptest::string::string_regex("[a-zA-Z0-9 %&#=+?é_.~-]{0,8}").unwrap()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn ac04_f_split_compose_roundtrip(
        list in proptest::collection::vec((param_text().prop_filter("non-empty key", |k| !k.is_empty()), param_text()), 0..6)
    ) {
        let params: Vec<KeyValue> = list.iter().map(|(k, v)| KeyValue::new(k.clone(), v.clone())).collect();
        let composed = url::compose_url("https://h/p", &params);
        let (base, back) = url::split_url(&composed);
        prop_assert_eq!(base, "https://h/p");
        prop_assert_eq!(rows(&back), rows(&params));
    }
}

#[test]
fn ac06_b_bulk_text_toggles_rows() {
    let parsed = bulk::from_text("A: 1\n// B: 2");
    assert_eq!(
        rows(&parsed),
        vec![
            ("A".to_string(), "1".to_string(), true),
            ("B".to_string(), "2".to_string(), false),
        ]
    );
    assert_eq!(
        rows(&Engine::bulk_from_text("A: 1\n// B: 2")),
        rows(&parsed)
    );
    let text = bulk::to_text(&parsed);
    assert_eq!(rows(&bulk::from_text(&text)), rows(&parsed));
    assert_eq!(Engine::bulk_to_text(&parsed), text);
}

#[test]
fn ac08_a_explain_layers_report_value_and_source() {
    let folder = Id::new();
    let req = Id::new();
    let layers = vec![
        (
            SettingsLevel::User,
            "user".to_string(),
            RequestSettings {
                timeout_ms: Some(30000),
                ..Default::default()
            },
        ),
        (
            SettingsLevel::Workspace,
            "ws".to_string(),
            RequestSettings {
                timeout_ms: Some(5000),
                ..Default::default()
            },
        ),
        (
            SettingsLevel::Folder(folder),
            "Auth".to_string(),
            RequestSettings {
                verify_tls: Some(false),
                ..Default::default()
            },
        ),
        (
            SettingsLevel::Request(req),
            "Login".to_string(),
            RequestSettings::default(),
        ),
    ];
    let e = explain(&layers);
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
fn ac08_e_explain_user_layer_when_workspace_unset() {
    let layers = vec![
        (
            SettingsLevel::User,
            "user".to_string(),
            RequestSettings {
                timeout_ms: Some(30000),
                ..Default::default()
            },
        ),
        (
            SettingsLevel::Workspace,
            "ws".to_string(),
            RequestSettings::default(),
        ),
    ];
    let e = explain(&layers);
    assert_eq!(e.effective.timeout_ms, 30000);
    assert_eq!(e.sources.timeout_ms, SettingsLevel::User);
}

#[test]
fn ac09_d_parse_set_cookie() {
    let c = cookie::parse_set_cookie("sid=1; Path=/; HttpOnly").unwrap();
    assert_eq!(c.name, "sid");
    assert_eq!(c.value, "1");
    assert_eq!(c.path.as_deref(), Some("/"));
    assert!(c.http_only);
    assert!(!c.secure);
}

#[test]
fn ac16_b_push_recent_caps_dedups_newest_first() {
    let mut s = UserSettings::default();
    for i in 0..12 {
        s.push_recent(&format!("/w/{i}"));
    }
    assert_eq!(s.recent_workspaces.len(), 10);
    assert_eq!(s.recent_workspaces[0], "/w/11");
    s.push_recent("/w/5");
    assert_eq!(s.recent_workspaces[0], "/w/5");
    assert_eq!(
        s.recent_workspaces.iter().filter(|p| *p == "/w/5").count(),
        1
    );
    assert!(s.recent_workspaces.len() <= 10);
}

#[test]
fn ac20_b_user_settings_defaults() {
    let s = UserSettings::default();
    assert_eq!(s.editor_font_size, 13);
    assert_eq!(s.ui_zoom_pct, 100);
    assert_eq!(s.display_limit_bytes, 2 * 1024 * 1024);
    assert!(!s.allow_outside_workspace);
    assert!(s.language.is_none());
}
