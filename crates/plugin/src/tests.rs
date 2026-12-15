//! Fixture plugins (`tests/fixtures/*.wat`): the shared compile helper of the
//! crate's tests, and a check that every fixture compiles with its defaults.

use sendrook_model::{Collection, PluginManifest};
use serde::Deserialize;

use crate::{MANIFEST_SECTION, embedded_manifest, parse_manifest, validate_module, wasm_features};

/// Text of every fixture by name.
const FIXTURES: &[(&str, &str)] = &[
    (
        "auth_const",
        include_str!("../tests/fixtures/auth_const.wat"),
    ),
    ("auth_http", include_str!("../tests/fixtures/auth_http.wat")),
    ("auth_vars", include_str!("../tests/fixtures/auth_vars.wat")),
    ("fn_const", include_str!("../tests/fixtures/fn_const.wat")),
    (
        "import_const",
        include_str!("../tests/fixtures/import_const.wat"),
    ),
    (
        "theme_only",
        include_str!("../tests/fixtures/theme_only.wat"),
    ),
    ("loop", include_str!("../tests/fixtures/loop.wat")),
    ("grow", include_str!("../tests/fixtures/grow.wat")),
    ("wasi", include_str!("../tests/fixtures/wasi.wat")),
    ("bad_ptr", include_str!("../tests/fixtures/bad_ptr.wat")),
    ("bad_json", include_str!("../tests/fixtures/bad_json.wat")),
    ("fail", include_str!("../tests/fixtures/fail.wat")),
    ("trap", include_str!("../tests/fixtures/trap.wat")),
    ("no_export", include_str!("../tests/fixtures/no_export.wat")),
];

/// Placeholder defaults; `__URL__` has none and must be passed.
const DEFAULTS: &[(&str, &str)] = &[
    ("__HOSTS__", r#"["127.0.0.1"]"#),
    ("__COUNT__", "1"),
    ("__SET_KEY__", "demo.token"),
    ("__SET_VALUE__", "t-1"),
    ("__GET_KEY__", "api_secret"),
    ("__PAGES__", "1"),
    (
        "__PARSE__",
        r#"{"collections":[{"id":"01JA0000000000000000000001","name":"Thunder","items":[{"type":"request","id":"01JA0000000000000000000002","name":"Ping","method":"GET","url":"https://example.test/ping"}]}],"environments":[],"warnings":[]}"#,
    ),
];

/// Every placeholder sits inside a WAT string or is a number, so values are
/// escaped as WAT string content.
fn escape(value: &str) -> String {
    value.replace('\\', r"\\").replace('"', r#"\""#)
}

/// The first `__NAME__` placeholder left in `text`.
fn leftover(text: &str) -> Option<&str> {
    let mut rest = text;
    while let Some(start) = rest.find("__") {
        let after = &rest[start + 2..];
        let name_len = after
            .find(|c: char| !(c.is_ascii_uppercase() || c == '_'))
            .unwrap_or(after.len());
        let name = &after[..name_len];
        if let Some(stripped) = name.strip_suffix("__")
            && !stripped.is_empty()
        {
            return Some(&rest[start..start + 2 + name_len]);
        }
        rest = after;
    }
    None
}

/// The module of fixture `name` with `vars` (`("__KEY__", value)`) and then the
/// defaults filled in; panics on an unknown fixture or a placeholder left over.
pub(crate) fn fixture_wasm(name: &str, vars: &[(&str, &str)]) -> Vec<u8> {
    let (_, source) = FIXTURES
        .iter()
        .find(|(n, _)| *n == name)
        .unwrap_or_else(|| panic!("no fixture {name}"));
    let mut text = (*source).to_owned();
    for (key, value) in vars.iter().chain(DEFAULTS) {
        text = text.replace(key, &escape(value));
    }
    if let Some(placeholder) = leftover(&text) {
        panic!("fixture {name}: no value for {placeholder}");
    }
    wat::parse_str(&text).unwrap_or_else(|e| panic!("fixture {name}: {e}"))
}

/// The manifest in the first manifest section of `wasm`, without the crate's checks.
fn manifest_of(wasm: &[u8]) -> PluginManifest {
    serde_json::from_slice(section_of(wasm)).unwrap()
}

/// The bytes of the first manifest section of `wasm`, read with wasmparser directly.
fn section_of(wasm: &[u8]) -> &[u8] {
    for payload in wasmparser::Parser::new(0).parse_all(wasm) {
        if let wasmparser::Payload::CustomSection(section) = payload.unwrap()
            && section.name() == MANIFEST_SECTION
        {
            return section.data();
        }
    }
    panic!("no {MANIFEST_SECTION} section");
}

#[test]
fn every_fixture_compiles_validates_and_carries_its_manifest() {
    let url = [("__URL__", "http://127.0.0.1:9/echo")];
    let expected_ids = [
        ("auth_const", "auth-const"),
        ("auth_http", "auth-http"),
        ("auth_vars", "auth-vars"),
        ("fn_const", "faker"),
        ("import_const", "thunder"),
        ("theme_only", "aurora-themes"),
        ("loop", "loop"),
        ("grow", "grow"),
        ("wasi", "wasi"),
        ("bad_ptr", "bad-ptr"),
        ("bad_json", "bad-json"),
        ("fail", "fail"),
        ("trap", "trap"),
        ("no_export", "no-export"),
    ];
    assert_eq!(expected_ids.len(), FIXTURES.len());
    for (name, id) in expected_ids {
        let wasm = fixture_wasm(name, &url);
        wasmparser::Validator::new_with_features(wasm_features())
            .validate_all(&wasm)
            .unwrap_or_else(|e| panic!("fixture {name}: {e}"));
        assert_eq!(manifest_of(&wasm).id, id, "fixture {name}");
    }
}

/// An expected error: its code and its single argument (name, value).
type Failure = (&'static str, &'static str, &'static str);

#[test]
fn every_fixture_passes_the_install_checks_or_fails_with_its_code() {
    let url = [("__URL__", "http://127.0.0.1:9/echo")];
    // `None` = validates.
    let expected: [(&str, Option<Failure>); 14] = [
        ("auth_const", None),
        ("auth_http", None),
        ("auth_vars", None),
        ("fn_const", None),
        ("import_const", None),
        ("theme_only", None),
        ("loop", None),
        ("grow", None),
        ("bad_ptr", None),
        ("bad_json", None),
        ("fail", None),
        ("trap", None),
        (
            "wasi",
            Some((
                "plugin.import_unknown",
                "import",
                "wasi_snapshot_preview1.fd_write",
            )),
        ),
        (
            "no_export",
            Some(("plugin.export_missing", "export", "sr_auth")),
        ),
    ];
    assert_eq!(expected.len(), FIXTURES.len());
    for (name, failure) in expected {
        let wasm = fixture_wasm(name, &url);
        let bytes = embedded_manifest(&wasm)
            .unwrap_or_else(|e| panic!("fixture {name}: {e}"))
            .unwrap_or_else(|| panic!("fixture {name}: no manifest"));
        assert_eq!(bytes, section_of(&wasm), "fixture {name}");
        let manifest = parse_manifest(&bytes, &format!("{name}.wasm"))
            .unwrap_or_else(|e| panic!("fixture {name}: {e}"));
        let result = validate_module(&wasm, &manifest);
        match failure {
            None => result.unwrap_or_else(|e| panic!("fixture {name}: {e}")),
            Some((code, key, value)) => {
                let err = result.unwrap_err();
                assert_eq!(err.code(), code, "fixture {name}");
                assert_eq!(err.args()[key], value, "fixture {name}");
            }
        }
    }
}

#[test]
fn placeholders_take_the_given_value_before_the_default() {
    let wasm = fixture_wasm(
        "auth_http",
        &[
            ("__URL__", "http://127.0.0.1:9/token"),
            ("__HOSTS__", r#"["localhost"]"#),
        ],
    );
    let network = manifest_of(&wasm).permissions.network.unwrap();
    assert_eq!(network.hosts, ["localhost"]);
    let default = fixture_wasm("auth_http", &[("__URL__", "http://127.0.0.1:9/token")]);
    let network = manifest_of(&default).permissions.network.unwrap();
    assert_eq!(network.hosts, ["127.0.0.1"]);
}

#[test]
#[should_panic(expected = "no value for __URL__")]
fn a_placeholder_without_value_or_default_panics() {
    fixture_wasm("auth_http", &[]);
}

#[test]
fn the_default_parse_output_reads_as_model_collections() {
    #[derive(Deserialize)]
    struct Parsed {
        collections: Vec<Collection>,
    }
    let (_, parse) = DEFAULTS.iter().find(|(k, _)| *k == "__PARSE__").unwrap();
    let parsed: Parsed = serde_json::from_str(parse).unwrap();
    assert_eq!(parsed.collections.len(), 1);
    assert_eq!(parsed.collections[0].name, "Thunder");
}
