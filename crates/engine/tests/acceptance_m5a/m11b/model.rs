//! The plugin model types through serde: `Auth::Plugin` (YAML/JSON `type: plugin`, map
//! `fields`, unknown keys kept), `PluginManifest.extra`, `UserSettings.plugins`,
//! `PluginStatus`, `ImportFormat::Plugin`, `ImportSource.plugin`,
//! `VariableContext.functions`, `PluginError::args()` and malformed input.
//!
//! | Clause | Test |
//! |---|---|
//! | AC-01.a | `ac01_a_plugin_auth_round_trips_yaml_and_json` |
//! | AC-01.b | `ac01_b_manifest_keeps_unknown_keys_and_skips_absent_author` |
//! | AC-01.c | `ac01_c_user_settings_plugins_absent_when_empty` |
//! | AC-01.d | `ac01_d_status_format_source_context_and_plugin_error_args` |
//! | AC-01.e | `ac01_e_malformed_plugin_auth_does_not_deserialize` |

use sendrook_engine::plugins::PluginError;
use sendrook_model::{
    Auth, ImportFormat, ImportSource, InstalledPlugin, PluginAuth, PluginGrants, PluginManifest,
    PluginRef, PluginStatus, UserSettings, VariableContext, from_yaml, to_yaml,
};
use serde_json::{Value, json};

use super::support::args;

fn plugin_auth() -> Auth {
    let mut extra = sendrook_model::Extra::new();
    extra.insert("x".into(), json!(2));
    Auth::Plugin(PluginAuth {
        plugin: "p".into(),
        auth_type: "t".into(),
        fields: args(&[("a", "1")]),
        extra,
    })
}

#[test]
fn ac01_a_plugin_auth_round_trips_yaml_and_json() {
    let auth = plugin_auth();
    let yaml = to_yaml(&auth).unwrap();
    for line in [
        "type: plugin",
        "plugin: p",
        "auth_type: t",
        "fields:",
        "x: 2",
    ] {
        assert!(
            yaml.lines().any(|l| l.trim_end() == line),
            "{line} in\n{yaml}"
        );
    }
    let fields_at = yaml.lines().position(|l| l == "fields:").unwrap();
    let a = yaml.lines().nth(fields_at + 1).unwrap();
    assert!(a.starts_with("  a: "), "fields is a map: {yaml}");
    assert_eq!(from_yaml::<Auth>(&yaml).unwrap(), auth);

    let text = serde_json::to_string(&auth).unwrap();
    assert!(text.contains(r#""type":"plugin""#), "{text}");
    let back: Auth = serde_json::from_str(&text).unwrap();
    assert_eq!(back, auth);
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["fields"], json!({"a": "1"}));
    assert_eq!(v["x"], json!(2));
}

#[test]
fn ac01_b_manifest_keeps_unknown_keys_and_skips_absent_author() {
    let text = json!({
        "schema": "sendrook.plugin/1",
        "abi": 1,
        "id": "p",
        "name": "P",
        "version": "1.0.0",
        "homepage": "h",
    });
    let m: PluginManifest = serde_json::from_value(text).unwrap();
    assert_eq!(m.extra["homepage"], json!("h"));
    assert_eq!(m.author, None);
    let out = serde_json::to_value(&m).unwrap();
    assert_eq!(out["homepage"], json!("h"));
    assert!(out.get("author").is_none(), "{out}");
}

#[test]
fn ac01_c_user_settings_plugins_absent_when_empty() {
    let mut base = serde_json::to_value(UserSettings::default()).unwrap();
    base.as_object_mut().unwrap().remove("plugins");
    let s: UserSettings = serde_json::from_value(base).unwrap();
    assert!(s.plugins.is_empty());
    let out = serde_json::to_value(&s).unwrap();
    assert!(out.get("plugins").is_none(), "{out}");

    let mut s = s;
    s.plugins.push(InstalledPlugin {
        id: "auth-const".into(),
        version: "1.0.0".into(),
        sha256: "0".repeat(64),
        status: PluginStatus::New,
        grants: PluginGrants::default(),
        source: "/in/auth_const.wasm".into(),
        installed_unix_ms: 1,
    });
    let out = serde_json::to_value(&s).unwrap();
    let row = &out["plugins"][0];
    assert_eq!(row["status"], json!("new"), "{row}");
    assert_eq!(
        row["grants"],
        json!({"network": false, "variables": false, "secrets": false})
    );
    assert_eq!(row["installed_unix_ms"], json!(1));
}

#[test]
fn ac01_d_status_format_source_context_and_plugin_error_args() {
    for (status, text) in [
        (PluginStatus::New, "new"),
        (PluginStatus::Enabled, "enabled"),
        (PluginStatus::Disabled, "disabled"),
    ] {
        assert_eq!(serde_json::to_value(&status).unwrap(), json!(text));
        let back: PluginStatus = serde_json::from_value(json!(text)).unwrap();
        assert_eq!(back, status);
    }
    assert_eq!(
        serde_json::to_value(ImportFormat::Plugin).unwrap(),
        json!("plugin")
    );
    let back: ImportFormat = serde_json::from_value(json!("plugin")).unwrap();
    assert_eq!(back, ImportFormat::Plugin);

    let source = json!({
        "path": "x.json",
        "name": "x.json",
        "files": 1,
        "format": "plugin",
        "error": null,
        "items": [],
        "examples": 0,
        "scripts": 0,
        "secrets": 0,
        "warnings": [],
    });
    let mut src: ImportSource = serde_json::from_value(source).unwrap();
    assert_eq!(src.plugin, None);
    let out = serde_json::to_value(&src).unwrap();
    assert!(out.get("plugin").is_none(), "{out}");
    src.plugin = Some(PluginRef {
        id: "thunder".into(),
        label: "Thunder Client".into(),
    });
    let out = serde_json::to_value(&src).unwrap();
    assert_eq!(
        out["plugin"],
        json!({"id": "thunder", "label": "Thunder Client"})
    );

    let ctx = json!({
        "request_id": sendrook_model::Id::new(),
        "revision": 1,
        "variables": [],
        "requests": [],
        "issues": [],
    });
    let mut ctx: VariableContext = serde_json::from_value(ctx).unwrap();
    assert!(ctx.functions.is_empty());
    let out = serde_json::to_value(&ctx).unwrap();
    assert!(out.get("functions").is_none(), "{out}");
    ctx.functions = vec!["faker.name".into()];
    let out = serde_json::to_value(&ctx).unwrap();
    assert_eq!(out["functions"], json!(["faker.name"]));

    let e = PluginError::ManifestInvalid {
        file: "f".into(),
        reason: "id".into(),
    };
    assert_eq!(e.args(), args(&[("file", "f"), ("reason", "id")]));
}

#[test]
fn ac01_e_malformed_plugin_auth_does_not_deserialize() {
    assert!(serde_json::from_value::<Auth>(json!({"type": "plugin"})).is_err());
    let list_fields = json!({"type": "plugin", "plugin": "p", "auth_type": "t", "fields": ["a"]});
    assert!(serde_json::from_value::<Auth>(list_fields).is_err());
}
