//! AC-01: one `.bru` file through `parse(ImportFormat::Bruno, bytes)`.

use sendrook_import::{ImportFormat, parse};
use sendrook_model::{Auth, AuthPlacement, Body, OAuth2Grant, RawLang};

use crate::helpers::{arg, err_of, kv_row, kvs, with_code};
use crate::m4c::drop::{LOGIN_BRU, USERS_LIST_BRU};
use crate::m4c::support::*;

#[test]
fn ac01_a_login_bru_is_one_collection_with_one_post_request() {
    let imported = bruno(LOGIN_BRU);
    assert_eq!(imported.collections[0].name, "Login");
    let r = only_request(&imported);
    assert_eq!(r.name, "Login");
    assert_eq!(r.method, "POST");
    assert_eq!(r.url, "{{baseUrl}}/auth/login");
    let (lang, text) = raw(&r.body);
    assert_eq!(lang, RawLang::Json);
    assert_eq!(text.trim_end(), r#"{"user":"ann"}"#);
    assert!(matches!(r.auth, Auth::None), "{:?}", r.auth);
    assert!(!with_code(&imported.warnings, "import.script_kept").is_empty());
    assert!(
        extra_text(&r.extra).contains("test(\\\"ok\\\""),
        "{:?}",
        r.extra
    );
    all_located(&imported.warnings);
}

#[test]
fn ac01_b_query_from_params_block_tilde_row_disabled_auth_inherit() {
    let imported = bruno(USERS_LIST_BRU);
    let r = only_request(&imported);
    assert_eq!(r.url, "{{baseUrl}}/users");
    assert_eq!(
        kvs(&r.params),
        [kv_row("page", "1", true), kv_row("limit", "10", false)]
    );
    assert!(matches!(r.auth, Auth::Inherit), "{:?}", r.auth);
}

#[test]
fn ac01_c_tilde_header_disabled_order_kept() {
    let text = bru(
        "H",
        "none",
        "none",
        "headers {\n  A: 1\n  ~B: 2\n  C: 3\n}\n",
    );
    let r = only_request(&bruno(&text)).clone();
    assert_eq!(
        kvs(&r.headers),
        [
            kv_row("A", "1", true),
            kv_row("B", "2", false),
            kv_row("C", "3", true)
        ]
    );
}

fn auth_of(mode: &str, block: &str) -> Auth {
    let text = bru("A", "none", mode, block);
    only_request(&bruno(&text)).auth.clone()
}

#[test]
fn ac01_d_auth_blocks_map_to_auth() {
    let basic = auth_of("basic", "auth:basic {\n  username: u\n  password: p\n}\n");
    assert!(
        matches!(&basic, Auth::Basic(b) if b.username == "u" && b.password == "p"),
        "{basic:?}"
    );
    let bearer = auth_of("bearer", "auth:bearer {\n  token: t1\n}\n");
    assert!(
        matches!(&bearer, Auth::Bearer(b) if b.token == "t1"),
        "{bearer:?}"
    );
    let header = auth_of(
        "apikey",
        "auth:apikey {\n  key: X-Key\n  value: k1\n  placement: header\n}\n",
    );
    assert!(
        matches!(&header, Auth::ApiKey(k) if k.key == "X-Key" && k.value == "k1" && k.add_to == AuthPlacement::Header),
        "{header:?}"
    );
    let query = auth_of(
        "apikey",
        "auth:apikey {\n  key: api_key\n  value: k2\n  placement: queryparams\n}\n",
    );
    assert!(
        matches!(&query, Auth::ApiKey(k) if k.key == "api_key" && k.add_to == AuthPlacement::Query),
        "{query:?}"
    );
    let digest = auth_of("digest", "auth:digest {\n  username: u\n  password: p\n}\n");
    assert!(
        matches!(&digest, Auth::Digest(d) if d.username == "u"),
        "{digest:?}"
    );
    let aws = auth_of(
        "awsv4",
        "auth:awsv4 {\n  accessKeyId: AK\n  secretAccessKey: SK\n  sessionToken: \n  service: execute-api\n  region: us-east-1\n  profileName: \n}\n",
    );
    assert!(
        matches!(&aws, Auth::AwsSigv4(a) if a.access_key == "AK" && a.region == "us-east-1" && a.service == "execute-api"),
        "{aws:?}"
    );
    let oauth2 = auth_of(
        "oauth2",
        "auth:oauth2 {\n  grant_type: client_credentials\n  access_token_url: https://x.test/token\n  client_id: id1\n  client_secret: sec\n  scope: read\n}\n",
    );
    assert!(
        matches!(&oauth2, Auth::Oauth2(o) if o.grant == OAuth2Grant::ClientCredentials && o.client_id == "id1" && o.token_url == "https://x.test/token"),
        "{oauth2:?}"
    );
}

#[test]
fn ac01_e_ntlm_is_none_with_one_located_warning() {
    let text = bru(
        "N",
        "none",
        "ntlm",
        "auth:ntlm {\n  username: u\n  password: p\n}\n",
    );
    let imported = bruno(&text);
    assert!(matches!(only_request(&imported).auth, Auth::None));
    let unsupported = with_code(&imported.warnings, "import.auth_unsupported");
    assert_eq!(unsupported.len(), 1, "{:?}", imported.warnings);
    assert!(!arg(unsupported[0], "location").is_empty());
}

#[test]
fn ac01_f_form_multipart_and_xml_bodies() {
    let form = bru(
        "F",
        "formUrlEncoded",
        "none",
        "body:form-urlencoded {\n  a: 1\n  ~b: 2\n}\n",
    );
    match &only_request(&bruno(&form)).body {
        Body::FormUrlencoded { fields, .. } => assert_eq!(
            kvs(fields),
            [kv_row("a", "1", true), kv_row("b", "2", false)]
        ),
        other => panic!("not form-urlencoded: {other:?}"),
    }
    let multipart = bru(
        "M",
        "multipartForm",
        "none",
        "body:multipart-form {\n  avatar: @file(files/a.png)\n  note: hi\n}\n",
    );
    let got = parts(&only_request(&bruno(&multipart)).body);
    assert!(
        got.contains(&("avatar".into(), Some("files/a.png".into()), None)),
        "{got:?}"
    );
    assert!(
        got.contains(&("note".into(), None, Some("hi".into()))),
        "{got:?}"
    );
    let xml = bru("X", "xml", "none", "body:xml {\n  <a>1</a>\n}\n");
    let imported = bruno(&xml);
    let (lang, text) = raw(&only_request(&imported).body);
    assert_eq!(lang, RawLang::Xml);
    assert_eq!(text.trim_end(), "<a>1</a>");
}

#[test]
fn ac01_g_graphql_is_graphql_without_warning() {
    let text = bru(
        "G",
        "graphql",
        "none",
        "body:graphql {\n  { users { id } }\n}\n",
    );
    let imported = bruno(&text);
    let request = only_request(&imported);
    assert_eq!(request.kind, sendrook_model::RequestKind::Graphql);
    match &request.body {
        Body::Graphql { query, .. } => assert!(query.contains("users"), "{query}"),
        other => panic!("GraphQL body: {other:?}"),
    }
    assert!(
        with_code(&imported.warnings, "import.graphql_as_raw").is_empty(),
        "{:?}",
        imported.warnings
    );
}

#[test]
fn ac01_h_scripts_and_tests_kept_verbatim_one_warning_each() {
    let text = bru(
        "S",
        "none",
        "none",
        "script:pre-request {\n  pre_marker();\n}\n\nscript:post-response {\n  post_marker();\n}\n\ntests {\n  tests_marker();\n}\n",
    );
    let imported = bruno(&text);
    let extra = extra_text(&only_request(&imported).extra);
    for marker in ["pre_marker();", "post_marker();", "tests_marker();"] {
        assert!(extra.contains(marker), "{marker} not in extra: {extra}");
    }
    assert_eq!(
        with_code(&imported.warnings, "import.script_kept").len(),
        3,
        "{:?}",
        imported.warnings
    );
    all_located(&imported.warnings);
}

#[test]
fn ac01_i_other_blocks_kept_with_block_kept_naming_the_block() {
    let text = bru(
        "B",
        "none",
        "none",
        "assert {\n  res.status: eq 200\n}\n\ndocs {\n  docs_marker\n}\n\nvars:pre-request {\n  a: 1\n}\n\nvars:post-response {\n  b: 2\n}\n\nsettings {\n  encodeUrl: true\n}\n\nfancy {\n  fancy_marker\n}\n",
    );
    let imported = bruno(&text);
    let extra = extra_text(&only_request(&imported).extra);
    for marker in ["docs_marker", "fancy_marker"] {
        assert!(extra.contains(marker), "{marker} not in extra: {extra}");
    }
    let mut blocks: Vec<&str> = with_code(&imported.warnings, "import.block_kept")
        .into_iter()
        .map(|w| arg(w, "block"))
        .collect();
    blocks.sort_unstable();
    assert_eq!(
        blocks,
        [
            "docs",
            "fancy",
            "settings",
            "vars:post-response",
            "vars:pre-request"
        ]
    );
    all_located(&imported.warnings);
}

#[test]
fn ac01_j_unclosed_block_is_bru_syntax_with_file_and_line() {
    let text = "meta {\n  name: X\n}\n\nget {\n  url: https://x.test\n  body: none\n";
    let (code, args) = err_of(parse(ImportFormat::Bruno, text.as_bytes()));
    assert_eq!(code, "import.bru_syntax");
    assert_eq!(args.get("file").map(String::as_str), Some(""));
    let line = args.get("line").map(String::as_str);
    assert!(matches!(line, Some("5" | "7")), "{args:?}");
}

#[test]
fn ac01_k_meta_only_is_invalid() {
    let (code, _) = err_of(parse(ImportFormat::Bruno, b"meta {\n  name: X\n}\n"));
    assert_eq!(code, "import.invalid");
}

#[test]
fn ac01_l_body_dedented_by_two_spaces_blank_lines_kept() {
    let text = bru(
        "L",
        "json",
        "none",
        "body:json {\n  {\n    \"a\": 1,\n\n    \"b\": 2\n  }\n}\n",
    );
    let imported = bruno(&text);
    let (_, body) = raw(&only_request(&imported).body);
    assert_eq!(body.trim_end(), "{\n  \"a\": 1,\n\n  \"b\": 2\n}");
}
