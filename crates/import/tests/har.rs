//! HAR 1.2 → one collection: folders by host, a request per entry, an example per
//! response; real Chrome and Firefox exports as goldens.
//!
//! Clause map (test → acceptance clause):
//! - collection_is_named_after_the_file_stem_or_har → AC-03.a
//! - folders_by_host_in_order_seen, non_default_port_is_part_of_the_folder_name → AC-03.b
//! - request_url_params_and_headers → AC-03.c
//! - pseudo_headers_warn_once_per_file_with_total_count → AC-03.d
//! - json_post_data_is_a_raw_json_body, urlencoded_params_are_form_fields,
//!   multipart_file_part_has_no_path_and_warns → AC-03.e
//! - each_response_is_an_example_of_its_request, base64_content_is_decoded,
//!   empty_status_text_leaves_no_trailing_space → AC-03.f
//! - no_entries_is_an_empty_collection, broken_json_and_missing_log → AC-03.g
//! - missing_content_text_gives_an_example_without_body → AC-03.h
//! - chrome_export_matches_golden, firefox_export_matches_golden,
//!   source_names_tool_version_and_license → AC-06.b
//! - one_changed_golden_byte_fails_naming_the_file → AC-06.e

mod common;
mod har_support;

use sendrook_import::{ImportFormat, har, parse, parse_file};
use sendrook_model::{Body, PartValue, RawLang};
use serde_json::json;

use har_support::*;

#[test]
fn collection_is_named_after_the_file_stem_or_har() {
    let bytes = checkout();
    let named = parse_file(ImportFormat::Har, &bytes, "checkout.har").unwrap();
    assert_eq!(only_collection(&named).name, "checkout");
    let pasted = parse(ImportFormat::Har, &bytes).unwrap();
    assert_eq!(only_collection(&pasted).name, "HAR");
}

#[test]
fn folders_by_host_in_order_seen() {
    let imported = har::parse(&checkout(), "checkout").unwrap();
    let c = only_collection(&imported);
    let got: Vec<(&str, usize)> = folders(&c.items)
        .iter()
        .map(|f| (f.name.as_str(), requests(&f.items).len()))
        .collect();
    assert_eq!(got, [("api.shop.test", 2), ("cdn.shop.test", 1)]);
}

#[test]
fn non_default_port_is_part_of_the_folder_name() {
    let bytes = single_get("http://localhost:3000/health", 200, "OK", no_content());
    let imported = har::parse(&bytes, "local").unwrap();
    let names: Vec<&str> = folders(&only_collection(&imported).items)
        .iter()
        .map(|f| f.name.as_str())
        .collect();
    assert_eq!(names, ["localhost:3000"]);
}

#[test]
fn request_url_params_and_headers() {
    let imported = har::parse(&checkout(), "checkout").unwrap();
    let r = request(&imported, "GET /cart");
    assert_eq!(r.method, "GET");
    assert_eq!(r.url, "https://api.shop.test/cart");
    assert_eq!(pairs(&r.params), [("page", "2")]);
    assert!(
        r.headers
            .iter()
            .any(|h| h.key == "Cookie" && h.value == "sid=abc123")
    );
    let all = requests(&only_collection(&imported).items);
    assert!(
        all.iter()
            .flat_map(|r| &r.headers)
            .all(|h| !h.key.starts_with(':'))
    );
}

#[test]
fn pseudo_headers_warn_once_per_file_with_total_count() {
    let imported = har::parse(&checkout(), "checkout").unwrap();
    let warned = codes(&imported, "import.har_pseudo_headers");
    assert_eq!(warned.len(), 1, "{:?}", imported.warnings);
    assert_eq!(warned[0].args.get("count").map(String::as_str), Some("3"));
    assert!(warned[0].args.contains_key("location"));
}

#[test]
fn json_post_data_is_a_raw_json_body() {
    let imported = har::parse(&checkout(), "checkout").unwrap();
    match &request(&imported, "POST /checkout").body {
        Body::Raw { lang, text, .. } => {
            assert_eq!(*lang, RawLang::Json);
            assert_eq!(text, r#"{"cart":1}"#);
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn urlencoded_params_are_form_fields() {
    let bytes = urlencoded_post();
    let imported = har::parse(&bytes, "form").unwrap();
    match &request(&imported, "POST /form").body {
        Body::FormUrlencoded { fields, .. } => {
            assert_eq!(pairs(fields), [("user", "alice")]);
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn multipart_file_part_has_no_path_and_warns() {
    let bytes = multipart_post();
    let imported = har::parse(&bytes, "upload").unwrap();
    let Body::Multipart { parts, .. } = &request(&imported, "POST /form").body else {
        panic!("not multipart: {imported:?}");
    };
    let file = parts.iter().find(|p| p.name == "file").unwrap();
    assert!(
        matches!(&file.value, PartValue::File { path, .. } if path.is_empty()),
        "{file:?}"
    );
    let warned = codes(&imported, "import.har_file_part");
    assert_eq!(warned.len(), 1, "{:?}", imported.warnings);
    assert!(warned[0].args.contains_key("location"));
}

#[test]
fn each_response_is_an_example_of_its_request() {
    let imported = har::parse(&checkout(), "checkout").unwrap();
    let cart = request(&imported, "GET /cart");
    let examples = examples_of(&imported, cart);
    assert_eq!(examples.len(), 1);
    let e = examples[0];
    assert_eq!(e.example.name, "200 OK");
    assert_eq!(e.example.response.status, 200);
    let headers = &e.example.response.headers;
    assert_eq!(
        headers,
        &[("Content-Type".to_owned(), "application/json".to_owned())]
    );
    assert_eq!(e.body, br#"{"items":[]}"#);
    assert_eq!(imported.examples.len(), 3);
}

#[test]
fn base64_content_is_decoded() {
    let imported = har::parse(&checkout(), "checkout").unwrap();
    let logo = request(&imported, "GET /logo.png");
    let examples = examples_of(&imported, logo);
    assert_eq!(examples.len(), 1);
    assert_eq!(examples[0].body, PNG_BYTES);
}

#[test]
fn empty_status_text_leaves_no_trailing_space() {
    let content = json!({ "size": 0, "mimeType": "text/plain", "text": "" });
    let bytes = single_get("https://api.shop.test/h2", 200, "", content);
    let imported = har::parse(&bytes, "h2").unwrap();
    assert_eq!(imported.examples[0].example.name, "200");
}

#[test]
fn missing_content_text_gives_an_example_without_body() {
    let bytes = single_get("https://api.shop.test/x", 204, "No Content", no_content());
    let imported = har::parse(&bytes, "x").unwrap();
    assert_eq!(imported.examples.len(), 1);
    assert!(imported.examples[0].body.is_empty());
}

#[test]
fn no_entries_is_an_empty_collection() {
    let imported = har::parse(&har(vec![]), "empty").unwrap();
    assert!(only_collection(&imported).items.is_empty());
}

#[test]
fn broken_json_and_missing_log() {
    assert_eq!(
        har::parse(b"{\"log\": {", "x").unwrap_err().code(),
        "import.json"
    );
    assert_eq!(
        har::parse(b"{\"x\": 1}", "x").unwrap_err().code(),
        "import.invalid"
    );
}

// ---------------------------------------------------------------- real exports

#[test]
fn chrome_export_matches_golden() {
    golden("chrome");
}

#[test]
fn firefox_export_matches_golden() {
    golden("firefox");
}

#[test]
fn source_names_tool_version_and_license() {
    let text = std::fs::read_to_string(fixtures().join("SOURCE.txt")).unwrap();
    for needle in ["chrome.har", "firefox.har", "Chrome", "Firefox", "License"] {
        assert!(text.contains(needle), "SOURCE.txt lacks {needle}");
    }
}

#[test]
fn one_changed_golden_byte_fails_naming_the_file() {
    let (path, message) = tampered_golden_failure("chrome");
    assert!(message.contains(&path), "{message}");
}
