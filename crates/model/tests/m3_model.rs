//! M3 model contract (T1): serde shape of a variable row (AC-01.b).

use sendrook_model::{Extra, Variable, from_yaml, to_yaml};
use serde_json::json;

#[path = "m3_model/m7a.rs"]
mod m7a;
#[path = "m3_model/m7b.rs"]
mod m7b;
#[path = "m3_model/m8a.rs"]
mod m8a;
#[path = "m3_model/m8b.rs"]
#[expect(
    clippy::doc_lazy_continuation,
    reason = "a doc line of the red-audited m8b.rs starts with `+`"
)]
mod m8b;
#[path = "m3_model/m9a.rs"]
mod m9a;
#[path = "m3_model/m9b.rs"]
mod m9b;

fn variable(enabled: bool, prompt: bool, description: Option<&str>) -> Variable {
    Variable {
        key: "base".into(),
        value: "http://h".into(),
        enabled,
        prompt,
        secret: false,
        description: description.map(Into::into),
        extra: Extra::new(),
    }
}

/// Top-level keys of a serialized YAML mapping, in written order.
fn key_order(yaml: &str) -> Vec<String> {
    yaml.lines()
        .filter(|l| !l.starts_with(' ') && !l.is_empty())
        .map(|l| l.split(':').next().unwrap().to_owned())
        .collect()
}

// ---- AC-01.b: variable row key order + defaults ----

#[test]
fn ac01b_variable_writes_keys_in_fixed_order() {
    let yaml = to_yaml(&variable(false, true, Some("Base URL"))).unwrap();
    assert_eq!(
        key_order(&yaml),
        ["key", "value", "enabled", "prompt", "description"],
        "yaml:\n{yaml}"
    );
    let back: Variable = from_yaml(&yaml).unwrap();
    assert_eq!(back, variable(false, true, Some("Base URL")));
}

#[test]
fn ac01b_variable_omits_default_flags_and_missing_description() {
    let yaml = to_yaml(&variable(true, false, None)).unwrap();
    assert_eq!(key_order(&yaml), ["key", "value"], "yaml:\n{yaml}");
}

#[test]
fn ac01b_variable_writes_only_non_default_flag() {
    let disabled = to_yaml(&variable(false, false, None)).unwrap();
    assert_eq!(key_order(&disabled), ["key", "value", "enabled"]);
    assert!(disabled.contains("enabled: false"), "yaml:\n{disabled}");

    let prompted = to_yaml(&variable(true, true, None)).unwrap();
    assert_eq!(key_order(&prompted), ["key", "value", "prompt"]);
    assert!(prompted.contains("prompt: true"), "yaml:\n{prompted}");
}

#[test]
fn ac01b_variable_reads_missing_flags_as_defaults() {
    let v: Variable = from_yaml("key: base\nvalue: http://h\n").unwrap();
    assert!(v.enabled, "missing enabled → true");
    assert!(!v.prompt, "missing prompt → false");
    assert_eq!(v.description, None);
    assert_eq!(v, variable(true, false, None));
}

#[test]
fn ac01b_variable_reads_explicit_flags() {
    let v: Variable =
        from_yaml("key: base\nvalue: http://h\nenabled: false\nprompt: true\ndescription: d\n")
            .unwrap();
    assert_eq!(v, variable(false, true, Some("d")));
}

#[test]
fn ac01b_variable_keeps_unknown_keys() {
    let v: Variable = from_yaml("key: base\nvalue: http://h\nx-future: 7\n").unwrap();
    assert_eq!(v.extra.get("x-future"), Some(&json!(7)));
    let yaml = to_yaml(&v).unwrap();
    assert_eq!(
        key_order(&yaml),
        ["key", "value", "x-future"],
        "yaml:\n{yaml}"
    );
}
