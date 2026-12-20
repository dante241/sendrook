//! AC-05: `detect(bytes, file_name)` for Bruno, HAR and Swagger 2.0, the M4 formats
//! unchanged, and the serde names of the new `ImportFormat` variants.

use sendrook_import::{ImportFormat, detect};

use crate::helpers::{err_of, fixture, shared_fixture};
use crate::m4c::drop::{COLLECTION_BRU, LOGIN_BRU};

fn detected(bytes: &[u8], name: &str) -> ImportFormat {
    detect(bytes, name).unwrap_or_else(|e| panic!("{name}: {e:?}"))
}

fn read(path: std::path::PathBuf) -> Vec<u8> {
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

#[test]
fn ac05_a_bru_detected_by_name_or_leading_meta_block_before_yaml() {
    assert_eq!(
        detected(LOGIN_BRU.as_bytes(), "login.bru"),
        ImportFormat::Bruno
    );
    assert_eq!(detected(LOGIN_BRU.as_bytes(), ""), ImportFormat::Bruno);
    assert_eq!(
        detected(COLLECTION_BRU.as_bytes(), "COLLECTION.BRU"),
        ImportFormat::Bruno
    );
    let indented = format!("\n\n   meta   {{\n{}", &LOGIN_BRU["meta {\n".len()..]);
    assert_eq!(detected(indented.as_bytes(), "x.txt"), ImportFormat::Bruno);
}

#[test]
fn ac05_b_har_needs_entries_array_and_version() {
    assert_eq!(
        detected(&read(shared_fixture("detect/har.json")), "x.txt"),
        ImportFormat::Har
    );
    assert_eq!(
        detected(br#"{"log":{"version":"1.2","entries":[]}}"#, ""),
        ImportFormat::Har
    );
    assert_eq!(
        detected(b"log:\n  version: '1.2'\n  entries: []\n", "x.yaml"),
        ImportFormat::Har
    );
}

#[test]
fn ac05_c_swagger_2_json_and_yaml() {
    assert_eq!(
        detected(&read(shared_fixture("detect/swagger_2.json")), "x.txt"),
        ImportFormat::Swagger2
    );
    assert_eq!(
        detected(
            b"swagger: \"2.0\"\ninfo:\n  title: T\n  version: '1'\npaths: {}\n",
            ""
        ),
        ImportFormat::Swagger2
    );
}

#[test]
fn ac05_d_old_swagger_unsupported_har_without_version_unknown() {
    let (code, _) = err_of(detect(br#"{"swagger":"1.2"}"#, ""));
    assert_eq!(code, "import.unsupported_version");
    let (code, _) = err_of(detect(br#"{"log":{"entries":[]}}"#, ""));
    assert_eq!(code, "import.unknown_format");
}

#[test]
fn ac05_e_m4_formats_still_detected() {
    let cases = [
        (
            "shop.postman_collection.json",
            ImportFormat::PostmanCollection,
        ),
        (
            "dev.postman_environment.json",
            ImportFormat::PostmanEnvironment,
        ),
        (
            "workspace.postman_globals.json",
            ImportFormat::PostmanGlobals,
        ),
        ("shop.insomnia4.json", ImportFormat::Insomnia4),
        ("shop.insomnia5.yaml", ImportFormat::Insomnia5),
        ("petstore31.yaml", ImportFormat::OpenApi3),
    ];
    for (name, want) in cases {
        assert_eq!(detected(&fixture(name), name), want, "{name}");
    }
    assert_eq!(
        detected(b"curl https://x.test/a -H 'a: b'", ""),
        ImportFormat::Curl
    );
    let (code, _) = err_of(detect(b"", "x.json"));
    assert_eq!(code, "import.empty");
}

#[test]
fn ac05_f_serde_names_of_new_variants_old_ones_unchanged() {
    let name = |f: ImportFormat| serde_json::to_string(&f).unwrap();
    assert_eq!(name(ImportFormat::Bruno), r#""bruno""#);
    assert_eq!(name(ImportFormat::Har), r#""har""#);
    assert_eq!(name(ImportFormat::Swagger2), r#""swagger2""#);
    assert_eq!(name(ImportFormat::OpenApi3), r#""open_api3""#);
    assert_eq!(
        name(ImportFormat::PostmanCollection),
        r#""postman_collection""#
    );
}
