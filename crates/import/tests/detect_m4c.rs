//! Detecting Bruno, HAR and Swagger 2.0 input next to the M4 formats, the `.bru`
//! syntax error code, the serde names of the new formats, and import purity.

use std::path::Path;

use sendrook_import::{ImportError, ImportFormat, detect};
use sendrook_model::ExportFormat;

/// A single Bruno request file as the Bruno app writes it.
const LOGIN_BRU: &str = "meta {
  name: Login
  type: http
  seq: 1
}

post {
  url: {{baseUrl}}/auth/login
  body: json
  auth: none
}

body:json {
  {
    \"user\": \"alice\"
  }
}
";

fn fixture(rel: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(rel);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

fn detected(bytes: &[u8], file_name: &str) -> ImportFormat {
    detect(bytes, file_name)
        .unwrap_or_else(|e| panic!("{file_name:?}: {} {:?}", e.code(), e.args()))
}

fn detect_code(bytes: &[u8], file_name: &str) -> &'static str {
    match detect(bytes, file_name) {
        Ok(format) => panic!("expected an error, detected {format:?}"),
        Err(e) => e.code(),
    }
}

// ---------------------------------------------------------------- Bruno

#[test]
fn bru_file_name_is_bruno_in_any_case() {
    assert_eq!(
        detected(LOGIN_BRU.as_bytes(), "login.bru"),
        ImportFormat::Bruno
    );
    assert_eq!(
        detected(LOGIN_BRU.as_bytes(), "LOGIN.BRU"),
        ImportFormat::Bruno
    );
}

#[test]
fn bru_without_name_is_bruno_by_meta_block() {
    assert_eq!(detected(LOGIN_BRU.as_bytes(), ""), ImportFormat::Bruno);
    let spaced = format!("\n  \n   meta   {{\n{}", &LOGIN_BRU["meta {\n".len()..]);
    assert_eq!(detected(spaced.as_bytes(), "x.txt"), ImportFormat::Bruno);
}

#[test]
fn bru_text_is_not_read_as_yaml() {
    let result = detect(LOGIN_BRU.as_bytes(), "");
    assert!(
        !matches!(result, Err(ImportError::Yaml { .. })),
        "{result:?}"
    );
}

// ---------------------------------------------------------------- HAR

#[test]
fn har_with_entries_array_and_version_is_har() {
    assert_eq!(
        detected(&fixture("detect/har.json"), "x.txt"),
        ImportFormat::Har
    );
    let minimal = br#"{"log":{"version":"1.2","entries":[]}}"#;
    assert_eq!(detected(minimal, ""), ImportFormat::Har);
}

#[test]
fn har_without_version_is_unknown_format() {
    let bytes = br#"{"log":{"entries":[]}}"#;
    assert_eq!(detect_code(bytes, "capture.har"), "import.unknown_format");
}

// ---------------------------------------------------------------- Swagger 2.0

#[test]
fn swagger_2_json_and_yaml_are_swagger2() {
    assert_eq!(
        detected(&fixture("detect/swagger_2.json"), "x.txt"),
        ImportFormat::Swagger2
    );
    let yaml = b"swagger: \"2.0\"\ninfo:\n  title: t\n  version: \"1\"\npaths: {}\n";
    assert_eq!(detected(yaml, ""), ImportFormat::Swagger2);
}

#[test]
fn swagger_1_2_is_unsupported_version() {
    assert_eq!(
        detect_code(br#"{"swagger":"1.2"}"#, ""),
        "import.unsupported_version"
    );
}

// ---------------------------------------------------------------- M4 formats unchanged

#[test]
fn m4_formats_are_still_detected() {
    for (rel, format) in [
        ("postman/shop_api.json", ImportFormat::PostmanCollection),
        ("postman/shop_api_v20.json", ImportFormat::PostmanCollection),
        ("postman/dev_env.json", ImportFormat::PostmanEnvironment),
        ("postman/globals.json", ImportFormat::PostmanGlobals),
        ("insomnia/shop.v4.json", ImportFormat::Insomnia4),
        ("insomnia/shop.v5.yaml", ImportFormat::Insomnia5),
        ("openapi/petstore.yaml", ImportFormat::OpenApi3),
        ("detect/openapi_3_1.yaml", ImportFormat::OpenApi3),
    ] {
        assert_eq!(detected(&fixture(rel), "x.txt"), format, "{rel}");
    }
    assert_eq!(
        detected(b"curl https://example.com/a", ""),
        ImportFormat::Curl
    );
}

// ---------------------------------------------------------------- `.bru` syntax error

#[test]
fn bru_syntax_error_code_and_args() {
    let e = ImportError::Bru {
        file: "auth/login.bru".into(),
        line: 7,
    };
    assert_eq!(e.code(), "import.bru_syntax");
    assert_eq!(
        e.args().get("file").map(String::as_str),
        Some("auth/login.bru")
    );
    assert_eq!(e.args().get("line").map(String::as_str), Some("7"));
}

// ---------------------------------------------------------------- serde names

#[test]
fn import_format_serde_names() {
    for (format, name) in [
        (ImportFormat::Bruno, "bruno"),
        (ImportFormat::Har, "har"),
        (ImportFormat::Swagger2, "swagger2"),
        (ImportFormat::OpenApi3, "open_api3"),
    ] {
        let json = serde_json::to_value(format).unwrap();
        assert_eq!(json, serde_json::Value::from(name));
        assert_eq!(
            serde_json::from_value::<ImportFormat>(json).unwrap(),
            format
        );
    }
}

#[test]
fn export_format_serde_names() {
    for (format, name) in [
        (ExportFormat::Postman, "postman"),
        (ExportFormat::Har, "har"),
        (ExportFormat::Openapi3, "openapi3"),
    ] {
        let json = serde_json::to_value(format).unwrap();
        assert_eq!(json, serde_json::Value::from(name));
        assert_eq!(
            serde_json::from_value::<ExportFormat>(json).unwrap(),
            format
        );
    }
}

// ---------------------------------------------------------------- purity

/// Names under `[dependencies]` of this crate's manifest.
fn direct_dependencies() -> Vec<String> {
    let manifest =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml")).unwrap();
    manifest
        .lines()
        .skip_while(|l| l.trim() != "[dependencies]")
        .skip(1)
        .take_while(|l| !l.trim_start().starts_with('['))
        .filter_map(|l| {
            l.split_once('=')
                .map(|(k, _)| k.trim().split('.').next().unwrap_or_default().to_owned())
        })
        .filter(|k| !k.is_empty())
        .collect()
}

#[test]
fn import_still_has_exactly_four_direct_dependencies() {
    let mut deps = direct_dependencies();
    deps.sort();
    assert_eq!(deps, ["sendrook-model", "serde", "serde_json", "thiserror"]);
}
