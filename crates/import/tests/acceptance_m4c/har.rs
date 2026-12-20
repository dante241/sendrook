//! AC-03: HAR 1.2 through `parse_file(ImportFormat::Har, bytes, name)` / `parse`.

use sendrook_import::{ImportFormat, Imported, parse, parse_file};
use sendrook_model::{Body, RawLang};

use crate::helpers::{arg, err_of, folder, kv_row, kvs, names, request, with_code};
use crate::m4c::drop::CHECKOUT_HAR;
use crate::m4c::support::*;

fn checkout() -> Imported {
    parse_file(ImportFormat::Har, CHECKOUT_HAR.as_bytes(), "checkout.har")
        .unwrap_or_else(|e| panic!("{e:?}"))
}

/// A HAR document with `entries` (JSON array items).
fn har(entries: &[String]) -> String {
    format!(
        r#"{{"log":{{"version":"1.2","creator":{{"name":"t","version":"1"}},"entries":[{}]}}}}"#,
        entries.join(",")
    )
}

/// One entry: `method url`, request `headers` / `post_data` JSON, response `content` JSON.
fn entry(method: &str, url: &str, headers: &str, post_data: &str, content: &str) -> String {
    let post = if post_data.is_empty() {
        String::new()
    } else {
        format!(r#","postData":{post_data}"#)
    };
    format!(
        r#"{{"startedDateTime":"2026-12-01T10:00:00.000Z","time":1,"request":{{"method":"{method}","url":"{url}","httpVersion":"HTTP/1.1","headers":[{headers}],"queryString":[],"cookies":[],"headersSize":-1,"bodySize":-1{post}}},"response":{{"status":200,"statusText":"OK","httpVersion":"HTTP/1.1","headers":[],"cookies":[],"content":{content},"redirectURL":"","headersSize":-1,"bodySize":-1}},"cache":{{}},"timings":{{"send":0,"wait":1,"receive":0}}}}"#
    )
}

fn har_of(entries: &[String]) -> Imported {
    let text = har(entries);
    parse_file(ImportFormat::Har, text.as_bytes(), "t.har").unwrap_or_else(|e| panic!("{e:?}"))
}

const NO_BODY: &str = r#"{"size":0,"mimeType":"text/plain"}"#;

#[test]
fn ac03_a_collection_named_after_file_stem_or_har() {
    assert_eq!(checkout().collections[0].name, "checkout");
    let pasted = parse(ImportFormat::Har, CHECKOUT_HAR.as_bytes()).unwrap();
    assert_eq!(pasted.collections[0].name, "HAR");
}

#[test]
fn ac03_b_one_folder_per_host_in_order_port_kept_when_not_default() {
    let imported = checkout();
    let c = &imported.collections[0];
    assert_eq!(names(&c.items), ["api.shop.test", "cdn.shop.test"]);
    assert_eq!(folder(&c.items, "api.shop.test").items.len(), 2);
    assert_eq!(folder(&c.items, "cdn.shop.test").items.len(), 1);

    let ports = har_of(&[
        entry("GET", "http://localhost:3000/x", "", "", NO_BODY),
        entry("GET", "https://a.test:443/y", "", "", NO_BODY),
    ]);
    assert_eq!(
        names(&ports.collections[0].items),
        ["localhost:3000", "a.test"]
    );
}

#[test]
fn ac03_c_request_named_method_path_query_in_params_no_pseudo_header() {
    let imported = checkout();
    let cart = request(&imported.collections[0], "GET /cart");
    assert_eq!(cart.url, "https://api.shop.test/cart");
    assert_eq!(kvs(&cart.params), [kv_row("page", "2", true)]);
    assert!(
        cart.headers
            .iter()
            .any(|h| h.key == "Cookie" && h.value == "sid=abc123"),
        "{:?}",
        cart.headers
    );
    for r in requests(&imported) {
        assert!(
            r.headers.iter().all(|h| !h.key.starts_with(':')),
            "{:?}",
            r.headers
        );
    }
}

#[test]
fn ac03_d_one_pseudo_header_warning_per_file_with_total_count() {
    let imported = checkout();
    let pseudo = with_code(&imported.warnings, "import.har_pseudo_headers");
    assert_eq!(pseudo.len(), 1, "{:?}", imported.warnings);
    assert_eq!(arg(pseudo[0], "count"), "1");

    let pseudo_headers =
        r#"{"name":":authority","value":"a.test"},{"name":":method","value":"GET"}"#;
    let two = har_of(&[
        entry("GET", "https://a.test/1", pseudo_headers, "", NO_BODY),
        entry("GET", "https://a.test/2", pseudo_headers, "", NO_BODY),
    ]);
    let pseudo = with_code(&two.warnings, "import.har_pseudo_headers");
    assert_eq!(pseudo.len(), 1, "{:?}", two.warnings);
    assert_eq!(arg(pseudo[0], "count"), "4");
}

#[test]
fn ac03_e_post_data_by_mime_type() {
    let imported = checkout();
    let post = request(&imported.collections[0], "POST /checkout");
    let (lang, text) = raw(&post.body);
    assert_eq!(lang, RawLang::Json);
    assert_eq!(text, r#"{"cart":1}"#);

    let form = har_of(&[entry(
        "POST",
        "https://a.test/form",
        "",
        r#"{"mimeType":"application/x-www-form-urlencoded","params":[{"name":"a","value":"1"}],"text":"a=1"}"#,
        NO_BODY,
    )]);
    match &only_request(&form).body {
        Body::FormUrlencoded { fields, .. } => assert_eq!(kvs(fields), [kv_row("a", "1", true)]),
        other => panic!("not form-urlencoded: {other:?}"),
    }

    let multipart = har_of(&[entry(
        "POST",
        "https://a.test/up",
        "",
        r#"{"mimeType":"multipart/form-data; boundary=x","params":[{"name":"note","value":"hi"},{"name":"avatar","fileName":"a.png","contentType":"image/png"}]}"#,
        NO_BODY,
    )]);
    let got = parts(&only_request(&multipart).body);
    assert!(
        got.contains(&("avatar".into(), Some(String::new()), None)),
        "{got:?}"
    );
    assert!(got.contains(&("note".into(), None, Some("hi".into()))));
    let file_part = with_code(&multipart.warnings, "import.har_file_part");
    assert_eq!(file_part.len(), 1, "{:?}", multipart.warnings);
    assert!(!arg(file_part[0], "location").is_empty());
}

#[test]
fn ac03_f_each_response_is_an_example_base64_decoded() {
    let imported = checkout();
    assert_eq!(imported.examples.len(), 3);
    let c = &imported.collections[0];
    let cart = request(c, "GET /cart");
    let cart_example = imported
        .examples
        .iter()
        .find(|e| e.example.request_id == cart.id)
        .expect("example of GET /cart");
    assert_eq!(cart_example.example.name, "200 OK");
    assert_eq!(cart_example.example.response.status, 200);
    assert!(
        cart_example
            .example
            .response
            .headers
            .iter()
            .any(|(k, v)| k == "Content-Type" && v == "application/json"),
        "{:?}",
        cart_example.example.response.headers
    );
    assert_eq!(cart_example.body, br#"{"items":[]}"#);

    let logo = request(c, "GET /logo.png");
    let logo_example = imported
        .examples
        .iter()
        .find(|e| e.example.request_id == logo.id)
        .expect("example of GET /logo.png");
    assert_eq!(
        logo_example.body,
        [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]
    );
}

#[test]
fn ac03_g_no_entries_is_an_empty_collection_broken_json_is_import_json() {
    let empty = har_of(&[]);
    assert_eq!(empty.collections.len(), 1);
    assert!(empty.collections[0].items.is_empty());
    let (code, _) = err_of(parse_file(
        ImportFormat::Har,
        br#"{"log":{"version":"1.2","entries":["#,
        "x.har",
    ));
    assert_eq!(code, "import.json");
}

#[test]
fn ac03_h_response_without_content_text_has_no_body() {
    let imported = har_of(&[entry(
        "GET",
        "https://a.test/x",
        "",
        "",
        r#"{"size":0,"mimeType":"application/json"}"#,
    )]);
    assert_eq!(imported.examples.len(), 1);
    assert!(imported.examples[0].body.is_empty());
}
