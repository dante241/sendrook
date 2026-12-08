//! Ship-time gap tests for M4 import/export clauses the phase tests did not pin.

use sendrook_import::{ImportFormat, detect, export, openapi, parse};
use sendrook_model::{Item, RequestSettings, ResolvedBody, ResolvedRequest, WireAuth};

/// AC-04 (Goal + table): "folder theo tag đầu" — an operation with several tags goes
/// into the folder of its FIRST tag only.
#[test]
fn ac_04_a_operation_with_several_tags_goes_to_first_tag_folder() {
    let doc = br#"openapi: 3.0.3
info: {title: Tags, version: "1"}
servers: [{url: "https://t.test"}]
paths:
  /x:
    get:
      summary: Get x
      tags: [beta, alpha]
      responses: {"200": {description: ok}}
"#;
    let imported = openapi::parse(doc).unwrap();
    let items = &imported.collections[0].items;
    let folders: Vec<(&str, Vec<&str>)> = items
        .iter()
        .filter_map(|i| match i {
            Item::Folder(f) => Some((
                f.name.as_str(),
                f.items
                    .iter()
                    .filter_map(|i| match i {
                        Item::Request(r) => Some(r.name.as_str()),
                        _ => None,
                    })
                    .collect(),
            )),
            _ => None,
        })
        .collect();
    assert_eq!(folders, vec![("beta", vec!["Get x"])], "{items:?}");
}

/// AC-06.c: "YAML gãy → `import.yaml {line, column}`" — the position is the broken line.
#[test]
fn ac_06_c_broken_yaml_reports_the_broken_line() {
    // `d:` on line 3 is a mapping inside a plain scalar: the error sits at its `:`.
    let broken = b"a: 1\nb: 2\nc: d: e\n";
    let e = detect(broken, "x.txt").unwrap_err();
    assert_eq!(e.code(), "import.yaml");
    assert_eq!(e.args()["line"], "3", "{:?}", e.args());
    assert_eq!(e.args()["column"], "5", "{:?}", e.args());
}

/// AC-06.c: invalid UTF-8 on line 3 of a YAML document → `import.yaml {line: "3"}`.
#[test]
fn ac_06_c_invalid_utf8_reports_its_line() {
    let e = detect(b"a: 1\nb: 2\nc: \xFF\n", "x.txt").unwrap_err();
    assert_eq!(e.code(), "import.yaml");
    assert_eq!(e.args()["line"], "3", "{:?}", e.args());
    assert_eq!(e.args()["column"], "4", "{:?}", e.args());
}

/// AC-06 (GWT): bytes bất kỳ → không bao giờ panic; deeply nested YAML flow is an error.
#[test]
fn ac_06_e_deep_yaml_nesting_is_an_error_not_a_stack_overflow() {
    let mut doc = b"openapi: ".to_vec();
    doc.extend(std::iter::repeat_n(b'[', 10_000));
    assert!(detect(&doc, "x.txt").is_err());
    assert!(parse(ImportFormat::OpenApi3, &doc).is_err());
}

/// AC-01.j through the GUI/CLI path (`detect` runs before `parse`): a Postman v1
/// collection is `import.unsupported_version {format: "postman", version: "1"}`.
#[test]
fn ac_01_j_detect_postman_v1_format_is_lowercase_postman() {
    let v1 =
        br#"{"id":"c","name":"Old","order":["r1"],"requests":[{"id":"r1","url":"https://x"}]}"#;
    let e = detect(v1, "x.txt").unwrap_err();
    assert_eq!(e.code(), "import.unsupported_version");
    assert_eq!(e.args()["format"], "postman", "{:?}", e.args());
    assert_eq!(e.args()["version"], "1", "{:?}", e.args());
}

/// AC-03.g through `detect`: `__export_format: 3` → `{format: "insomnia", version: "3"}`.
#[test]
fn ac_03_g_detect_insomnia_v3_format_is_lowercase_insomnia() {
    let v3 = br#"{"_type":"export","__export_format":3,"resources":[]}"#;
    let e = detect(v3, "x.txt").unwrap_err();
    assert_eq!(e.code(), "import.unsupported_version");
    assert_eq!(e.args()["format"], "insomnia", "{:?}", e.args());
    assert_eq!(e.args()["version"], "3", "{:?}", e.args());
}

/// AC-08 (GWT "gửi cùng wire request như Sendrook") + AC-08.b auto decision: the
/// transport form-encodes with WHATWG `application/x-www-form-urlencoded` (space →
/// `%20`, `*` kept, `~` → `%7E`, `!` → `%21`), so the exported payload must use the same bytes.
#[test]
fn ac_08_b_form_payload_uses_the_transport_byte_encoding() {
    let req = ResolvedRequest {
        method: "POST".into(),
        url: "https://h/f".into(),
        params: vec![],
        headers: vec![],
        disabled_auto_headers: vec![],
        body: ResolvedBody::FormUrlencoded(vec![("k*~".into(), "v~*!".into())]),
        settings: RequestSettings::default().effective(),
        auth: WireAuth::None,
    };
    let text = export::curl::render(&req).text;
    assert!(text.contains("k*%7E=v%7E*%21"), "{text}");
}
