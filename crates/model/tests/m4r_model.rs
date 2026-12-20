//! Model contract for environment colours, the `ctrl` shortcut modifier, delete receipts and
//! menu bindings.
//!
//! The TypeScript side of these types (`specta` derive) is checked by the bindings drift test
//! of the app (`cargo test -p sendrook-app --test it bindings::`), since this crate's tests build
//! without the `specta` feature.

use sendrook_model::{
    DeleteReceipt, Diagnostic, EnvColor, EnvDeleteReceipt, Environment, ExampleDeleteReceipt, Id,
    MenuBinding, ModelError, ShortcutBinding, UserSettings, Workspace, from_yaml, to_yaml,
};
use serde_json::json;

const ENV_ID: &str = "01HZX3J8Q4M5N6P7R8S9T0V1W2";

fn env_yaml(color_line: &str) -> String {
    format!(
        "id: {ENV_ID}\nname: Production\n{color_line}variables:\n- key: base\n  value: https://api.example.com\n"
    )
}

// ---- AC-10.a: environment colour ----

#[test]
fn ac10_a_color_red_reads_as_some_red_and_writes_back() {
    let env: Environment = from_yaml(&env_yaml("color: red\n")).unwrap();
    assert_eq!(env.color, Some(EnvColor::Red));
    assert_eq!(env.name, "Production");

    let written = to_yaml(&env).unwrap();
    assert!(
        written.lines().any(|l| l == "color: red"),
        "yaml:\n{written}"
    );
    let back: Environment = from_yaml(&written).unwrap();
    assert_eq!(back, env);
}

#[test]
fn ac10_a_every_color_is_lowercase_in_yaml() {
    for (text, color) in [
        ("gray", EnvColor::Gray),
        ("green", EnvColor::Green),
        ("amber", EnvColor::Amber),
        ("red", EnvColor::Red),
    ] {
        let env: Environment = from_yaml(&env_yaml(&format!("color: {text}\n"))).unwrap();
        assert_eq!(env.color, Some(color), "color: {text}");
        let written = to_yaml(&env).unwrap();
        assert!(
            written.lines().any(|l| l == format!("color: {text}")),
            "yaml:\n{written}"
        );
        assert_eq!(serde_json::to_value(color).unwrap(), json!(text));
    }
}

#[test]
fn ac10_a_missing_color_is_none_and_round_trips_byte_for_byte() {
    let source = env_yaml("");
    let env: Environment = from_yaml(&source).unwrap();
    assert_eq!(env.color, None);
    assert!(env.extra.is_empty(), "color must not land in extra");
    assert_eq!(to_yaml(&env).unwrap(), source);
}

#[test]
fn ac10_a_removing_color_drops_the_key() {
    let mut env: Environment = from_yaml(&env_yaml("color: amber\n")).unwrap();
    env.color = None;
    let written = to_yaml(&env).unwrap();
    assert!(!written.contains("color"), "yaml:\n{written}");
    assert_eq!(written, env_yaml(""));
}

// ---- AC-10.b: unknown colour is a positioned parse error ----
// The model reports the line and column; the workspace loader wraps every `ModelError::Yaml`
// into `workspace.parse` together with the file path, so a correct line here is what gives the
// user "file + line".

#[test]
fn ac10_b_unknown_color_is_parse_error_with_line() {
    let source = env_yaml("color: purple\n");
    let err = from_yaml::<Environment>(&source).unwrap_err();
    match err {
        ModelError::Yaml { line, column, .. } => {
            assert_eq!(line, 3, "error: {err}");
            assert!(column > 0, "error: {err}");
        }
        other => panic!("expected YAML error, got {other:?}"),
    }
}

#[test]
fn ac10_b_colors_are_case_sensitive_lowercase() {
    assert!(from_yaml::<Environment>(&env_yaml("color: Red\n")).is_err());
    assert!(from_yaml::<Environment>(&env_yaml("color: red\n")).is_ok());
}

// ---- AC-11.a: ctrl modifier on shortcut bindings ----

#[test]
fn ac11_a_old_settings_without_ctrl_load_as_false() {
    let old = json!({
        "shortcuts": {
            "palette": [
                { "key": "k", "code": "KeyK", "mod_key": true, "alt": false, "shift": false }
            ]
        }
    });
    let settings: UserSettings = serde_json::from_value(old).unwrap();
    let binding = &settings.shortcuts["palette"][0];
    assert!(!binding.ctrl);
    assert!(binding.mod_key);
    assert_eq!(binding.key, "k");
    assert_eq!(binding.code.as_deref(), Some("KeyK"));
    assert!(settings.extra.is_empty(), "nothing lands in extra");
}

#[test]
fn ac11_a_ctrl_false_is_not_written() {
    let binding: ShortcutBinding = serde_json::from_value(
        json!({ "key": "b", "code": null, "mod_key": true, "alt": false, "shift": false }),
    )
    .unwrap();
    let value = serde_json::to_value(&binding).unwrap();
    assert!(value.get("ctrl").is_none(), "json: {value}");

    let mut settings = UserSettings::default();
    settings
        .shortcuts
        .insert("toggle-sidebar".into(), vec![binding]);
    let text = serde_json::to_string(&settings).unwrap();
    assert!(!text.contains("\"ctrl\""), "json: {text}");
}

#[test]
fn ac11_a_ctrl_true_is_written_and_read_back() {
    let binding: ShortcutBinding = serde_json::from_value(json!({
        "key": "e", "code": "KeyE", "mod_key": false, "alt": false, "shift": false, "ctrl": true
    }))
    .unwrap();
    assert!(binding.ctrl);
    let value = serde_json::to_value(&binding).unwrap();
    assert_eq!(value["ctrl"], json!(true));
    let back: ShortcutBinding = serde_json::from_value(value).unwrap();
    assert_eq!(back, binding);
}

// ---- Contract: receipts and menu bindings ----
// Exhaustive patterns pin the field set named by the contract (a missing or extra field fails
// to compile); the only field type it states is `warnings: Vec<Diagnostic>`.

fn delete_receipt_warnings(r: DeleteReceipt) -> Vec<Diagnostic> {
    let DeleteReceipt { warnings, .. } = r;
    warnings
}

fn env_delete_receipt_warnings(r: EnvDeleteReceipt) -> Vec<Diagnostic> {
    let EnvDeleteReceipt {
        snapshot: _,
        undo: _,
        warnings,
    } = r;
    warnings
}

fn example_delete_receipt_warnings(r: ExampleDeleteReceipt) -> Vec<Diagnostic> {
    let ExampleDeleteReceipt { undo: _, warnings } = r;
    warnings
}

fn menu_binding_is_command_and_accelerator(b: MenuBinding) {
    let MenuBinding {
        command: _,
        accelerator: _,
    } = b;
}

#[test]
fn contract_receipts_and_menu_binding_have_the_named_fields() {
    let names = [
        std::any::type_name_of_val(&(delete_receipt_warnings as fn(_) -> _)),
        std::any::type_name_of_val(&(env_delete_receipt_warnings as fn(_) -> _)),
        std::any::type_name_of_val(&(example_delete_receipt_warnings as fn(_) -> _)),
        std::any::type_name_of_val(&(menu_binding_is_command_and_accelerator as fn(_))),
    ];
    for (name, ty) in names.iter().zip([
        "DeleteReceipt",
        "EnvDeleteReceipt",
        "ExampleDeleteReceipt",
        "MenuBinding",
    ]) {
        assert!(name.contains(ty), "{name}");
    }
}

// ---- Workspace default environment ----

const WS_ID: &str = "01HZX3J8Q4M5N6P7R8S9T0V1W3";

fn manifest_yaml(extra_line: &str) -> String {
    format!("id: {WS_ID}\nname: Shop\nformat_version: 1\n{extra_line}")
}

#[test]
fn default_env_reads_from_and_writes_to_the_manifest_key() {
    let ws: Workspace = from_yaml(&manifest_yaml(&format!("default_env: {ENV_ID}\n"))).unwrap();
    assert_eq!(ws.default_env, Some(ENV_ID.parse::<Id>().unwrap()));
    assert!(ws.extra.is_empty(), "not an unknown field");
    let written = to_yaml(&ws).unwrap();
    assert!(
        written
            .lines()
            .any(|l| l == format!("default_env: {ENV_ID}")),
        "yaml:\n{written}"
    );
}

#[test]
fn absent_default_env_is_none_and_not_written() {
    let ws: Workspace = from_yaml(&manifest_yaml("")).unwrap();
    assert_eq!(ws.default_env, None);
    assert!(!to_yaml(&ws).unwrap().contains("default_env"));
}

// ---- Onboarding flag ----

#[test]
fn onboarding_seen_absent_from_an_existing_file_is_true() {
    let s: UserSettings = serde_json::from_value(json!({ "theme": "Dark" })).unwrap();
    assert!(s.onboarding_seen);
    assert!(s.extra.is_empty());
    let s: UserSettings = serde_json::from_value(json!({})).unwrap();
    assert!(s.onboarding_seen);
}

#[test]
fn onboarding_seen_defaults_to_false_and_is_always_written() {
    assert!(!UserSettings::default().onboarding_seen);
    for flag in [false, true] {
        let s = UserSettings {
            onboarding_seen: flag,
            ..UserSettings::default()
        };
        let v = serde_json::to_value(&s).unwrap();
        assert_eq!(v["onboarding_seen"], json!(flag));
        let back: UserSettings = serde_json::from_value(v).unwrap();
        assert_eq!(back.onboarding_seen, flag);
    }
}
