//! Import bytes → format by content (`detect`), then `parse`: stable error codes,
//! never a panic (AC-06).

use std::path::{Path, PathBuf};

use proptest::prelude::*;
use sendrook_import::{ImportError, ImportFormat, Imported, detect, parse};

/// Every file is offered under this name: detection goes by content (AC-06.a).
const NAME: &str = "x.txt";

const FORMATS: [ImportFormat; 7] = [
    ImportFormat::PostmanCollection,
    ImportFormat::PostmanEnvironment,
    ImportFormat::PostmanGlobals,
    ImportFormat::Insomnia4,
    ImportFormat::Insomnia5,
    ImportFormat::OpenApi3,
    ImportFormat::Curl,
];

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn fixture(rel: &str) -> Vec<u8> {
    std::fs::read(fixtures().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

fn detected(rel: &str) -> ImportFormat {
    let bytes = fixture(rel);
    detect(&bytes, NAME).unwrap_or_else(|e| panic!("{rel}: {} {:?}", e.code(), e.args()))
}

/// `detect` then, when it names a format, `parse` in that format.
fn detect_then_parse(bytes: &[u8]) -> Result<Imported, ImportError> {
    let format = detect(bytes, NAME)?;
    parse(format, bytes)
}

fn error_of(bytes: &[u8]) -> ImportError {
    match detect_then_parse(bytes) {
        Ok(_) => panic!("expected an error for {:?}", String::from_utf8_lossy(bytes)),
        Err(e) => e,
    }
}

/// Import inputs under `tests/fixtures` (golden `*.expected.yaml` excluded).
fn input_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            input_files(&path, out);
        } else if !path.to_string_lossy().ends_with(".expected.yaml") {
            out.push(path);
        }
    }
}

/// `detect` and `parse` in every format return (`Ok` or `Err`) for `bytes`.
fn never_panics(bytes: &[u8]) {
    let _ = detect(bytes, NAME);
    for format in FORMATS {
        let _ = parse(format, bytes);
    }
}

// ---------------------------------------------------------------- AC-06.a

#[test]
fn ac_06_a_postman_collection_v21_named_txt() {
    assert_eq!(
        detected("postman/shop_api.json"),
        ImportFormat::PostmanCollection
    );
}

#[test]
fn ac_06_a_postman_collection_v20_named_txt() {
    assert_eq!(
        detected("postman/shop_api_v20.json"),
        ImportFormat::PostmanCollection
    );
}

#[test]
fn ac_06_a_postman_environment_named_txt() {
    assert_eq!(
        detected("postman/dev_env.json"),
        ImportFormat::PostmanEnvironment
    );
}

#[test]
fn ac_06_a_postman_globals_named_txt() {
    assert_eq!(
        detected("postman/globals.json"),
        ImportFormat::PostmanGlobals
    );
}

#[test]
fn ac_06_a_insomnia_v4_named_txt() {
    assert_eq!(detected("insomnia/shop.v4.json"), ImportFormat::Insomnia4);
}

#[test]
fn ac_06_a_insomnia_v5_named_txt() {
    assert_eq!(detected("insomnia/shop.v5.yaml"), ImportFormat::Insomnia5);
}

#[test]
fn ac_06_a_openapi_3_1_named_txt() {
    assert_eq!(detected("detect/openapi_3_1.yaml"), ImportFormat::OpenApi3);
}

#[test]
fn ac_06_a_text_starting_with_curl_named_txt() {
    assert_eq!(detected("chrome_bash.txt"), ImportFormat::Curl);
    assert_eq!(
        detect(b"curl https://x.test", NAME).unwrap(),
        ImportFormat::Curl
    );
}

#[test]
fn ac_06_a_postman_v1_is_unsupported_version() {
    let e = detect(&fixture("postman/v1.json"), NAME).unwrap_err();
    assert_eq!(e.code(), "import.unsupported_version");
}

#[test]
fn ac_06_a_swagger_2_is_unsupported_version() {
    let e = detect(&fixture("detect/swagger_2.json"), NAME).unwrap_err();
    assert_eq!(e.code(), "import.unsupported_version");
}

// ---------------------------------------------------------------- AC-06.b

#[test]
fn ac_06_b_unrecognized_json_is_unknown_format() {
    assert_eq!(error_of(br#"{"a":1}"#).code(), "import.unknown_format");
}

#[test]
fn ac_06_b_har_is_unknown_format() {
    assert_eq!(
        error_of(&fixture("detect/har.json")).code(),
        "import.unknown_format"
    );
}

#[test]
fn ac_06_b_empty_input_is_empty() {
    assert_eq!(error_of(b"").code(), "import.empty");
}

#[test]
fn ac_06_b_whitespace_only_input_is_empty() {
    assert_eq!(error_of(b"  \n\t\r\n ").code(), "import.empty");
}

// ---------------------------------------------------------------- AC-06.c

#[test]
fn ac_06_c_json_broken_on_line_3_reports_line_and_column() {
    let e = error_of(&fixture("detect/broken_line3.json"));
    assert_eq!(e.code(), "import.json");
    let args = e.args();
    assert_eq!(args.get("line").map(String::as_str), Some("3"), "{args:?}");
    let column = args.get("column").unwrap_or_else(|| panic!("{args:?}"));
    assert!(column.parse::<usize>().is_ok(), "{args:?}");
}

#[test]
fn ac_06_c_broken_yaml_reports_line_and_column() {
    let e = error_of(&fixture("detect/broken.yaml"));
    assert_eq!(e.code(), "import.yaml");
    let args = e.args();
    for key in ["line", "column"] {
        let value = args.get(key).unwrap_or_else(|| panic!("{key}: {args:?}"));
        assert!(value.parse::<usize>().is_ok(), "{key}: {args:?}");
    }
}

// ---------------------------------------------------------------- AC-06.d

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn ac_06_d_random_bytes_never_panic(bytes in proptest::collection::vec(any::<u8>(), 0..512)) {
        never_panics(&bytes);
    }
}

#[test]
fn ac_06_d_every_fixture_truncated_at_multiples_of_97_never_panics() {
    let mut files = Vec::new();
    input_files(&fixtures(), &mut files);
    assert!(!files.is_empty());
    for file in files {
        let bytes = std::fs::read(&file).unwrap();
        for end in (0..=bytes.len()).step_by(97) {
            never_panics(&bytes[..end]);
        }
    }
}

// ---------------------------------------------------------------- AC-06.e

#[test]
fn ac_06_e_ten_thousand_nested_brackets_is_json_error() {
    let bytes = vec![b'['; 10_000];
    assert_eq!(error_of(&bytes).code(), "import.json");
}
