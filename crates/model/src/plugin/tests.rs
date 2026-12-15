use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::*;
use crate::{
    Auth, CURRENT_FORMAT_VERSION, Id, ImportFormat, ImportSource, UserSettings, VariableContext,
    from_yaml, to_yaml,
};

fn plugin_auth() -> Auth {
    let mut extra = crate::Extra::new();
    extra.insert("x".into(), json!(2));
    Auth::Plugin(PluginAuth {
        plugin: "p".into(),
        auth_type: "t".into(),
        fields: BTreeMap::from([("a".to_owned(), "1".to_owned())]),
        extra,
    })
}

fn installed() -> InstalledPlugin {
    InstalledPlugin {
        id: "token-auth".into(),
        version: "1.0.0".into(),
        sha256: "ab".repeat(32),
        status: PluginStatus::New,
        grants: PluginGrants {
            network: true,
            variables: false,
            secrets: false,
        },
        source: "/Users/me/plugins/token-auth.wasm".into(),
        installed_unix_ms: 1_765_000_000_000,
    }
}

fn import_source(plugin: Option<PluginRef>) -> ImportSource {
    ImportSource {
        path: "/tmp/a.custom".into(),
        name: "a.custom".into(),
        files: 1,
        format: Some(ImportFormat::Plugin),
        error: None,
        items: vec![],
        examples: 0,
        scripts: 0,
        secrets: 0,
        warnings: vec![],
        plugin,
    }
}

fn variable_context(functions: Vec<String>) -> VariableContext {
    VariableContext {
        request_id: Id::new(),
        revision: 1,
        variables: vec![],
        requests: vec![],
        issues: vec![],
        functions,
    }
}

// ---- AC-01.a: `Auth::Plugin` wire shape ----

#[test]
fn ac01_a_plugin_auth_yaml_has_type_plugin_fields_map_and_extra() {
    let auth = plugin_auth();
    let yaml = to_yaml(&auth).unwrap();
    let lines: Vec<&str> = yaml.lines().collect();
    for line in [
        "type: plugin",
        "plugin: p",
        "auth_type: t",
        "fields:",
        "x: 2",
    ] {
        assert!(lines.contains(&line), "no `{line}` in:\n{yaml}");
    }
    let tree: Value = from_yaml(&yaml).unwrap();
    assert_eq!(
        tree,
        json!({"type": "plugin", "plugin": "p", "auth_type": "t", "fields": {"a": "1"}, "x": 2})
    );
    assert_eq!(from_yaml::<Auth>(&yaml).unwrap(), auth);
}

#[test]
fn ac01_a_plugin_auth_json_round_trip_keeps_the_unknown_key() {
    let text = r#"{"type":"plugin","plugin":"p","auth_type":"t","fields":{"a":"1"},"x":2}"#;
    let auth: Auth = serde_json::from_str(text).unwrap();
    assert_eq!(auth, plugin_auth());
    let wire = serde_json::to_value(&auth).unwrap();
    assert_eq!(wire["type"], "plugin");
    assert_eq!(wire, serde_json::from_str::<Value>(text).unwrap());
}

#[test]
fn ac01_a_plugin_auth_without_fields_reads_an_empty_map() {
    let auth: Auth =
        serde_json::from_value(json!({"type": "plugin", "plugin": "p", "auth_type": "t"})).unwrap();
    let Auth::Plugin(plugin) = auth else {
        panic!("not a plugin auth: {auth:?}");
    };
    assert!(plugin.fields.is_empty());
    assert!(plugin.extra.is_empty());
}

// ---- AC-01.b: `PluginManifest` keeps unknown keys ----

#[test]
fn ac01_b_manifest_keeps_unknown_keys_and_omits_a_missing_author() {
    let text = json!({
        "schema": "sendrook.plugin/1",
        "abi": 1,
        "id": "token-auth",
        "name": "Token Auth",
        "version": "1.0.0",
        "homepage": "h"
    });
    let manifest: PluginManifest = serde_json::from_value(text).unwrap();
    assert_eq!(manifest.extra.get("homepage"), Some(&json!("h")));
    assert_eq!(manifest.author, None);
    assert_eq!(manifest.schema, PLUGIN_SCHEMA);
    assert_eq!(manifest.abi, PLUGIN_ABI);

    let wire = serde_json::to_value(&manifest).unwrap();
    assert_eq!(wire["homepage"], "h");
    assert!(wire.get("author").is_none(), "{wire}");
    assert_eq!(
        serde_json::from_value::<PluginManifest>(wire).unwrap(),
        manifest
    );
}

// ---- AC-01.c: `UserSettings.plugins` ----

#[test]
fn ac01_c_old_settings_read_no_plugins_and_write_no_plugins_key() {
    let settings: UserSettings = serde_json::from_value(json!({"language": "vi"})).unwrap();
    assert_eq!(settings.plugins, Vec::<InstalledPlugin>::new());
    let wire = serde_json::to_value(&settings).unwrap();
    assert!(wire.get("plugins").is_none(), "{wire}");
    assert!(
        serde_json::to_value(UserSettings::default())
            .unwrap()
            .get("plugins")
            .is_none()
    );
}

#[test]
fn ac01_c_settings_with_a_plugin_write_status_grants_and_install_time() {
    let settings = UserSettings {
        plugins: vec![installed()],
        ..UserSettings::default()
    };
    let wire = serde_json::to_value(&settings).unwrap();
    assert_eq!(
        wire["plugins"],
        json!([{
            "id": "token-auth",
            "version": "1.0.0",
            "sha256": "ab".repeat(32),
            "status": "new",
            "grants": {"network": true, "variables": false, "secrets": false},
            "source": "/Users/me/plugins/token-auth.wasm",
            "installed_unix_ms": 1_765_000_000_000u64
        }])
    );
    assert_eq!(
        serde_json::from_value::<UserSettings>(wire).unwrap(),
        settings
    );
}

// ---- AC-01.d: enum names and optional keys ----

#[test]
fn ac01_d_plugin_status_is_snake_case() {
    for (status, name) in [
        (PluginStatus::New, "new"),
        (PluginStatus::Enabled, "enabled"),
        (PluginStatus::Disabled, "disabled"),
    ] {
        assert_eq!(serde_json::to_value(status.clone()).unwrap(), json!(name));
        assert_eq!(
            serde_json::from_value::<PluginStatus>(json!(name)).unwrap(),
            status
        );
    }
}

#[test]
fn ac01_d_import_format_plugin_is_named_plugin() {
    assert_eq!(
        serde_json::to_value(ImportFormat::Plugin).unwrap(),
        json!("plugin")
    );
    assert_eq!(
        serde_json::from_value::<ImportFormat>(json!("plugin")).unwrap(),
        ImportFormat::Plugin
    );
}

#[test]
fn ac01_d_import_source_writes_plugin_only_when_set() {
    let none = serde_json::to_value(import_source(None)).unwrap();
    assert!(none.get("plugin").is_none(), "{none}");
    let mut without = none.clone();
    without.as_object_mut().unwrap().remove("plugin");
    assert_eq!(
        serde_json::from_value::<ImportSource>(without).unwrap(),
        import_source(None)
    );

    let source = import_source(Some(PluginRef {
        id: "har-plus".into(),
        label: "HAR Plus".into(),
    }));
    let some = serde_json::to_value(&source).unwrap();
    assert_eq!(
        some["plugin"],
        json!({"id": "har-plus", "label": "HAR Plus"})
    );
    assert_eq!(some["format"], json!("plugin"));
    assert_eq!(
        serde_json::from_value::<ImportSource>(some).unwrap(),
        source
    );
}

#[test]
fn ac01_d_variable_context_writes_functions_only_when_not_empty() {
    let empty = variable_context(vec![]);
    let wire = serde_json::to_value(&empty).unwrap();
    assert!(wire.get("functions").is_none(), "{wire}");
    assert_eq!(
        serde_json::from_value::<VariableContext>(wire).unwrap(),
        empty
    );

    let named = variable_context(vec!["faker.name".into()]);
    let wire = serde_json::to_value(&named).unwrap();
    assert_eq!(wire["functions"], json!(["faker.name"]));
    assert_eq!(
        serde_json::from_value::<VariableContext>(wire).unwrap(),
        named
    );
}

// ---- AC-01.e: malformed plugin auth ----

#[test]
fn ac01_e_plugin_auth_without_plugin_is_a_deserialize_error() {
    let result = serde_json::from_value::<Auth>(json!({"type": "plugin"}));
    assert!(result.is_err(), "{result:?}");
}

#[test]
fn ac01_e_plugin_auth_fields_not_a_map_is_a_deserialize_error() {
    let result = serde_json::from_value::<Auth>(
        json!({"type": "plugin", "plugin": "p", "auth_type": "t", "fields": ["a"]}),
    );
    assert!(result.is_err(), "{result:?}");
    let yaml = "type: plugin\nplugin: p\nauth_type: t\nfields:\n- a\n";
    assert!(from_yaml::<Auth>(yaml).is_err());
}

// ---- AC-38.a: format version ----

#[test]
fn ac38_a_current_format_version_is_11() {
    assert_eq!(CURRENT_FORMAT_VERSION, 11);
}
