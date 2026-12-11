//! AC-11: rules shared by every export format: serde ids, masking of literal credentials
//! from request, folder and collection, folder export folding its ancestors, dropped
//! fields naming the format, writing to a file.

use std::fs;

use sendrook_model::{ExportFormat, Item};
use serde_json::{Value, json};

use crate::common::*;

const SECRETS: [&str; 4] = ["live-abc123", "hunter2", "s3cr3t", TOKEN_VALUE];

fn har_header<'a>(entry: &'a Value, name: &str) -> Option<&'a str> {
    entry["request"]["headers"]
        .as_array()
        .expect("headers")
        .iter()
        .find(|h| {
            h["name"]
                .as_str()
                .is_some_and(|n| n.eq_ignore_ascii_case(name))
        })
        .and_then(|h| h["value"].as_str())
}

#[test]
fn ac11_a_export_format_serde_ids() {
    let name = |f: ExportFormat| serde_json::to_string(&f).unwrap();
    assert_eq!(name(ExportFormat::Postman), r#""postman""#);
    assert_eq!(name(ExportFormat::Har), r#""har""#);
    assert_eq!(name(ExportFormat::Openapi3), r#""openapi3""#);
    let back: ExportFormat = serde_json::from_str(r#""openapi3""#).unwrap();
    assert_eq!(back, ExportFormat::Openapi3);
}

#[tokio::test]
async fn ac11_b_no_secret_value_in_har_or_openapi_each_mask_located() {
    let fx = cv().await;
    for format in [ExportFormat::Har, ExportFormat::Openapi3] {
        let out = export(&fx, "CV API", format).await;
        for secret in SECRETS {
            assert!(!out.text.contains(secret), "{format:?} leaks {secret}");
        }
        let locations = masked_locations(&out.warnings);
        assert!(!locations.is_empty(), "{format:?}: {:?}", out.warnings);
        assert!(
            locations.iter().all(|l| !l.is_empty()),
            "{format:?}: {locations:?}"
        );
    }
}

#[tokio::test]
async fn ac11_c_folder_export_folds_collection_headers_auth_and_variables() {
    let fx = cv().await;
    let har = json(&export(&fx, "Auth", ExportFormat::Har).await.text);
    let entries = har["log"]["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 3);
    for e in entries {
        assert_eq!(har_header(e, "X-Api-Key"), Some("***"), "{e}");
    }
    let upload = entries
        .iter()
        .find(|e| e["request"]["url"] == "{{baseUrl}}/upload")
        .expect("Upload entry");
    assert_eq!(
        har_header(upload, "Authorization"),
        Some("Bearer {{token}}")
    );

    let spec = yaml_text(&export(&fx, "Auth", ExportFormat::Openapi3).await.text);
    assert_eq!(
        spec["servers"][0]["variables"]["baseUrl"]["default"],
        "http://127.0.0.1:3000"
    );

    let postman = json(&export(&fx, "Auth", ExportFormat::Postman).await.text);
    assert_eq!(postman["info"]["name"], "Auth");
}

#[tokio::test]
async fn ac11_d_dropped_field_names_the_export_format() {
    let (mut cv, example) = cv_api();
    if let Item::Folder(users) = &mut cv.items[0]
        && let Item::Request(list) = &mut users.items[0]
    {
        list.extra.insert(
            "scripts".into(),
            json!([{"listen": "test", "script": {"exec": ["pm.test('ok')"]}}]),
        );
    }
    let fx = open_with(vec![cv], Some(example)).await;
    for (format, id) in [
        (ExportFormat::Har, "har"),
        (ExportFormat::Postman, "postman"),
    ] {
        let out = export(&fx, "CV API", format).await;
        let dropped = with_code(&out.warnings, "export.field_dropped");
        assert!(!dropped.is_empty(), "{format:?}: {:?}", out.warnings);
        for w in dropped {
            assert_eq!(w.args.get("format").map(String::as_str), Some(id), "{w:?}");
            assert!(w.args.contains_key("location"), "{w:?}");
        }
    }
}

#[tokio::test]
async fn ac11_f_export_to_file_and_write_error() {
    let fx = cv().await;
    let id = id_of(&fx, "CV API").await;
    let out = tempfile::tempdir().unwrap();
    let path = out.path().join("cv.har");
    let saved = fx
        .engine
        .export_items_to(id, ExportFormat::Har, path.clone())
        .await
        .unwrap();
    assert!(saved.bytes > 0);
    assert_eq!(saved.bytes, fs::metadata(&path).unwrap().len());
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        export(&fx, "CV API", ExportFormat::Har).await.text
    );
    assert!(!saved.warnings.is_empty());

    let blocker = out.path().join("blocker");
    fs::write(&blocker, "file").unwrap();
    let r = fx
        .engine
        .export_items_to(id, ExportFormat::Har, blocker.join("x.har"))
        .await;
    assert_eq!(err_code(r), "export.write");
}
