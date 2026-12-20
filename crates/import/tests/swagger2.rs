//! Swagger 2.0 documents (`swagger: "2.x"`), converted to OpenAPI 3.

use crate::common;
mod swagger2_support;

use std::collections::BTreeSet;

use sendrook_import::{openapi, swagger2};
use sendrook_model::{AuthPlacement, Body, PartValue, RawLang};
use swagger2_support as s;

#[test]
fn ac_04_a_collection_named_after_title_with_three_requests_under_the_server() {
    let imported = s::swagger("swagger.json");
    assert_eq!(s::only_collection(&imported).name, "Petstore");
    assert_eq!(
        s::base_url(&imported).as_deref(),
        Some("https://api.pets.test/v1")
    );
    let got: BTreeSet<(String, String)> = s::requests(&s::only_collection(&imported).items)
        .into_iter()
        .map(|r| (r.method.clone(), r.url.clone()))
        .collect();
    let want: BTreeSet<(String, String)> = [
        ("GET", "{{baseUrl}}/pet/:petId"),
        ("POST", "{{baseUrl}}/pet"),
        ("POST", "{{baseUrl}}/pet/:petId/uploadImage"),
    ]
    .into_iter()
    .map(|(m, u)| (m.to_owned(), u.to_owned()))
    .collect();
    assert_eq!(got, want);
}

#[test]
fn ac_04_b_body_parameter_ref_to_definition_is_json_body() {
    let imported = s::swagger("swagger.json");
    match &s::by_url(&imported, "{{baseUrl}}/pet").body {
        Body::Raw { lang, text, .. } => {
            assert_eq!(*lang, RawLang::Json);
            let body: serde_json::Value = serde_json::from_str(text).unwrap();
            assert_eq!(body["name"], "Rex", "body {text}");
        }
        other => panic!("expected a JSON body, got {other:?}"),
    }
}

#[test]
fn ac_04_c_form_data_file_is_a_multipart_file_part_with_a_warning() {
    let imported = s::swagger("swagger.json");
    let upload = s::by_url(&imported, "{{baseUrl}}/pet/:petId/uploadImage");
    let Body::Multipart { parts, .. } = &upload.body else {
        panic!("expected a multipart body, got {:?}", upload.body);
    };
    let part = |name: &str| {
        parts
            .iter()
            .find(|p| p.name == name)
            .unwrap_or_else(|| panic!("no part {name} in {parts:?}"))
    };
    assert!(matches!(part("file").value, PartValue::File { .. }));
    assert!(matches!(part("note").value, PartValue::Text { .. }));
    let warned = s::warnings(&imported, "import.swagger_form_file");
    assert_eq!(warned.len(), 1, "{:?}", imported.warnings);
    assert_eq!(
        warned[0].args.get("location").map(String::as_str),
        Some("POST /pet/{petId}/uploadImage")
    );
}

#[test]
fn ac_04_d_api_key_definition_is_header_api_key_auth() {
    let imported = s::swagger("swagger.json");
    let get = s::by_url(&imported, "{{baseUrl}}/pet/:petId");
    match s::effective_auth(&imported, get) {
        sendrook_model::Auth::ApiKey(k) => {
            assert_eq!(k.key, "X-Api-Key");
            assert_eq!(k.add_to, AuthPlacement::Header);
        }
        other => panic!("expected API key auth, got {other:?}"),
    }
}

#[test]
fn ac_04_e_form_data_without_file_is_form_urlencoded() {
    let imported = s::swagger("equivalent.swagger.yaml");
    match &s::by_url(&imported, "{{baseUrl}}/pets/:petId/form").body {
        Body::FormUrlencoded { fields, .. } => {
            let keys: Vec<&str> = fields.iter().map(|f| f.key.as_str()).collect();
            assert_eq!(keys, ["name", "status"]);
        }
        other => panic!("expected a form-urlencoded body, got {other:?}"),
    }
}

#[test]
fn ac_04_f_swagger_equals_the_equivalent_openapi_document() {
    let from_swagger = common::renumber(s::swagger("equivalent.swagger.yaml"));
    let from_openapi = common::renumber(s::openapi_doc("equivalent.openapi.yaml"));
    assert_eq!(
        s::without_warning_locations(from_swagger),
        s::without_warning_locations(from_openapi)
    );
}

#[test]
fn ac_04_g_swagger_1_2_is_unsupported_version() {
    let err = swagger2::parse(&s::versioned("1.2")).unwrap_err();
    assert_eq!(err.code(), "import.unsupported_version");
    let args = err.args();
    assert_eq!(args.get("format").map(String::as_str), Some("swagger"));
    assert_eq!(args.get("version").map(String::as_str), Some("1.2"));
}

#[test]
fn ac_04_h_without_host_the_server_is_as_openapi_without_servers() {
    let swagger = swagger2::parse(s::NO_HOST).unwrap();
    let openapi = openapi::parse(s::NO_SERVERS).unwrap();
    assert_eq!(s::base_url(&swagger), s::base_url(&openapi));
}

#[test]
fn ac_04_i_yaml_document_imports_like_json() {
    assert_eq!(
        common::renumber(s::swagger("swagger.yaml")),
        common::renumber(s::swagger("swagger.json"))
    );
}

/// The golden is the blessed output: the whole `Imported`, warning messages included.
#[test]
fn ac_06_c_petstore_matches_its_golden_file() {
    let imported = common::renumber(s::swagger("petstore.json"));
    common::assert_golden(&s::path("petstore.expected.yaml"), &imported);
}

#[test]
fn ac_06_c_source_file_names_url_and_license() {
    let source = String::from_utf8(s::bytes("SOURCE.txt")).unwrap();
    assert!(source.contains("https://petstore.swagger.io/v2/swagger.json"));
    assert!(source.to_ascii_lowercase().contains("apache"));
}

#[test]
fn openapi_decode_then_from_value_imports_like_parse() {
    let bytes = s::bytes("equivalent.openapi.yaml");
    let doc = openapi::decode(&bytes).unwrap();
    assert_eq!(
        common::renumber(openapi::from_value(&doc).unwrap()),
        common::renumber(openapi::parse(&bytes).unwrap())
    );
}

#[test]
fn ac_06_e_one_changed_byte_in_the_golden_fails_naming_the_file() {
    let dir = std::env::temp_dir().join(format!("swagger2-golden-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let golden = dir.join("petstore.expected.yaml");
    let mut bytes = s::bytes("petstore.expected.yaml");
    let middle = bytes.len() / 2;
    bytes[middle] ^= 0x01;
    std::fs::write(&golden, &bytes).unwrap();
    let imported = common::renumber(s::swagger("petstore.json"));
    let outcome = std::panic::catch_unwind(|| common::assert_golden(&golden, &imported));
    std::fs::remove_dir_all(&dir).unwrap();
    let payload = outcome.expect_err("a changed golden byte must fail");
    let message = payload
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| payload.downcast_ref::<&str>().copied())
        .unwrap_or_default();
    assert!(
        message.contains("petstore.expected.yaml"),
        "message does not name the file: {message}"
    );
}
