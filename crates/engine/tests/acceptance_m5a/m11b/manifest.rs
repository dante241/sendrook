//! Manifest, module and host-glob checks through the engine re-exports
//! `sendrook_engine::plugins::{parse_manifest, embedded_manifest, validate_module,
//! host_allowed, glob_valid, PluginError}` (the engine is the only crate depending on
//! the plugin crate), on the fixture modules and small hand-written WAT modules.
//!
//! | Clause | Test |
//! |---|---|
//! | AC-04.a | `ac04_a_full_cognito_manifest_parses` |
//! | AC-04.b | `ac04_b_invalid_fields_name_their_reason` |
//! | AC-04.c | `ac04_c_abi_json_and_size_limits` |
//! | AC-04.d | `ac04_d_boundary_values_are_valid_and_unknown_keys_kept` |
//! | AC-05.a | `ac05_a_embedded_manifest_first_section_or_none` |
//! | AC-05.b | `ac05_b_fixture_modules_validate_with_their_manifests` |
//! | AC-05.c | `ac05_c_unknown_imports_are_refused` |
//! | AC-05.d | `ac05_d_missing_exports_are_named_in_order` |
//! | AC-05.e | `ac05_e_bytes_that_are_not_wasm_are_an_invalid_module` |
//! | AC-16.a | `ac16_a_wildcard_label_glob` |
//! | AC-16.b | `ac16_b_inner_wildcard_glob` |
//! | AC-16.c | `ac16_c_ip_and_localhost_globs` |
//! | AC-16.d | `ac16_d_other_schemes_and_invalid_globs` |
//! | AC-16.e | `ac16_e_url_parsing_edge_cases` |

use std::collections::BTreeMap;

use sendrook_engine::fixture::plugin_wasm;
use sendrook_engine::plugins::{
    PluginError, embedded_manifest, glob_valid, host_allowed, parse_manifest, validate_module,
};
use sendrook_model::PluginManifest;
use serde_json::{Value, json};

use super::support::{args, manifest_of, wat_str};

/// The Cognito manifest of the Fixture GUI (`abi 1`).
fn cognito() -> Value {
    json!({
        "schema": "sendrook.plugin/1",
        "abi": 1,
        "id": "cognito-auth",
        "name": "Cognito Auth",
        "version": "1.2.0",
        "description": "Adds an auth type that signs in to Amazon Cognito user pools and refreshes the ID token before each request.",
        "provides": {"auth": [{
            "type": "cognito",
            "label": "Amazon Cognito",
            "fields": [
                {"key": "client_id", "label": "Client ID"},
                {"key": "client_secret", "label": "Client secret", "secret": true},
                {"key": "user_pool", "label": "User pool", "placeholder": "eu-west-1_AbC123"}
            ]
        }]},
        "permissions": {
            "network": {"hosts": ["*.amazoncognito.com", "cognito-idp.*.amazonaws.com"]},
            "variables": {"prefix": "cognito"},
            "secrets": {"reason": "Not needed for sign-in with client credentials"}
        }
    })
}

fn parse(v: &Value) -> Result<PluginManifest, PluginError> {
    parse_manifest(v.to_string().as_bytes(), "plugin.json")
}

fn err_of<T: std::fmt::Debug>(r: Result<T, PluginError>) -> (String, BTreeMap<String, String>) {
    match r {
        Ok(v) => panic!("unexpectedly succeeded with {v:?}"),
        Err(e) => (e.code().to_owned(), e.args()),
    }
}

/// The `reason` of the `plugin.manifest_invalid` that `v` yields.
fn reason(v: &Value) -> String {
    let (code, args) = err_of(parse(v));
    assert_eq!(code, "plugin.manifest_invalid", "{v} → {args:?}");
    assert_eq!(args["file"], "plugin.json");
    args["reason"].clone()
}

/// `cognito()` with `edit` applied.
fn edited(edit: impl FnOnce(&mut Value)) -> Value {
    let mut v = cognito();
    edit(&mut v);
    v
}

/// A module with `fields`, preceded by custom section `sendrook-plugin` = `manifest`.
fn module(manifest: Option<&Value>, fields: &str) -> Vec<u8> {
    let section = manifest.map_or(String::new(), |m| {
        format!(
            "(@custom \"sendrook-plugin\" \"{}\")",
            wat_str(m.to_string().as_bytes())
        )
    });
    wat::parse_str(format!("(module {section} {fields})")).unwrap()
}

const ALLOC: &str = r#"(func (export "sr_alloc") (param i32) (result i32) i32.const 1024)"#;
const AUTH: &str = r#"(func (export "sr_auth") (param i32 i32) (result i64) i64.const 0)"#;
const MEMORY: &str = r#"(memory (export "memory") 1)"#;

// ---------------------------------------------------------------- AC-04

#[test]
fn ac04_a_full_cognito_manifest_parses() {
    let m = parse(&cognito()).unwrap();
    assert_eq!(m.id, "cognito-auth");
    assert_eq!(m.abi, 1);
    assert!(m.provides.auth[0].fields[1].secret);
    assert_eq!(m.provides.auth[0].auth_type, "cognito");
    let network = m.permissions.network.as_ref().unwrap();
    assert_eq!(network.hosts.len(), 2);
    assert_eq!(m.permissions.variables.as_ref().unwrap().prefix, "cognito");
    assert_eq!(
        m.permissions.secrets.as_ref().unwrap().reason.as_deref(),
        Some("Not needed for sign-in with client credentials")
    );
}

#[test]
fn ac04_b_invalid_fields_name_their_reason() {
    for id in [json!("Bad_ID"), json!(""), json!("a".repeat(65))] {
        assert_eq!(reason(&edited(|v| v["id"] = id.clone())), "id", "{id}");
    }
    assert_eq!(
        reason(&edited(|v| v["schema"] = json!("sendrook.plugin/2"))),
        "schema"
    );
    assert_eq!(reason(&edited(|v| v["name"] = json!("   "))), "name");
    for host in ["*", "*.com", "a.*"] {
        let v = edited(|v| v["permissions"]["network"]["hosts"] = json!([host]));
        assert_eq!(reason(&v), "permissions.network.hosts[0]", "{host}");
    }
    for prefix in ["Demo", "1a", "process"] {
        let v = edited(|v| v["permissions"]["variables"]["prefix"] = json!(prefix));
        assert_eq!(reason(&v), "permissions.variables.prefix", "{prefix}");
    }
    for name in ["name", "Faker.name"] {
        let v = edited(|v| v["provides"]["functions"] = json!([name]));
        assert_eq!(reason(&v), "provides.functions[0]", "{name}");
    }
    let v = edited(|v| v["provides"]["auth"][0]["type"] = json!(""));
    assert_eq!(reason(&v), "provides.auth[0].type");

    let mut theme = json!({"schema": "sendrook.theme/1", "name": "Big", "pad": ""});
    let len = theme.to_string().len();
    theme["pad"] = json!("a".repeat(65_537 - len));
    assert_eq!(theme.to_string().len(), 65_537);
    let v = edited(|v| v["provides"]["themes"] = json!([theme]));
    assert_eq!(reason(&v), "provides.themes[0]");

    let v = edited(|v| {
        v.as_object_mut().unwrap().remove("id");
    });
    assert_eq!(reason(&v), "json", "missing id");
    assert_eq!(reason(&edited(|v| v["abi"] = json!("1"))), "json");

    let (_, a) = err_of(parse_manifest(b"{", "cg/plugin.json"));
    assert_eq!(a["file"], "cg/plugin.json", "file is the parameter");
}

#[test]
fn ac04_c_abi_json_and_size_limits() {
    let (code, a) = err_of(parse(&edited(|v| v["abi"] = json!(2))));
    assert_eq!(
        (code.as_str(), a),
        ("plugin.abi_unsupported", args(&[("abi", "2")]))
    );

    let (code, a) = err_of(parse_manifest(b"{\"schema\":", "plugin.json"));
    assert_eq!(code, "plugin.manifest_invalid");
    assert_eq!(a["reason"], "json");

    let base = cognito().to_string();
    let padded = |len: usize| format!("{base}{}", " ".repeat(len - base.len()));
    let (code, a) = err_of(parse_manifest(padded(262_145).as_bytes(), "plugin.json"));
    assert_eq!(code, "plugin.too_large");
    assert_eq!(
        a,
        args(&[
            ("file", "plugin.json"),
            ("bytes", "262145"),
            ("max", "262144")
        ])
    );
    let m = parse_manifest(padded(262_144).as_bytes(), "plugin.json").unwrap();
    assert_eq!(m.id, "cognito-auth");
}

#[test]
fn ac04_d_boundary_values_are_valid_and_unknown_keys_kept() {
    let hosts = [
        "cognito-idp.*.amazonaws.com",
        "localhost",
        "127.0.0.1",
        "*.amazoncognito.com",
    ];
    let v = edited(|v| v["permissions"]["network"]["hosts"] = json!(hosts));
    assert_eq!(
        parse(&v).unwrap().permissions.network.unwrap().hosts,
        hosts.map(String::from)
    );
    let long = format!("{}-9", "a".repeat(62));
    assert_eq!(long.len(), 64);
    for id in ["a".to_owned(), long] {
        assert_eq!(parse(&edited(|v| v["id"] = json!(id))).unwrap().id, id);
    }
    let v = edited(|v| {
        v["homepage"] = json!("https://example.test");
        v["x-flag"] = json!({"a": [1]});
    });
    let m = parse(&v).unwrap();
    assert_eq!(m.extra["homepage"], json!("https://example.test"));
    assert_eq!(m.extra["x-flag"], json!({"a": [1]}));
}

// ---------------------------------------------------------------- AC-05

#[test]
fn ac05_a_embedded_manifest_first_section_or_none() {
    let bytes = embedded_manifest(&plugin_wasm("auth_const", &[]))
        .unwrap()
        .expect("auth_const has a manifest");
    let got: Value = serde_json::from_slice(&bytes).unwrap();
    let want = json!({
        "schema": "sendrook.plugin/1",
        "abi": 1,
        "id": "auth-const",
        "name": "Const Auth",
        "version": "1.0.0",
        "description": "Adds a constant header.",
        "provides": {"auth": [{"type": "token", "label": "Const Token", "fields": [
            {"key": "user", "label": "User"},
            {"key": "key", "label": "Key", "secret": true}
        ]}]},
        "permissions": {}
    });
    assert_eq!(got, want);

    assert_eq!(embedded_manifest(&module(None, MEMORY)).unwrap(), None);
    let two = wat::parse_str(
        r#"(module (@custom "sendrook-plugin" "first") (@custom "sendrook-plugin" "second"))"#,
    )
    .unwrap();
    assert_eq!(
        embedded_manifest(&two).unwrap().as_deref(),
        Some(&b"first"[..])
    );
}

fn fixture_manifest(name: &str) -> PluginManifest {
    serde_json::from_value(manifest_of(name, &[("__URL__", "http://127.0.0.1:9/")])).unwrap()
}

#[test]
fn ac05_b_fixture_modules_validate_with_their_manifests() {
    for name in ["auth_const", "fn_const", "import_const", "theme_only"] {
        let wasm = plugin_wasm(name, &[]);
        validate_module(&wasm, &fixture_manifest(name))
            .unwrap_or_else(|e| panic!("{name}: {} {:?}", e.code(), e.args()));
    }
}

#[test]
fn ac05_c_unknown_imports_are_refused() {
    let (code, a) = err_of(validate_module(
        &plugin_wasm("wasi", &[]),
        &fixture_manifest("wasi"),
    ));
    assert_eq!(code, "plugin.import_unknown");
    assert_eq!(a, args(&[("import", "wasi_snapshot_preview1.fd_write")]));

    let manifest = manifest_of("auth_const", &[]);
    let wasm = module(
        Some(&manifest),
        &format!(r#"(import "sendrook" "log" (func (param i64))) {MEMORY} {ALLOC} {AUTH}"#),
    );
    let (code, a) = err_of(validate_module(&wasm, &fixture_manifest("auth_const")));
    assert_eq!(code, "plugin.import_unknown");
    assert_eq!(a, args(&[("import", "sendrook.log")]));
}

#[test]
fn ac05_d_missing_exports_are_named_in_order() {
    let (code, a) = err_of(validate_module(
        &plugin_wasm("no_export", &[]),
        &fixture_manifest("no_export"),
    ));
    assert_eq!(
        (code.as_str(), a),
        ("plugin.export_missing", args(&[("export", "sr_auth")]))
    );

    let mut with_functions = fixture_manifest("auth_const");
    with_functions.provides.functions = vec!["faker.name".into()];
    let (code, a) = err_of(validate_module(
        &plugin_wasm("auth_const", &[]),
        &with_functions,
    ));
    assert_eq!(
        (code.as_str(), a),
        ("plugin.export_missing", args(&[("export", "sr_function")]))
    );

    let manifest = manifest_of("auth_const", &[]);
    let no_alloc = module(Some(&manifest), &format!("{MEMORY} {AUTH}"));
    let (code, a) = err_of(validate_module(&no_alloc, &fixture_manifest("auth_const")));
    assert_eq!(
        (code.as_str(), a),
        ("plugin.export_missing", args(&[("export", "sr_alloc")]))
    );
}

#[test]
fn ac05_e_bytes_that_are_not_wasm_are_an_invalid_module() {
    let (code, a) = err_of(validate_module(b"nope", &fixture_manifest("auth_const")));
    assert_eq!(code, "plugin.invalid_module");
    assert!(!a["reason"].is_empty(), "{a:?}");
    let (code, _) = err_of(embedded_manifest(b"nope"));
    assert_eq!(code, "plugin.invalid_module");
}

// ---------------------------------------------------------------- AC-16

fn globs(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_owned()).collect()
}

fn check(list: &[&str], cases: &[(&str, bool)]) {
    let g = globs(list);
    for (url, want) in cases {
        assert_eq!(host_allowed(&g, url), *want, "{list:?} {url}");
    }
}

#[test]
fn ac16_a_wildcard_label_glob() {
    check(
        &["*.amazoncognito.com"],
        &[
            ("https://a.amazoncognito.com/x", true),
            ("https://a.b.amazoncognito.com", true),
            ("https://amazoncognito.com", false),
            ("https://A.AmazonCognito.COM:8443/", true),
            ("https://xamazoncognito.com", false),
        ],
    );
}

#[test]
fn ac16_b_inner_wildcard_glob() {
    check(
        &["cognito-idp.*.amazonaws.com"],
        &[
            ("https://cognito-idp.eu-west-1.amazonaws.com", true),
            ("https://cognito-idp.amazonaws.com", false),
            ("https://x.cognito-idp.eu.amazonaws.com", false),
        ],
    );
}

#[test]
fn ac16_c_ip_and_localhost_globs() {
    check(
        &["127.0.0.1"],
        &[("http://127.0.0.1:9/", true), ("http://127.0.0.2/", false)],
    );
    check(&["localhost"], &[("http://localhost:1/", true)]);
}

#[test]
fn ac16_d_other_schemes_and_invalid_globs() {
    let every = ["*.amazoncognito.com", "127.0.0.1", "localhost"];
    for url in [
        "ftp://a.amazoncognito.com",
        "file:///etc/passwd",
        "not a url",
    ] {
        for glob in every {
            assert!(!host_allowed(&globs(&[glob]), url), "{glob} {url}");
        }
        assert!(!host_allowed(&globs(&every), url), "{url}");
    }
    assert!(!host_allowed(&[], "https://a.amazoncognito.com/"));
    for glob in ["*", "*.com", "a.*"] {
        assert!(!glob_valid(glob), "{glob}");
    }
    assert!(glob_valid("*.x.com"));
}

#[test]
fn ac16_e_url_parsing_edge_cases() {
    check(
        &["*.amazoncognito.com"],
        &[("http://user@a.amazoncognito.com/", true)],
    );
    check(
        &["127.0.0.1"],
        &[
            ("http://127.0.0.1\\@evil.test/", true),
            ("http://evil.test\\@127.0.0.1/", false),
            ("http://evil.test#@127.0.0.1/", false),
            ("http://127.0.0.1.evil.test/", false),
        ],
    );
    check(&["localhost"], &[("http://localhost./", false)]);
}
