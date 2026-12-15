//! The theme and template types of `sendrook_model` on the wire: tagged enums, the file
//! forms that leave out empty keys, the IPC DTOs that write every `None` as `null`, and
//! `UserSettings.color_theme`.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-01.a | `ac01_a_theme_source_is_tagged_by_type` |
//! | AC-01.b | `ac01_b_*` |
//! | AC-01.c | `ac01_c_dtos_round_trip_and_write_none_as_null` |
//! | AC-01.d | `ac01_d_*` |

use std::collections::BTreeMap;

use sendrook_model::{
    ActiveTheme, Diagnostic, KeyValue, Request, RequestKind, SettingsSnapshot, SnippetDef,
    THEME_SCHEMA, TemplateContent, TemplateInfo, TemplateKind, TemplateList, TemplateSaved,
    TemplatesChanged, Theme, ThemeCatalog, ThemeDef, ThemeFonts, ThemeInfo, ThemePreview,
    ThemeRemoved, ThemeSource, ThemeSwatch, ThemeVariant, UserSettings,
};
use serde_json::{Value, json};

/// `x`, typed like `_like` (drives the deserialization target).
fn typed<T>(_like: &T, x: T) -> T {
    x
}

/// Serializes `v` and reads it back equal (same type); the JSON.
macro_rules! round {
    ($v:expr) => {{
        let v = &$v;
        let got = serde_json::to_value(v).unwrap();
        let back = typed(v, serde_json::from_value(got.clone()).unwrap());
        let again = serde_json::to_value(&back).unwrap();
        assert_eq!(&back, v, "{got}");
        assert_eq!(again, got);
        got
    }};
}

/// The keys of object `v`, sorted.
fn keys(v: &Value) -> Vec<&str> {
    let mut keys: Vec<&str> = v
        .as_object()
        .unwrap_or_else(|| panic!("not an object: {v}"))
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    keys
}

fn frost() -> ThemeDef {
    ThemeDef {
        schema: THEME_SCHEMA.into(),
        name: "Frost".into(),
        author: Some("Ada".into()),
        light: Some(ThemeVariant {
            colors: BTreeMap::from([("bg".into(), "#f8fafc".into())]),
            fonts: ThemeFonts {
                ui: vec!["Inter".into()],
                mono: vec![],
            },
        }),
        dark: Some(ThemeVariant {
            colors: BTreeMap::from([("bg".into(), "#0f172a".into())]),
            fonts: no_fonts(),
        }),
    }
}

fn no_fonts() -> ThemeFonts {
    ThemeFonts {
        ui: vec![],
        mono: vec![],
    }
}

fn info(author: Option<&str>, side: Option<&str>) -> ThemeInfo {
    ThemeInfo {
        id: "file:frost".into(),
        name: "Frost".into(),
        author: author.map(str::to_owned),
        source: ThemeSource::File {
            file: "frost.sendrook-theme.json".into(),
        },
        light: true,
        dark: true,
        swatch: ThemeSwatch {
            side: side.map(str::to_owned),
            main: None,
        },
    }
}

fn template_info(method: Option<&str>) -> TemplateInfo {
    TemplateInfo {
        path: "templates/paginated-get.req.yaml".into(),
        name: "Paginated GET".into(),
        kind: TemplateKind::Request,
        method: method.map(str::to_owned),
        url: method.map(|_| "{{baseUrl}}/items?page={{page}}&per_page=50".to_owned()),
        request_kind: method.map(|_| RequestKind::Http),
        headers: 1,
        has_body: false,
        description: None,
    }
}

#[test]
fn ac01_a_theme_source_is_tagged_by_type() {
    for (v, j) in [
        (ThemeSource::Builtin, json!({"type": "builtin"})),
        (
            ThemeSource::File {
                file: "f.sendrook-theme.json".into(),
            },
            json!({"type": "file", "file": "f.sendrook-theme.json"}),
        ),
        (
            ThemeSource::Plugin {
                plugin_id: "p1".into(),
            },
            json!({"type": "plugin", "plugin_id": "p1"}),
        ),
    ] {
        assert_eq!(round!(v), j);
    }
    assert!(serde_json::from_value::<ThemeSource>(json!({"type": "wasm"})).is_err());
}

#[test]
fn ac01_b_template_kind_and_content_are_tagged() {
    assert_eq!(round!(TemplateKind::Request), json!("request"));
    assert_eq!(round!(TemplateKind::Snippet), json!("snippet"));
    let snippet = SnippetDef {
        name: "Tenant headers".into(),
        description: None,
        headers: vec![KeyValue::new("X-Tenant", "{{tenant}}")],
        body: None,
    };
    let content = TemplateContent::Snippet {
        snippet: snippet.clone(),
    };
    let got = round!(content);
    assert_eq!(got["kind"], "snippet", "{got}");
    assert_eq!(got["snippet"], serde_json::to_value(&snippet).unwrap());
    let request = TemplateContent::Request {
        request: Request::new_of_kind("Paginated GET", RequestKind::Http),
    };
    let got = round!(request);
    assert_eq!(got["kind"], "request", "{got}");
    assert_eq!(got["request"]["name"], "Paginated GET", "{got}");
}

#[test]
fn ac01_b_theme_def_leaves_out_none_and_empty_keys() {
    round!(frost());
    let bare = ThemeDef {
        schema: THEME_SCHEMA.into(),
        name: "Midnight".into(),
        author: None,
        light: None,
        dark: Some(ThemeVariant {
            colors: BTreeMap::from([("bg".into(), "#101010".into())]),
            fonts: no_fonts(),
        }),
    };
    let got = round!(bare);
    assert_eq!(keys(&got), vec!["dark", "name", "schema"], "{got}");
    assert_eq!(
        keys(&got["dark"]),
        vec!["colors"],
        "empty fonts left out: {got}"
    );
    let fonts = round!(ThemeFonts {
        ui: vec!["Inter".into()],
        mono: vec![],
    });
    assert_eq!(fonts, json!({"ui": ["Inter"]}));
    assert_eq!(round!(no_fonts()), json!({}));
}

#[test]
fn ac01_b_snippet_def_leaves_out_none_and_empty_keys() {
    let got = round!(SnippetDef {
        name: "Empty".into(),
        description: None,
        headers: vec![],
        body: None,
    });
    assert_eq!(got, json!({"name": "Empty"}));
    let back: SnippetDef = serde_json::from_value(json!({"name": "B", "body": "x"})).unwrap();
    assert!(back.headers.is_empty());
    assert_eq!(back.body.as_deref(), Some("x"));
}

#[test]
fn ac01_c_dtos_round_trip_and_write_none_as_null() {
    let none_info = round!(info(None, None));
    assert_eq!(none_info["author"], Value::Null, "{none_info}");
    assert_eq!(none_info["swatch"], json!({"side": null, "main": null}));
    round!(info(Some("Ada"), Some("#e2e8f0")));
    round!(ThemeSwatch {
        side: Some("#3b4252".into()),
        main: Some("#2e3440".into()),
    });
    let active = ActiveTheme {
        info: info(Some("Ada"), None),
        def: frost(),
        forced: None,
    };
    let got = round!(active);
    assert_eq!(got["forced"], Value::Null, "{got}");
    round!(ActiveTheme {
        forced: Some(Theme::Dark),
        ..active.clone()
    });
    round!(ThemeCatalog {
        themes: vec![info(None, None)],
        active: active.clone(),
        warnings: vec![Diagnostic::new("color_theme.missing", "missing")],
    });
    let preview = round!(ThemePreview {
        info: info(None, None),
        def: frost(),
        warnings: vec![],
        replaces: None,
    });
    assert_eq!(preview["replaces"], Value::Null, "{preview}");
    round!(ThemePreview {
        info: info(None, None),
        def: frost(),
        warnings: vec![],
        replaces: Some("file:frost".into()),
    });
    let removed = round!(ThemeRemoved {
        warnings: vec![],
        settings: None,
    });
    assert_eq!(removed["settings"], Value::Null, "{removed}");
    round!(ThemeRemoved {
        warnings: vec![],
        settings: Some(SettingsSnapshot {
            settings: UserSettings::default(),
            revision: 3,
        }),
    });
    let snippet_info = round!(TemplateInfo {
        kind: TemplateKind::Snippet,
        headers: 2,
        description: Some("Headers every tenant call needs".into()),
        ..template_info(None)
    });
    for k in ["method", "url", "request_kind"] {
        assert_eq!(snippet_info[k], Value::Null, "{k}: {snippet_info}");
    }
    let request_info = round!(template_info(Some("GET")));
    assert_eq!(request_info["description"], Value::Null, "{request_info}");
    let list = round!(TemplateList {
        workspace: None,
        items: vec![],
        warnings: vec![],
    });
    assert_eq!(list["workspace"], Value::Null, "{list}");
    round!(TemplateList {
        workspace: Some("Shop".into()),
        items: vec![template_info(Some("GET"))],
        warnings: vec![],
    });
    round!(TemplateSaved {
        info: template_info(Some("GET")),
        warnings: vec![Diagnostic::new("request_template.credential_dropped", "x")],
    });
    assert_eq!(
        round!(TemplatesChanged {
            paths: vec!["templates/new.snippet.yaml".into()],
        }),
        json!({"paths": ["templates/new.snippet.yaml"]})
    );
}

#[test]
fn ac01_d_user_settings_color_theme_is_optional_and_left_out_when_none() {
    let mut old = serde_json::to_value(UserSettings::default()).unwrap();
    assert!(old.get("color_theme").is_none(), "None written: {old}");
    old.as_object_mut().unwrap().remove("color_theme");
    let read: UserSettings = serde_json::from_value(old).unwrap();
    assert_eq!(read.color_theme, None);

    let chosen = UserSettings {
        color_theme: Some("file:frost".into()),
        ..UserSettings::default()
    };
    let got = round!(chosen);
    assert_eq!(got["color_theme"], "file:frost", "{got}");
}

#[test]
fn ac01_d_theme_schema_constant() {
    assert_eq!(THEME_SCHEMA, "sendrook.theme/1");
}
