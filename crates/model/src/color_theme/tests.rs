use std::collections::BTreeMap;

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::*;
use crate::{Diagnostic, SettingsSnapshot, Theme, UserSettings};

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

fn variant(colors: &[(&str, &str)]) -> ThemeVariant {
    ThemeVariant {
        colors: colors
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
        fonts: ThemeFonts {
            ui: Vec::new(),
            mono: Vec::new(),
        },
    }
}

fn def(light: Option<ThemeVariant>, dark: Option<ThemeVariant>) -> ThemeDef {
    ThemeDef {
        schema: THEME_SCHEMA.to_string(),
        name: "Frost".to_string(),
        author: None,
        light,
        dark,
    }
}

/// Light and dark.
fn both() -> ThemeDef {
    def(
        Some(variant(&[("bg", "#ffffff")])),
        Some(variant(&[("bg", "#111111")])),
    )
}

fn dark_only() -> ThemeDef {
    def(None, Some(variant(&[("bg", "#2e3440")])))
}

fn light_only() -> ThemeDef {
    def(Some(variant(&[("bg", "#fafafa")])), None)
}

fn info(author: Option<&str>, swatch: ThemeSwatch) -> ThemeInfo {
    ThemeInfo {
        id: "file:frost".to_string(),
        name: "Frost".to_string(),
        author: author.map(str::to_string),
        source: ThemeSource::File {
            file: "frost.sendrook-theme.json".to_string(),
        },
        light: true,
        dark: true,
        swatch,
    }
}

fn active(forced: Option<Theme>) -> ActiveTheme {
    ActiveTheme {
        info: info(
            Some("Ann"),
            ThemeSwatch {
                side: Some("#e6e6ea".to_string()),
                main: Some("#ffffff".to_string()),
            },
        ),
        def: both(),
        forced,
    }
}

fn warning() -> Diagnostic {
    Diagnostic::new("color_theme.unknown_key", "Unknown colour")
        .arg("variant", "dark")
        .arg("key", "bogus")
}

#[test]
fn ac01_a_theme_source_is_tagged_by_type() {
    assert_wire(&ThemeSource::Builtin, json!({"type": "builtin"}));
    assert_wire(
        &ThemeSource::File {
            file: "f.sendrook-theme.json".to_string(),
        },
        json!({"type": "file", "file": "f.sendrook-theme.json"}),
    );
    assert_wire(
        &ThemeSource::Plugin {
            plugin_id: "p1".to_string(),
        },
        json!({"type": "plugin", "plugin_id": "p1"}),
    );
}

#[test]
fn ac01_a_unknown_theme_source_tag_is_a_deserialize_error() {
    assert!(serde_json::from_value::<ThemeSource>(json!({"type": "wasm"})).is_err());
    assert!(
        serde_json::from_value::<ThemeSource>(json!({"file": "f.sendrook-theme.json"})).is_err()
    );
}

#[test]
fn ac01_b_theme_def_round_trips_and_omits_absent_keys() {
    let full = ThemeDef {
        schema: THEME_SCHEMA.to_string(),
        name: "Frost".to_string(),
        author: Some("Ann".to_string()),
        light: Some(ThemeVariant {
            colors: BTreeMap::from([("bg".to_string(), "#ffffff".to_string())]),
            fonts: ThemeFonts {
                ui: vec!["Inter".to_string()],
                mono: vec!["JetBrains Mono".to_string(), "Menlo".to_string()],
            },
        }),
        dark: Some(variant(&[("bg", "#111111"), ("fg-2", "#cccccc")])),
    };
    let wire = round_trip(&full);
    assert_eq!(
        wire,
        json!({
            "schema": "sendrook.theme/1",
            "name": "Frost",
            "author": "Ann",
            "light": {
                "colors": {"bg": "#ffffff"},
                "fonts": {"ui": ["Inter"], "mono": ["JetBrains Mono", "Menlo"]}
            },
            "dark": {"colors": {"bg": "#111111", "fg-2": "#cccccc"}}
        })
    );

    let bare = def(None, Some(variant(&[])));
    assert_wire(
        &bare,
        json!({
            "schema": "sendrook.theme/1",
            "name": "Frost",
            "dark": {"colors": {}}
        }),
    );
}

#[test]
fn ac01_b_empty_fonts_omit_their_keys_and_variant_fields_default() {
    let fonts = ThemeFonts {
        ui: Vec::new(),
        mono: Vec::new(),
    };
    assert_wire(&fonts, json!({}));
    let mono = ThemeFonts {
        ui: Vec::new(),
        mono: vec!["Menlo".to_string()],
    };
    assert_wire(&mono, json!({"mono": ["Menlo"]}));

    // A variant written as `{}` (the built-in Default) reads as empty colours and fonts.
    let empty: ThemeVariant = serde_json::from_value(json!({})).unwrap();
    assert_eq!(empty, variant(&[]));
    let read: ThemeDef = serde_json::from_value(json!({
        "schema": "sendrook.theme/1",
        "name": "Sendrook Default",
        "light": {},
        "dark": {}
    }))
    .unwrap();
    assert_eq!(read.light, Some(variant(&[])));
    assert_eq!(read.dark, Some(variant(&[])));
    assert_eq!(read.author, None);
}

#[test]
fn ac01_c_theme_dtos_round_trip_and_write_null_for_none() {
    let swatch = ThemeSwatch {
        side: None,
        main: None,
    };
    assert_eq!(round_trip(&swatch), json!({"side": null, "main": null}));
    round_trip(&ThemeSwatch {
        side: Some("#3b4252".to_string()),
        main: Some("#2e3440".to_string()),
    });

    let plain = info(None, swatch.clone());
    let wire = round_trip(&plain);
    assert_eq!(wire["author"], Value::Null);
    assert_eq!(
        wire["source"],
        json!({"type": "file", "file": "frost.sendrook-theme.json"})
    );
    assert_eq!(wire["swatch"], json!({"side": null, "main": null}));
    assert_eq!(wire["light"], json!(true));
    round_trip(&info(Some("Ann"), swatch));

    let unforced = round_trip(&active(None));
    assert_eq!(unforced["forced"], Value::Null);
    assert_eq!(
        round_trip(&active(Some(Theme::Dark)))["forced"],
        json!("Dark")
    );

    let catalog = ThemeCatalog {
        themes: vec![active(None).info],
        active: active(Some(Theme::Light)),
        warnings: vec![warning()],
    };
    round_trip(&catalog);

    let preview = ThemePreview {
        info: active(None).info,
        def: dark_only(),
        warnings: vec![warning()],
        replaces: None,
    };
    assert_eq!(round_trip(&preview)["replaces"], Value::Null);
    round_trip(&ThemePreview {
        replaces: Some("file:frost".to_string()),
        ..preview
    });

    let removed = ThemeRemoved {
        warnings: Vec::new(),
        settings: None,
    };
    assert_eq!(
        round_trip(&removed),
        json!({"warnings": [], "settings": null})
    );
    round_trip(&ThemeRemoved {
        warnings: vec![warning()],
        settings: Some(SettingsSnapshot {
            settings: UserSettings::default(),
            revision: 3,
        }),
    });
}

#[test]
fn ac01_d_color_theme_setting_is_optional_and_skipped_when_none() {
    let old: UserSettings = serde_json::from_value(json!({"theme": "Dark"})).unwrap();
    assert_eq!(old.color_theme, None);
    assert_eq!(UserSettings::default().color_theme, None);

    let wire = serde_json::to_value(UserSettings::default()).unwrap();
    assert!(
        wire.get("color_theme").is_none(),
        "None wrote a color_theme key: {wire}"
    );

    let chosen = UserSettings {
        color_theme: Some("file:frost".to_string()),
        ..UserSettings::default()
    };
    let wire = serde_json::to_value(&chosen).unwrap();
    assert_eq!(wire["color_theme"], json!("file:frost"));
    let back: UserSettings = serde_json::from_value(wire).unwrap();
    assert_eq!(back, chosen);
}

#[test]
fn ac01_d_theme_schema_is_version_one() {
    assert_eq!(THEME_SCHEMA, "sendrook.theme/1");
}

#[test]
fn ac09_a_effective_mode_follows_the_theme_variants() {
    assert_eq!(effective_mode(Theme::System, &both()), Theme::System);
    assert_eq!(effective_mode(Theme::Light, &both()), Theme::Light);
    assert_eq!(effective_mode(Theme::Dark, &both()), Theme::Dark);
    assert_eq!(effective_mode(Theme::Light, &dark_only()), Theme::Dark);
    assert_eq!(effective_mode(Theme::System, &dark_only()), Theme::Dark);
    assert_eq!(effective_mode(Theme::Dark, &light_only()), Theme::Light);
    assert_eq!(effective_mode(Theme::System, &light_only()), Theme::Light);
}
