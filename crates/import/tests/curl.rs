//! curl command lines → requests.

use std::path::Path;

use sendrook_import::curl;
use sendrook_model::{
    Auth, AwsSigV4Auth, BasicAuth, BearerAuth, Body, Collection, Diagnostic, DigestAuth, Item,
    KeyValue, RawLang, Request, from_yaml,
};

const SAMPLE: &str =
    r#"curl 'https://h/p?x=1' -X POST -H 'Content-Type: application/json' --data-raw '{"a":1}' -k"#;

fn header<'a>(req: &'a Request, name: &str) -> Option<&'a str> {
    req.headers
        .iter()
        .find(|h| h.key.eq_ignore_ascii_case(name))
        .map(|h| h.value.as_str())
}

fn assert_same_wire_shape(a: &Request, b: &Request) {
    assert_eq!(a.method, b.method);
    assert_eq!(a.url, b.url);
    assert_eq!(a.params, b.params);
    assert_eq!(a.headers, b.headers);
    assert_eq!(a.body, b.body);
}

#[test]
fn ac_05_a_sample_maps_to_request() {
    let (req, _) = curl::parse_request(SAMPLE).unwrap();
    assert_eq!(req.method, "POST");
    assert_eq!(req.url, "https://h/p");
    assert_eq!(req.params, vec![KeyValue::new("x", "1")]);
    assert!(
        req.headers
            .contains(&KeyValue::new("Content-Type", "application/json")),
        "header kept verbatim: {:?}",
        req.headers
    );
    assert_eq!(req.body, Body::raw(RawLang::Json, r#"{"a":1}"#));
    assert_eq!(req.settings.verify_tls, Some(false));
}

#[test]
fn ac_05_c_parse_wraps_one_request() {
    let (req, _) = curl::parse_request(SAMPLE).unwrap();
    let parsed: (Collection, Vec<Diagnostic>) = curl::parse(SAMPLE).unwrap();
    let (collection, _) = parsed;
    assert_eq!(collection.items.len(), 1);
    match &collection.items[0] {
        Item::Request(inner) => {
            assert_same_wire_shape(&req, inner);
            assert_eq!(inner.settings, req.settings);
        }
        Item::Folder(f) => panic!("expected a request, got folder {f:?}"),
    }
}

fn parsed(input: &str) -> (Request, Vec<Diagnostic>) {
    curl::parse_request(input).unwrap_or_else(|e| panic!("{input}: {} {:?}", e.code(), e.args()))
}

fn assert_no_authorization_header(req: &Request) {
    assert_eq!(header(req, "Authorization"), None, "{:?}", req.headers);
}

/// `tests/fixtures/<name>.txt` parses to `<name>.expected.yaml` (id and name aside).
fn assert_fixture(name: &str) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let input = std::fs::read_to_string(dir.join(format!("{name}.txt")))
        .unwrap_or_else(|e| panic!("{name}.txt: {e}"));
    let expected_yaml = std::fs::read_to_string(dir.join(format!("{name}.expected.yaml")))
        .unwrap_or_else(|e| panic!("{name}.expected.yaml: {e}"));
    let mut expected: Request =
        from_yaml(&expected_yaml).unwrap_or_else(|e| panic!("{name}.expected.yaml: {e}"));
    let (actual, _) = curl::parse_request(&input).unwrap_or_else(|e| panic!("{name}: {e:?}"));
    // Identity is generated on import; only the content is golden.
    expected.id = actual.id;
    expected.name = actual.name.clone();
    assert_eq!(actual, expected, "fixture {name}");
}

// ---------------------------------------------------------------- M4 AC-05

#[test]
fn ac_05_a_chrome_bash_fixture_matches_expected() {
    assert_fixture("chrome_bash");
}

#[test]
fn ac_05_b_chrome_cmd_fixture_matches_expected() {
    assert_fixture("chrome_cmd");
}

#[test]
fn ac_05_c_firefox_bash_fixture_matches_expected() {
    assert_fixture("firefox_bash");
}

#[test]
fn ac_05_d_user_option_is_basic_auth() {
    let (req, _) = parsed("curl -u alice:pw https://x.test");
    match &req.auth {
        Auth::Basic(BasicAuth {
            username, password, ..
        }) => {
            assert_eq!(username, "alice");
            assert_eq!(password, "pw");
        }
        other => panic!("expected Basic, got {other:?}"),
    }
    assert_no_authorization_header(&req);
}

#[test]
fn ac_05_d_long_user_option_is_basic_auth() {
    let (req, _) = parsed("curl --user alice:pw https://x.test");
    match &req.auth {
        Auth::Basic(BasicAuth {
            username, password, ..
        }) => {
            assert_eq!(username, "alice");
            assert_eq!(password, "pw");
        }
        other => panic!("expected Basic, got {other:?}"),
    }
    assert_no_authorization_header(&req);
}

#[test]
fn ac_05_d_oauth2_bearer_option_is_bearer_auth() {
    let (req, _) = parsed("curl --oauth2-bearer T https://x.test");
    match &req.auth {
        Auth::Bearer(BearerAuth { token, .. }) => assert_eq!(token, "T"),
        other => panic!("expected Bearer, got {other:?}"),
    }
    assert_no_authorization_header(&req);
}

#[test]
fn ac_05_d_digest_with_user_is_digest_auth() {
    let (req, _) = parsed("curl --digest -u a:b https://x.test");
    match &req.auth {
        Auth::Digest(DigestAuth {
            username, password, ..
        }) => {
            assert_eq!(username, "a");
            assert_eq!(password, "b");
        }
        other => panic!("expected Digest, got {other:?}"),
    }
    assert_no_authorization_header(&req);
}

#[test]
fn ac_05_d_aws_sigv4_with_user_is_sigv4_auth() {
    let (req, _) = parsed(r#"curl --aws-sigv4 "aws:amz:eu-west-1:s3" -u AK:SK https://x.test"#);
    match &req.auth {
        Auth::AwsSigv4(AwsSigV4Auth {
            access_key,
            secret_key,
            region,
            service,
            ..
        }) => {
            assert_eq!(access_key, "AK");
            assert_eq!(secret_key, "SK");
            assert_eq!(region, "eu-west-1");
            assert_eq!(service, "s3");
        }
        other => panic!("expected AwsSigv4, got {other:?}"),
    }
    assert_no_authorization_header(&req);
}

/// D15 changes the M1 expectation: `user.expected.yaml` holds `auth: basic`, no header.
#[test]
fn ac_05_d_user_fixture_is_basic_auth_without_header() {
    assert_fixture("user");
}

#[test]
fn ac_05_e_limit_rate_warns_with_position_and_still_builds_request() {
    let (req, warnings) = parsed("curl --limit-rate 1k https://x.test");
    assert_eq!(req.url, "https://x.test");
    let warning = warnings
        .iter()
        .find(|w| w.code == "import.curl_unsupported_option")
        .unwrap_or_else(|| panic!("no unsupported-option warning in {warnings:?}"));
    assert_eq!(
        warning.args.get("option").map(String::as_str),
        Some("--limit-rate")
    );
    let position = warning
        .args
        .get("position")
        .unwrap_or_else(|| panic!("no position in {warning:?}"));
    assert!(position.parse::<usize>().is_ok(), "{warning:?}");
}

#[test]
fn insecure_option_disables_tls_verification() {
    let (req, _) = curl::parse_request("curl --insecure https://h").unwrap();
    assert_eq!(req.settings.verify_tls, Some(false));
}

#[test]
fn ac_05_d_unknown_option_warns_and_still_builds_request() {
    let (req, warnings) = curl::parse_request("curl --foo bar https://h").unwrap();
    assert_eq!(req.url, "https://h");
    let warning = warnings
        .iter()
        .find(|w| w.code == "import.curl_unsupported_option")
        .unwrap_or_else(|| panic!("no unsupported-option warning in {warnings:?}"));
    assert_eq!(
        warning.args.get("option").map(String::as_str),
        Some("--foo")
    );
}

#[test]
fn ac_05_e_other_command_is_not_curl() {
    let err = curl::parse_request("wget x").unwrap_err();
    assert_eq!(err.code(), "import.curl_not_curl");
}

#[test]
fn ac_05_f_unclosed_quote_is_syntax_error_with_position() {
    let err = curl::parse_request("curl 'https://h/p").unwrap_err();
    assert_eq!(err.code(), "import.curl_syntax");
    assert!(err.args().contains_key("position"), "{:?}", err.args());
}

#[test]
fn ac_05_g_command_without_url_is_missing_url() {
    let err = curl::parse_request("curl -X POST -H 'a: b'").unwrap_err();
    assert_eq!(err.code(), "import.curl_missing_url");
}

#[test]
fn ac_23_c_fixtures_parse_to_expected_requests() {
    let names = [
        "chrome_bash",
        "firefox_bash",
        "chrome_cmd",
        "form",
        "get",
        "user",
        "ansi",
        "data_urlencode",
        "cookie",
        "compressed",
    ];
    for name in names {
        assert_fixture(name);
    }
}

#[test]
fn ac_23_d_bash_backslash_crlf_continuation() {
    let (req, _) =
        curl::parse_request("curl 'https://h/p' \\\r\n  -H 'a: b' \\\r\n  -X PUT").unwrap();
    assert_eq!(req.url, "https://h/p");
    assert_eq!(req.method, "PUT");
    assert_eq!(req.headers, vec![KeyValue::new("a", "b")]);
}

#[test]
fn ac_23_d_cmd_caret_newline_continuation() {
    for eol in ["\n", "\r\n"] {
        let input = format!("curl ^\"https://h/p^\" ^{eol}  -H ^\"a: b^\" ^{eol}  -X ^\"PUT^\"");
        let (req, _) = curl::parse_request(&input).unwrap_or_else(|e| panic!("{eol:?}: {e:?}"));
        assert_eq!(req.url, "https://h/p", "{eol:?}");
        assert_eq!(req.method, "PUT", "{eol:?}");
        assert_eq!(req.headers, vec![KeyValue::new("a", "b")], "{eol:?}");
    }
}
