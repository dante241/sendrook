//! cURL import/export and token-based pretty printing (`sendrook-import`).

use sendrook_import::{curl, export, format};
use sendrook_model::{
    Auth, BasicAuth, Body, Collection, Diagnostic, Item, KeyValue, MultipartPart, PartValue,
    RawLang, Request, RequestSettings, ResolvedBody, ResolvedRequest,
};

use crate::m1::common::{header, pairs, rows};

const SAMPLE: &str =
    r#"curl 'https://h/p?x=1' -X POST -H 'Content-Type: application/json' --data-raw '{"a":1}' -k"#;

fn parse(input: &str) -> (Request, Vec<Diagnostic>) {
    match curl::parse_request(input) {
        Ok(v) => v,
        Err(e) => panic!("parse failed: {} {:?}", e.code(), e.args()),
    }
}

fn header_rows(r: &Request) -> Vec<(String, String, bool)> {
    rows(&r.headers)
}

#[test]
fn ac05_a_curl_sample_maps_to_request() {
    let (r, warnings) = parse(SAMPLE);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(r.method, "POST");
    assert_eq!(r.url, "https://h/p");
    assert_eq!(rows(&r.params), pairs(&[("x", "1")]));
    assert_eq!(
        header_rows(&r),
        pairs(&[("Content-Type", "application/json")])
    );
    assert_eq!(r.body, Body::raw(RawLang::Json, r#"{"a":1}"#));
    assert_eq!(r.settings.verify_tls, Some(false));
}

#[test]
fn ac05_c_export_parse_roundtrip() {
    let resolved = ResolvedRequest {
        method: "PUT".into(),
        url: "https://h/items".into(),
        params: vec![("q".into(), "a b".into()), ("n".into(), "it's".into())],
        headers: vec![
            header("Content-Type", "application/json"),
            header("X-Quote", "it's \"quoted\""),
        ],
        disabled_auto_headers: vec![],
        body: ResolvedBody::Raw {
            lang: RawLang::Json,
            text: r#"{"msg":"it's"}"#.into(),
        },
        settings: RequestSettings::default().effective(),
        auth: Default::default(),
    };
    let text = export::curl::render(&resolved).text;
    let (r, _) = parse(&text);
    assert_eq!(r.method, "PUT");
    assert_eq!(r.url, "https://h/items");
    assert_eq!(rows(&r.params), pairs(&[("q", "a b"), ("n", "it's")]));
    assert_eq!(
        header_rows(&r),
        pairs(&[
            ("Content-Type", "application/json"),
            ("X-Quote", "it's \"quoted\"")
        ])
    );
    assert_eq!(r.body, Body::raw(RawLang::Json, r#"{"msg":"it's"}"#));
}

#[test]
fn ac05_c_parse_returns_collection_with_one_request() {
    let (collection, _): (Collection, Vec<Diagnostic>) = match curl::parse(SAMPLE) {
        Ok(v) => v,
        Err(e) => panic!("parse failed: {}", e.code()),
    };
    assert_eq!(collection.items.len(), 1);
    let Item::Request(r) = &collection.items[0] else {
        panic!("expected a request item");
    };
    let (expected, _) = parse(SAMPLE);
    assert_eq!(r.method, expected.method);
    assert_eq!(r.url, expected.url);
    assert_eq!(rows(&r.params), rows(&expected.params));
    assert_eq!(r.body, expected.body);
}

#[test]
fn ac05_d_unsupported_option_warns() {
    let (r, warnings) = parse("curl --foo bar https://h");
    assert!(r.url.starts_with("https://h"));
    let w = warnings
        .iter()
        .find(|w| w.code == "import.curl_unsupported_option")
        .expect("unsupported option warning");
    assert_eq!(w.args.get("option").map(String::as_str), Some("--foo"));
}

#[test]
fn ac05_e_not_curl() {
    let e = curl::parse_request("wget x").unwrap_err();
    assert_eq!(e.code(), "import.curl_not_curl");
}

#[test]
fn ac05_f_unclosed_quote_has_position() {
    let e = curl::parse_request("curl 'https://h/p").unwrap_err();
    assert_eq!(e.code(), "import.curl_syntax");
    assert!(e.args().contains_key("position"), "{:?}", e.args());
}

#[test]
fn ac05_g_missing_url() {
    let e = curl::parse_request("curl -X POST -H 'A: b'").unwrap_err();
    assert_eq!(e.code(), "import.curl_missing_url");
}

#[test]
fn ac07_b_pretty_json_keeps_big_numbers() {
    let out = format::pretty_json(r#"{"n":12345678901234567890,"a":[1,2]}"#).unwrap();
    let lines: Vec<&str> = out.trim_end().lines().collect();
    assert_eq!(lines[0], "{");
    assert_eq!(lines[1], r#"  "n": 12345678901234567890,"#);
    assert!(lines[2].starts_with(r#"  "a": ["#), "{out}");
    assert!(out.contains("    1"), "{out}");
    assert_eq!(*lines.last().unwrap(), "}");
}

#[test]
fn ac07_b_pretty_json_keeps_key_order_and_duplicates() {
    let out = format::pretty_json(r#"{"z":1,"a":2,"z":3}"#).unwrap();
    let z1 = out.find(r#""z": 1"#).unwrap();
    let a = out.find(r#""a": 2"#).unwrap();
    let z3 = out.find(r#""z": 3"#).unwrap();
    assert!(z1 < a && a < z3, "{out}");
}

#[test]
fn ac07_c_pretty_xml_indents_two_spaces() {
    let out = format::pretty_xml("<a><b>1</b></a>").unwrap();
    let lines: Vec<&str> = out.trim_end().lines().collect();
    assert_eq!(lines, vec!["<a>", "  <b>1</b>", "</a>"]);
}

#[test]
fn ac07_g_invalid_json_reports_line_and_column() {
    let e = format::pretty_json("{\n\"a\":1,").unwrap_err();
    assert_eq!(e.code(), "format.json_invalid");
    let args = e.args();
    assert!(
        args.contains_key("line") && args.contains_key("column"),
        "{args:?}"
    );
}

#[test]
fn ac07_g_invalid_xml_reports_line_and_column() {
    let e = format::pretty_xml("<a><b></a>").unwrap_err();
    assert_eq!(e.code(), "format.xml_invalid");
    let args = e.args();
    assert!(
        args.contains_key("line") && args.contains_key("column"),
        "{args:?}"
    );
}

// ---------------------------------------------------------------- fixtures

struct Expected {
    method: &'static str,
    url: &'static str,
    params: &'static [(&'static str, &'static str)],
    headers: &'static [(&'static str, &'static str)],
    body: Body,
}

fn check(name: &str, input: &str, want: Expected) {
    let (r, _) = match curl::parse_request(input) {
        Ok(v) => v,
        Err(e) => panic!("{name}: {} {:?}", e.code(), e.args()),
    };
    assert_eq!(r.method, want.method, "{name}: method");
    assert_eq!(r.url, want.url, "{name}: url");
    assert_eq!(rows(&r.params), pairs(want.params), "{name}: params");
    assert_eq!(header_rows(&r), pairs(want.headers), "{name}: headers");
    assert_eq!(r.body, want.body, "{name}: body");
}

#[test]
fn ac23_c_fixture_chrome_bash() {
    check(
        "chrome bash",
        "curl 'https://api.example.com/v1/users?page=2' \\\n  -H 'accept: application/json' \\\n  -H 'accept-language: en-US,en;q=0.9' \\\n  -H 'user-agent: Mozilla/5.0'",
        Expected {
            method: "GET",
            url: "https://api.example.com/v1/users",
            params: &[("page", "2")],
            headers: &[
                ("accept", "application/json"),
                ("accept-language", "en-US,en;q=0.9"),
                ("user-agent", "Mozilla/5.0"),
            ],
            body: Body::None,
        },
    );
}

#[test]
fn ac23_c_fixture_firefox_bash() {
    check(
        "firefox bash",
        "curl 'https://api.example.com/login' -X POST -H 'Content-Type: application/json' --data-raw '{\"u\":\"a\"}'",
        Expected {
            method: "POST",
            url: "https://api.example.com/login",
            params: &[],
            headers: &[("Content-Type", "application/json")],
            body: Body::raw(RawLang::Json, "{\"u\":\"a\"}"),
        },
    );
}

#[test]
fn ac23_c_fixture_chrome_cmd() {
    check(
        "chrome cmd",
        "curl \"https://api.example.com/items\" ^\n  -X DELETE ^\n  -H \"accept: */*\"",
        Expected {
            method: "DELETE",
            url: "https://api.example.com/items",
            params: &[],
            headers: &[("accept", "*/*")],
            body: Body::None,
        },
    );
}

#[test]
fn ac23_c_fixture_multipart_form() {
    check(
        "-F",
        "curl https://h/upload -F 'name=bob' -F 'file=@data/a.png'",
        Expected {
            method: "POST",
            url: "https://h/upload",
            params: &[],
            headers: &[],
            body: Body::multipart(vec![
                MultipartPart::new("name", PartValue::text("bob")),
                MultipartPart::new("file", PartValue::file("data/a.png", None)),
            ]),
        },
    );
}

#[test]
fn ac23_c_fixture_get_with_data() {
    check(
        "-G",
        "curl -G https://h/search -d 'q=rust' -d 'n=10'",
        Expected {
            method: "GET",
            url: "https://h/search",
            params: &[("q", "rust"), ("n", "10")],
            headers: &[],
            body: Body::None,
        },
    );
}

/// D15 (M4) changes the M1 expectation: `-u a:b` is `auth: Basic a/b`, no header.
#[test]
fn ac23_c_fixture_basic_user() {
    check(
        "-u",
        "curl -u a:b https://h/",
        Expected {
            method: "GET",
            url: "https://h/",
            params: &[],
            headers: &[],
            body: Body::None,
        },
    );
    let (r, _) = parse("curl -u a:b https://h/");
    match &r.auth {
        Auth::Basic(BasicAuth {
            username, password, ..
        }) => {
            assert_eq!(username, "a");
            assert_eq!(password, "b");
        }
        other => panic!("expected Basic, got {other:?}"),
    }
}

#[test]
fn ac23_c_fixture_ansi_c_quoting() {
    check(
        "$'…'",
        "curl https://h/p -H $'X-Note: it\\'s\\tok'",
        Expected {
            method: "GET",
            url: "https://h/p",
            params: &[],
            headers: &[("X-Note", "it's\tok")],
            body: Body::None,
        },
    );
}

#[test]
fn ac23_c_fixture_data_urlencode() {
    check(
        "--data-urlencode",
        "curl https://h/f --data-urlencode 'q=a b&c'",
        Expected {
            method: "POST",
            url: "https://h/f",
            params: &[],
            headers: &[],
            body: Body::form_urlencoded(vec![KeyValue::new("q", "a b&c")]),
        },
    );
}

#[test]
fn ac23_c_fixture_cookie() {
    check(
        "-b",
        "curl https://h/ -b 'sid=1; theme=dark'",
        Expected {
            method: "GET",
            url: "https://h/",
            params: &[],
            headers: &[("Cookie", "sid=1; theme=dark")],
            body: Body::None,
        },
    );
}

#[test]
fn ac23_c_fixture_compressed() {
    let input = "curl https://h/ --compressed";
    check(
        "--compressed",
        input,
        Expected {
            method: "GET",
            url: "https://h/",
            params: &[],
            headers: &[],
            body: Body::None,
        },
    );
    let (_, warnings) = parse(input);
    assert!(warnings.is_empty(), "{warnings:?}");
}

#[test]
fn ac23_c_parse_signature_is_collection_and_diagnostics() {
    type Parse<E> = fn(&str) -> Result<(Collection, Vec<Diagnostic>), E>;
    let typed: Parse<_> = curl::parse;
    assert!(typed("curl https://h/").is_ok());
}

#[test]
fn ac23_d_backslash_crlf_continuation() {
    let (r, _) = parse("curl https://h/a \\\r\n  -H 'X-A: 1' \\\r\n  -H 'X-B: 2'");
    assert_eq!(r.url, "https://h/a");
    assert_eq!(header_rows(&r), pairs(&[("X-A", "1"), ("X-B", "2")]));
}

#[test]
fn ac23_d_cmd_caret_continuation() {
    let (r, _) = parse("curl \"https://h/a\" ^\r\n  -H \"X-A: 1\" ^\n  -H \"X-B: 2\"");
    assert_eq!(r.url, "https://h/a");
    assert_eq!(header_rows(&r), pairs(&[("X-A", "1"), ("X-B", "2")]));
}
