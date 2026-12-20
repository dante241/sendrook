//! Bruno single `.bru` request files and the Bruno goldens.

#[path = "bruno_support/assertions.rs"]
mod assertions;
use crate::bruno_support;
use crate::common;

use bruno_support as s;
use sendrook_import::{ImportFormat, Imported, bruno, parse};
use sendrook_model::{Auth, AuthPlacement as At, Body, OAuth2Grant, PartValue, RawLang};

#[test]
fn ac_01_a_login_request_with_json_body() {
    let imported = s::import(s::LOGIN);
    assert_eq!(imported.collections[0].name, "Login");
    let r = s::only_request(&imported);
    let line = (r.name.as_str(), r.method.as_str(), r.url.as_str());
    assert_eq!(line, ("Login", "POST", "{{baseUrl}}/auth/login"));
    assert_eq!(s::raw(&r.body), (RawLang::Json, r#"{"user":"ann"}"#));
    assert_eq!(r.auth, Auth::None);
}

#[test]
fn ac_01_b_query_from_params_block_with_disabled_row() {
    let r = s::req(s::LIST);
    assert_eq!(r.url, "{{baseUrl}}/users");
    let want = [("page", "1", true), ("limit", "10", false)];
    assert_eq!(s::rows(&r.params), want);
    assert_eq!(r.auth, Auth::Inherit);
}

#[test]
fn ac_01_c_headers_keep_order_and_tilde_disables() {
    let r = s::req(s::LIST);
    let want = [
        ("Accept", "application/json", true),
        ("X-Debug", "1", false),
        ("X-Trace", "on", true),
    ];
    assert_eq!(s::rows(&r.headers), want);
}

#[test]
fn ac_01_d_auth_blocks_map_to_auth() {
    let basic = s::auth("basic", &["username: ann", "password: pw"]);
    assert!(matches!(&basic, Auth::Basic(b) if b.username == "ann" && b.password == "pw"));
    let bearer = s::auth("bearer", &["token: {{token}}"]);
    assert!(matches!(&bearer, Auth::Bearer(b) if b.token == "{{token}}"));
    for (placement, to) in [("header", At::Header), ("queryparams", At::Query)] {
        let rows = [
            "key: X-Api-Key",
            "value: k1",
            &format!("placement: {placement}"),
        ];
        let key = s::auth("apikey", &rows);
        let ok = matches!(&key, Auth::ApiKey(a) if a.key == "X-Api-Key" && a.value == "k1" && a.add_to == to);
        assert!(ok, "{placement}: {key:?}");
    }
    let digest = s::auth("digest", &["username: ann", "password: pw"]);
    assert!(matches!(digest, Auth::Digest(_)), "{digest:?}");
    let aws = s::auth("awsv4", s::AWS_ROWS);
    assert!(matches!(aws, Auth::AwsSigv4(_)), "{aws:?}");
    let oauth = s::auth("oauth2", s::OAUTH2_ROWS);
    let ok = matches!(&oauth, Auth::Oauth2(o) if o.grant == OAuth2Grant::ClientCredentials);
    assert!(ok, "{oauth:?}");
}

#[test]
fn ac_01_e_ntlm_is_none_with_unsupported_warning() {
    let rows = ["username: ann", "password: pw", "domain: corp"];
    let imported = s::import(&s::with_auth("ntlm", &rows));
    assert_eq!(s::only_request(&imported).auth, Auth::None);
    let warnings = s::warnings(&imported, "import.auth_unsupported");
    assert_eq!(warnings.len(), 1, "{:?}", imported.warnings);
    assert_eq!(s::arg(warnings[0], "location"), "Secure / Secure");
}

#[test]
fn ac_01_f_form_multipart_and_xml_bodies() {
    let form = s::body("formUrlEncoded", "form-urlencoded", &["a: 1", "~b: 2"]);
    let Body::FormUrlencoded { fields, .. } = &form else {
        panic!("expected form-urlencoded, got {form:?}");
    };
    assert_eq!(s::rows(fields), [("a", "1", true), ("b", "2", false)]);
    let rows = ["note: hi", "avatar: @file(files/a.png)"];
    let multi = s::body("multipartForm", "multipart-form", &rows);
    let Body::Multipart { parts, .. } = &multi else {
        panic!("expected multipart, got {multi:?}");
    };
    let avatar = parts.iter().find(|p| p.name == "avatar").unwrap();
    let ok = matches!(&avatar.value, PartValue::File { path, .. } if path == "files/a.png");
    assert!(ok, "{avatar:?}");
    let xml = s::body("xml", "xml", &["<a>1</a>"]);
    assert_eq!(s::raw(&xml), (RawLang::Xml, "<a>1</a>"));
}

#[test]
fn ac_01_g_graphql_is_graphql_without_warning() {
    let query = "query { me { id } }";
    let imported = s::import(&s::with_body("graphql", "graphql", &[query]));
    let request = s::only_request(&imported);
    assert_eq!(request.kind, sendrook_model::RequestKind::Graphql);
    match &request.body {
        Body::Graphql { query: q, .. } => assert_eq!(q, query),
        other => panic!("expected a GraphQL body, got {other:?}"),
    }
    assert!(
        s::warnings(&imported, "import.graphql_as_raw").is_empty(),
        "{:?}",
        imported.warnings
    );
}

#[test]
fn ac_01_h_scripts_and_tests_kept_verbatim_with_warning_each() {
    let imported = s::import(s::SCRIPTED);
    let extra = &s::only_request(&imported).extra;
    for text in [
        r#"bru.setVar("a", 1);"#,
        r#"bru.setVar("b", res.body.id);"#,
        "test(\"ok\", function() {\n  expect(res.status).to.equal(200);\n});",
    ] {
        assert!(s::mentions(extra, text), "{text:?} not in {extra:?}");
    }
    let kept = s::warnings(&imported, "import.script_kept");
    assert_eq!(kept.len(), 3, "{:?}", imported.warnings);
    assert!(kept.iter().all(|w| !s::arg(w, "location").is_empty()));
}

#[test]
fn ac_01_i_other_blocks_kept_in_extra_with_block_warning() {
    let imported = s::import(s::KEPT);
    let extra = &s::only_request(&imported).extra;
    for needle in [
        "Docs for kept",
        "abc123",
        "res.body.id",
        "encodeUrl",
        "zulu",
    ] {
        assert!(s::mentions(extra, needle), "{needle:?} not in {extra:?}");
    }
    let kept = s::warnings(&imported, "import.block_kept");
    assert!(kept.iter().all(|w| !s::arg(w, "location").is_empty()));
    let mut blocks: Vec<&str> = kept.iter().map(|w| s::arg(w, "block")).collect();
    blocks.sort_unstable();
    let want = [
        "docs",
        "settings",
        "vars:post-response",
        "vars:pre-request",
        "vendor:thing",
    ];
    assert_eq!(blocks, want);
}

#[test]
fn ac_01_j_unclosed_block_is_syntax_error_with_line() {
    let err = parse(ImportFormat::Bruno, s::UNCLOSED.as_bytes()).unwrap_err();
    assert_eq!(err.code(), "import.bru_syntax");
    assert_eq!(err.args().get("file").map(String::as_str), Some(""));
    let line = err.args().get("line").cloned().unwrap_or_default();
    assert!(line == "7" || line == "5", "line {line}");
}

#[test]
fn ac_01_k_meta_only_is_invalid() {
    let err = parse(ImportFormat::Bruno, s::META_ONLY.as_bytes()).unwrap_err();
    assert_eq!(err.code(), "import.invalid");
}

#[test]
fn ac_01_l_multiline_body_drops_two_space_indent_and_keeps_blank_lines() {
    let r = s::req(s::MULTILINE);
    assert_eq!(s::raw(&r.body).1, "line one\n  indented\n\nafter blank");
}

fn single_golden() -> Imported {
    let bytes = std::fs::read(s::fixtures().join("echo_json.bru")).unwrap();
    common::renumber(parse(ImportFormat::Bruno, &bytes).unwrap())
}

#[test]
fn ac_06_a_real_bruno_files_match_goldens() {
    let source = std::fs::read_to_string(s::fixtures().join("SOURCE.txt")).unwrap();
    assert!(source.contains("https://") && source.contains("License") && source.contains("2026-"));
    common::assert_golden(
        &s::fixtures().join("echo_json.expected.yaml"),
        &single_golden(),
    );
    let tree = s::read_tree(&s::fixtures().join("ramen-api"));
    let imported = common::renumber(bruno::parse_collection(&tree).unwrap());
    common::assert_golden(&s::fixtures().join("ramen-api.expected.yaml"), &imported);
}

#[test]
fn ac_06_e_changed_golden_byte_fails_naming_the_file() {
    if std::env::var_os("SENDROOK_BLESS").is_some_and(|v| v == "1") {
        return;
    }
    let actual = single_golden();
    let mut golden = std::fs::read(s::fixtures().join("echo_json.expected.yaml")).unwrap();
    golden[0] ^= 0x20;
    let name = format!("bruno-tampered-{}.expected.yaml", std::process::id());
    let path = std::env::temp_dir().join(name);
    std::fs::write(&path, &golden).unwrap();
    let outcome = std::panic::catch_unwind(|| common::assert_golden(&path, &actual));
    std::fs::remove_file(&path).unwrap();
    let message = outcome.expect_err("a changed golden must fail");
    let message = message
        .downcast_ref::<String>()
        .cloned()
        .unwrap_or_default();
    assert!(message.contains(&path.display().to_string()), "{message}");
}
