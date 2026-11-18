//! curl command lines ⇄ requests.

use std::path::Path;

use sendrook_import::curl;
use sendrook_model::{
    Body, Collection, Diagnostic, HeaderOrigin, Item, KeyValue, RawLang, Request, ResolvedBody,
    ResolvedHeader, ResolvedRequest, from_yaml,
};

const SAMPLE: &str =
    r#"curl 'https://h/p?x=1' -X POST -H 'Content-Type: application/json' --data-raw '{"a":1}' -k"#;

fn header<'a>(req: &'a Request, name: &str) -> Option<&'a str> {
    req.headers
        .iter()
        .find(|h| h.key.eq_ignore_ascii_case(name))
        .map(|h| h.value.as_str())
}

fn resolve(req: &Request) -> ResolvedRequest {
    let pairs = |rows: &[KeyValue]| {
        rows.iter()
            .filter(|r| r.enabled)
            .map(|r| (r.key.clone(), r.value.clone()))
            .collect::<Vec<_>>()
    };
    let body = match &req.body {
        Body::None => ResolvedBody::None,
        Body::Raw { lang, text, .. } => ResolvedBody::Raw {
            lang: *lang,
            text: text.clone(),
        },
        Body::FormUrlencoded { fields, .. } => ResolvedBody::FormUrlencoded(pairs(fields)),
        other => panic!("body not covered by this helper: {other:?}"),
    };
    ResolvedRequest {
        method: req.method.clone(),
        url: req.url.clone(),
        params: pairs(&req.params),
        headers: (req.headers.iter())
            .filter(|r| r.enabled)
            .map(|r| ResolvedHeader {
                name: r.key.clone(),
                value: r.value.clone(),
                origin: HeaderOrigin::auto(),
            })
            .collect(),
        disabled_auto_headers: req.disabled_auto_headers.clone(),
        body,
        settings: req.settings.effective(),
        auth: Default::default(),
    }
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
fn ac_05_c_export_round_trips_and_parse_wraps_one_request() {
    let (req, _) = curl::parse_request(SAMPLE).unwrap();
    let exported = curl::export(&resolve(&req));
    let (again, _) = curl::parse_request(&exported).unwrap();
    assert_same_wire_shape(&req, &again);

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

#[test]
fn export_quotes_single_quotes_posix_style() {
    let (req, _) =
        curl::parse_request(r#"curl 'https://h/p' -H 'X-Note: it'\''s' --data-raw 'it'\''s'"#)
            .unwrap();
    assert_eq!(header(&req, "X-Note"), Some("it's"));
    let exported = curl::export(&resolve(&req));
    assert!(exported.contains(r#"'\''"#), "{exported}");
    let (again, _) = curl::parse_request(&exported).unwrap();
    assert_same_wire_shape(&req, &again);
}

#[test]
fn user_option_becomes_basic_authorization_header() {
    let (req, _) = curl::parse_request("curl -u a:b https://h").unwrap();
    assert_eq!(header(&req, "Authorization"), Some("Basic YTpi"));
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
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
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
