//! Requests → curl command lines (`export::curl`).

mod common;

use std::path::Path;

use sendrook_import::{curl, export};
use sendrook_model::{
    Body, HeaderOrigin, KeyValue, Request, ResolvedBody, ResolvedHeader, ResolvedRequest,
};

const SAMPLE: &str =
    r#"curl 'https://h/p?x=1' -X POST -H 'Content-Type: application/json' --data-raw '{"a":1}' -k"#;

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

fn render(req: &ResolvedRequest) -> String {
    export::curl::render(req).text
}

fn assert_same_wire_shape(a: &Request, b: &Request) {
    assert_eq!(a.method, b.method);
    assert_eq!(a.url, b.url);
    assert_eq!(a.params, b.params);
    assert_eq!(a.headers, b.headers);
    assert_eq!(a.body, b.body);
}

#[test]
fn ac_05_c_export_round_trips() {
    let (req, _) = curl::parse_request(SAMPLE).unwrap();
    let (again, _) = curl::parse_request(&render(&resolve(&req))).unwrap();
    assert_same_wire_shape(&req, &again);
}

#[test]
fn export_quotes_single_quotes_posix_style() {
    let (req, _) =
        curl::parse_request(r#"curl 'https://h/p' -H 'X-Note: it'\''s' --data-raw 'it'\''s'"#)
            .unwrap();
    let exported = render(&resolve(&req));
    assert!(exported.contains(r#"'\''"#), "{exported}");
    let (again, _) = curl::parse_request(&exported).unwrap();
    assert_same_wire_shape(&req, &again);
}

/// The sample requests curl carries as plain text keep method, URL, params, headers
/// and body through export → import.
#[test]
fn text_cases_round_trip_through_parse() {
    let cases = common::cases(Path::new("/tmp"));
    for name in [
        "get",
        "json_post",
        "form_dup_keys",
        "unicode_quotes",
        "head",
    ] {
        let (_, case) = cases
            .iter()
            .find(|(n, _)| *n == name)
            .unwrap_or_else(|| panic!("case {name}"));
        let text = render(case);
        let (parsed, _) =
            curl::parse_request(&text).unwrap_or_else(|e| panic!("{name}: {e:?}\n{text}"));
        let back = resolve(&parsed);
        assert_eq!(back.method, case.method, "{name}");
        assert_eq!(back.url, case.url, "{name}");
        assert_eq!(back.params, case.params, "{name}");
        let headers = |r: &ResolvedRequest| {
            (r.headers.iter())
                .map(|h| (h.name.clone(), h.value.clone()))
                .collect::<Vec<_>>()
        };
        assert_eq!(headers(&back), headers(case), "{name}");
        match (&back.body, &case.body) {
            (ResolvedBody::Raw { text: a, .. }, ResolvedBody::Raw { text: b, .. }) => {
                assert_eq!(a, b, "{name}");
            }
            (a, b) => assert_eq!(a, b, "{name}"),
        }
    }
}
