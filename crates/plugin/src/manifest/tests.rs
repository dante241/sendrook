use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::{MANIFEST_LIMIT, PluginError, THEME_LIMIT, parse_manifest};

const FILE: &str = "cognito-auth.wasm";

/// The Cognito manifest of the Extensions screen, valid.
fn cognito() -> Value {
    json!({
        "schema": "sendrook.plugin/1",
        "abi": 1,
        "id": "cognito-auth",
        "name": "Cognito Auth",
        "version": "1.2.0",
        "description": "Adds an auth type that signs in to Amazon Cognito user pools and refreshes the ID token before each request.",
        "provides": {
            "auth": [{
                "type": "cognito",
                "label": "Amazon Cognito",
                "fields": [
                    {"key": "client_id", "label": "Client ID"},
                    {"key": "client_secret", "label": "Client secret", "secret": true},
                    {"key": "user_pool", "label": "User pool", "placeholder": "eu-west-1_AbC123"}
                ]
            }]
        },
        "permissions": {
            "network": {"hosts": ["*.amazoncognito.com", "cognito-idp.*.amazonaws.com"]},
            "variables": {"prefix": "cognito"},
            "secrets": {"reason": "Not needed for sign-in with client credentials"}
        }
    })
}

/// `cognito()` with the value at JSON pointer `path` replaced by `value`.
fn with(path: &str, value: Value) -> Value {
    let mut manifest = cognito();
    *manifest.pointer_mut(path).unwrap() = value;
    manifest
}

/// An error as its stable code and arguments.
type Failure = (&'static str, BTreeMap<String, String>);

fn failure(err: PluginError) -> Failure {
    (err.code(), err.args())
}

fn args(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

fn parse(manifest: &Value) -> Result<sendrook_model::PluginManifest, Failure> {
    parse_manifest(&serde_json::to_vec(manifest).unwrap(), FILE).map_err(failure)
}

fn invalid(reason: &str) -> Failure {
    (
        "plugin.manifest_invalid",
        args(&[("file", FILE), ("reason", reason)]),
    )
}

fn abi_unsupported(abi: &str) -> Failure {
    ("plugin.abi_unsupported", args(&[("abi", abi)]))
}

/// An inline theme whose compact serialisation is exactly `len` bytes.
fn theme_of_len(len: usize) -> Value {
    let base = json!({"schema": "sendrook.theme/1", "name": "Big", "pad": ""});
    let pad = len - serde_json::to_vec(&base).unwrap().len();
    let theme = json!({"schema": "sendrook.theme/1", "name": "Big", "pad": "x".repeat(pad)});
    assert_eq!(serde_json::to_vec(&theme).unwrap().len(), len);
    theme
}

/// `manifest` serialised and padded with trailing spaces to exactly `len` bytes.
fn padded(manifest: &Value, len: usize) -> Vec<u8> {
    let mut bytes = serde_json::to_vec(manifest).unwrap();
    bytes.resize(len, b' ');
    bytes
}

// ---- AC-04.a: a full manifest reads into the model ----

#[test]
fn ac04_a_the_cognito_manifest_reads_with_every_field() {
    let manifest = parse(&cognito()).unwrap();
    assert_eq!(manifest.schema, "sendrook.plugin/1");
    assert_eq!(manifest.abi, 1);
    assert_eq!(manifest.id, "cognito-auth");
    assert_eq!(manifest.name, "Cognito Auth");
    assert_eq!(manifest.version, "1.2.0");
    let auth = &manifest.provides.auth[0];
    assert_eq!(auth.auth_type, "cognito");
    assert_eq!(auth.label, "Amazon Cognito");
    assert_eq!(auth.fields.len(), 3);
    assert!(!auth.fields[0].secret);
    assert!(auth.fields[1].secret);
    assert_eq!(
        auth.fields[2].placeholder.as_deref(),
        Some("eu-west-1_AbC123")
    );
    let network = manifest.permissions.network.as_ref().unwrap();
    assert_eq!(
        network.hosts,
        ["*.amazoncognito.com", "cognito-idp.*.amazonaws.com"]
    );
    assert_eq!(
        manifest.permissions.variables.as_ref().unwrap().prefix,
        "cognito"
    );
    assert_eq!(
        manifest
            .permissions
            .secrets
            .as_ref()
            .unwrap()
            .reason
            .as_deref(),
        Some("Not needed for sign-in with client credentials")
    );
}

// ---- AC-04.b: a bad field names its path ----

#[test]
fn ac04_b_a_bad_id_is_reason_id() {
    for id in ["Bad_ID", "", &"a".repeat(65), "-a", "a b"] {
        assert_eq!(
            parse(&with("/id", json!(id))).unwrap_err(),
            invalid("id"),
            "id {id:?}"
        );
    }
}

#[test]
fn ac04_b_another_schema_is_reason_schema() {
    let manifest = with("/schema", json!("sendrook.plugin/2"));
    assert_eq!(parse(&manifest).unwrap_err(), invalid("schema"));
}

#[test]
fn ac04_b_a_blank_name_is_reason_name() {
    for name in ["", "   "] {
        assert_eq!(
            parse(&with("/name", json!(name))).unwrap_err(),
            invalid("name"),
            "name {name:?}"
        );
    }
}

#[test]
fn ac04_b_a_too_wide_host_glob_is_reason_its_index() {
    for host in ["*", "*.com", "a.*"] {
        assert_eq!(
            parse(&with("/permissions/network/hosts/0", json!(host))).unwrap_err(),
            invalid("permissions.network.hosts[0]"),
            "host {host:?}"
        );
    }
    let second = with("/permissions/network/hosts/1", json!("*.com"));
    assert_eq!(
        parse(&second).unwrap_err(),
        invalid("permissions.network.hosts[1]")
    );
}

#[test]
fn ac04_b_a_bad_or_reserved_prefix_is_reason_prefix() {
    for prefix in ["Demo", "1a", "", "process"] {
        assert_eq!(
            parse(&with("/permissions/variables/prefix", json!(prefix))).unwrap_err(),
            invalid("permissions.variables.prefix"),
            "prefix {prefix:?}"
        );
    }
}

#[test]
fn ac04_b_a_function_without_a_lowercase_namespace_is_reason_its_index() {
    for name in ["name", "Faker.name"] {
        let manifest = with("/provides", json!({"functions": [name]}));
        assert_eq!(
            parse(&manifest).unwrap_err(),
            invalid("provides.functions[0]"),
            "function {name:?}"
        );
    }
    let manifest = with("/provides", json!({"functions": ["faker.name", "email"]}));
    assert_eq!(
        parse(&manifest).unwrap_err(),
        invalid("provides.functions[1]")
    );
}

#[test]
fn ac04_b_an_empty_auth_type_is_reason_its_index() {
    let manifest = with("/provides/auth/0/type", json!(""));
    assert_eq!(
        parse(&manifest).unwrap_err(),
        invalid("provides.auth[0].type")
    );
}

#[test]
fn ac04_b_an_inline_theme_over_the_limit_is_reason_its_index() {
    let limit = usize::try_from(THEME_LIMIT).unwrap();
    let manifest = with("/provides", json!({"themes": [theme_of_len(limit + 1)]}));
    assert_eq!(parse(&manifest).unwrap_err(), invalid("provides.themes[0]"));
    let manifest = with(
        "/provides",
        json!({"themes": [theme_of_len(10_000), theme_of_len(limit + 1)]}),
    );
    assert_eq!(parse(&manifest).unwrap_err(), invalid("provides.themes[1]"));
}

#[test]
fn ac04_b_a_missing_key_or_wrong_type_is_reason_json() {
    let mut missing = cognito();
    missing.as_object_mut().unwrap().remove("id");
    assert_eq!(parse(&missing).unwrap_err(), invalid("json"));
    assert_eq!(
        parse(&with("/abi", json!("1"))).unwrap_err(),
        invalid("json")
    );
}

#[test]
fn ac04_b_the_error_carries_the_given_file() {
    let bytes = serde_json::to_vec(&with("/id", json!("Bad_ID"))).unwrap();
    assert_eq!(
        failure(parse_manifest(&bytes, "plugin.json").unwrap_err()),
        (
            "plugin.manifest_invalid",
            args(&[("file", "plugin.json"), ("reason", "id")])
        )
    );
}

#[test]
fn ac04_b_checks_run_in_order_and_the_first_failure_wins() {
    let mut manifest = cognito();
    manifest["schema"] = json!("sendrook.plugin/2");
    manifest["abi"] = json!(2);
    manifest["id"] = json!("Bad_ID");
    manifest["name"] = json!("");
    manifest["permissions"]["network"]["hosts"][0] = json!("*");
    manifest["permissions"]["variables"]["prefix"] = json!("Demo");
    manifest["provides"]["functions"] = json!(["name"]);
    manifest["provides"]["auth"][0]["type"] = json!("");
    let limit = usize::try_from(THEME_LIMIT).unwrap();
    manifest["provides"]["themes"] = json!([theme_of_len(limit + 1)]);

    let order = [
        "schema",
        "abi",
        "id",
        "name",
        "permissions.network.hosts[0]",
        "permissions.variables.prefix",
        "provides.functions[0]",
        "provides.auth[0].type",
        "provides.themes[0]",
    ];
    for (i, check) in order.iter().enumerate() {
        let err = parse(&manifest).unwrap_err();
        if *check == "abi" {
            assert_eq!(err, abi_unsupported("2"), "step {i}");
        } else {
            assert_eq!(err, invalid(check), "step {i}");
        }
        // Repair the failing field so the next check is reached.
        match *check {
            "schema" => manifest["schema"] = json!("sendrook.plugin/1"),
            "abi" => manifest["abi"] = json!(1),
            "id" => manifest["id"] = json!("cognito-auth"),
            "name" => manifest["name"] = json!("Cognito Auth"),
            "permissions.network.hosts[0]" => {
                manifest["permissions"]["network"]["hosts"][0] = json!("*.amazoncognito.com");
            }
            "permissions.variables.prefix" => {
                manifest["permissions"]["variables"]["prefix"] = json!("cognito");
            }
            "provides.functions[0]" => manifest["provides"]["functions"] = json!(["faker.name"]),
            "provides.auth[0].type" => manifest["provides"]["auth"][0]["type"] = json!("cognito"),
            _ => manifest["provides"]["themes"] = json!([theme_of_len(100)]),
        }
    }
    assert!(parse(&manifest).is_ok());
}

// ---- AC-04.c: abi, syntax and size ----

#[test]
fn ac04_c_abi_2_is_abi_unsupported() {
    assert_eq!(
        parse(&with("/abi", json!(2))).unwrap_err(),
        abi_unsupported("2")
    );
}

#[test]
fn ac04_c_broken_json_is_reason_json() {
    let inputs: [&[u8]; 4] = [b"{\"schema\":", b"", b"[]", b"\xff\xfe{}"];
    for bytes in inputs {
        let err = failure(parse_manifest(bytes, FILE).unwrap_err());
        assert_eq!(err, invalid("json"), "bytes {bytes:?}");
    }
}

#[test]
fn ac04_c_one_byte_over_the_limit_is_too_large() {
    let limit = usize::try_from(MANIFEST_LIMIT).unwrap();
    let err = parse_manifest(&padded(&cognito(), limit + 1), FILE).unwrap_err();
    assert_eq!(
        failure(err),
        (
            "plugin.too_large",
            args(&[("file", FILE), ("bytes", "262145"), ("max", "262144")])
        )
    );
}

#[test]
fn ac04_c_size_is_checked_before_the_json() {
    let limit = usize::try_from(MANIFEST_LIMIT).unwrap();
    let junk = vec![b'{'; limit + 1];
    let err = parse_manifest(&junk, FILE).unwrap_err();
    assert_eq!(err.code(), "plugin.too_large");
}

#[test]
fn ac04_c_exactly_the_limit_is_accepted() {
    let limit = usize::try_from(MANIFEST_LIMIT).unwrap();
    let manifest = parse_manifest(&padded(&cognito(), limit), FILE).unwrap();
    assert_eq!(manifest.id, "cognito-auth");
}

// ---- AC-04.d: valid boundaries ----

#[test]
fn ac04_d_boundary_host_globs_are_valid() {
    let manifest = with(
        "/permissions/network/hosts",
        json!([
            "cognito-idp.*.amazonaws.com",
            "localhost",
            "127.0.0.1",
            "*.amazoncognito.com"
        ]),
    );
    assert_eq!(
        parse(&manifest)
            .unwrap()
            .permissions
            .network
            .unwrap()
            .hosts
            .len(),
        4
    );
}

#[test]
fn ac04_d_ids_of_one_and_64_characters_are_valid() {
    let long = format!("a{}", "b0-".repeat(21));
    assert_eq!(long.len(), 64);
    for id in ["a", "0", long.as_str()] {
        assert_eq!(parse(&with("/id", json!(id))).unwrap().id, id);
    }
}

#[test]
fn ac04_d_a_theme_of_exactly_the_limit_is_valid() {
    let limit = usize::try_from(THEME_LIMIT).unwrap();
    let manifest = with("/provides", json!({"themes": [theme_of_len(limit)]}));
    assert_eq!(parse(&manifest).unwrap().provides.themes.len(), 1);
}

#[test]
fn ac04_d_valid_prefixes_and_functions_pass() {
    let manifest = with("/permissions/variables/prefix", json!("a_1"));
    assert!(parse(&manifest).is_ok());
    let manifest = with(
        "/provides",
        json!({"functions": ["faker.name", "my_ns.Email2", "x.Y_z"]}),
    );
    assert!(parse(&manifest).is_ok());
}

#[test]
fn ac04_d_unknown_top_level_keys_are_kept_in_extra() {
    let mut manifest = cognito();
    manifest["x-future"] = json!({"a": [1, 2]});
    manifest["homepage"] = json!("https://example.test");
    let parsed = parse(&manifest).unwrap();
    assert_eq!(parsed.extra["x-future"], json!({"a": [1, 2]}));
    assert_eq!(parsed.extra["homepage"], json!("https://example.test"));
}

// ---- AR-71: no panic on any input ----

#[test]
fn ac04_ar71_arbitrary_bytes_never_panic() {
    let mut inputs: Vec<Vec<u8>> = vec![
        b"null".to_vec(),
        b"\"text\"".to_vec(),
        b"{\"schema\":null}".to_vec(),
        vec![0u8; 64],
        vec![b'['; 10_000],
    ];
    inputs.extend((0u8..=255).map(|b| vec![b; 3]));
    for bytes in inputs {
        assert!(parse_manifest(&bytes, FILE).is_err());
    }
}
