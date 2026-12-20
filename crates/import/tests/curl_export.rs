//! Requests → curl command lines (`export::curl`).

use crate::common;

use std::path::Path;

use sendrook_import::{curl, export};
use sendrook_model::{
    AuthPlacement, Body, HeaderOrigin, KeyValue, PartValue, RawLang, Request, RequestSettings,
    ResolvedBody, ResolvedHeader, ResolvedPartValue, ResolvedRequest, WireAuth,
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

// ---- shell words of the exported command (POSIX quoting, line continuations) ----

fn words(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur: Option<String> = None;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\'' => {
                let w = cur.get_or_insert_with(String::new);
                for c in chars.by_ref() {
                    if c == '\'' {
                        break;
                    }
                    w.push(c);
                }
            }
            '"' => {
                let w = cur.get_or_insert_with(String::new);
                while let Some(c) = chars.next() {
                    match c {
                        '"' => break,
                        '\\' if matches!(chars.peek(), Some('"' | '\\' | '$' | '`')) => {
                            w.push(chars.next().unwrap());
                        }
                        '\\' if chars.peek() == Some(&'\n') => {
                            chars.next();
                        }
                        c => w.push(c),
                    }
                }
            }
            '\\' => match chars.next() {
                Some('\n') | None => {}
                Some(c) => cur.get_or_insert_with(String::new).push(c),
            },
            c if c.is_whitespace() => out.extend(cur.take()),
            c => cur.get_or_insert_with(String::new).push(c),
        }
    }
    out.extend(cur);
    out
}

/// Values following each occurrence of `flag`.
fn values_of<'a>(words: &'a [String], flag: &str) -> Vec<&'a str> {
    words
        .windows(2)
        .filter(|w| w[0] == flag)
        .map(|w| w[1].as_str())
        .collect()
}

fn base(method: &str, url: &str, body: ResolvedBody) -> ResolvedRequest {
    ResolvedRequest {
        method: method.into(),
        url: url.into(),
        params: vec![],
        headers: vec![],
        disabled_auto_headers: vec![],
        body,
        settings: RequestSettings::default().effective(),
        auth: WireAuth::None,
    }
}

// ---- AC-08.a ----

/// AC-08.a: "HEAD → có `-I`, không có `-X HEAD`".
#[test]
fn ac_08_a_head_uses_dash_i_not_x_head() {
    let text = render(&base("HEAD", "https://h/health", ResolvedBody::None));
    let w = words(&text);
    assert!(w.iter().any(|w| w == "-I"), "no -I:\n{text}");
    assert!(
        !values_of(&w, "-X").contains(&"HEAD"),
        "-X HEAD present:\n{text}"
    );
}

/// AC-08.a: "GET có body → giữ `-X GET`".
#[test]
fn ac_08_a_get_with_body_keeps_x_get() {
    let body = ResolvedBody::Raw {
        lang: RawLang::Json,
        text: r#"{"q":1}"#.into(),
    };
    let text = render(&base("GET", "https://h/search", body));
    assert!(
        values_of(&words(&text), "-X").contains(&"GET"),
        "no -X GET:\n{text}"
    );
}

// ---- AC-08.b ----

/// AC-08.b: form `[("a&b","1"), ("x y","2")]` → payload `--data-raw` chứa `a%26b=1` và
/// `x%20y=2`, không còn `a&b=` chưa mã hoá.
#[test]
fn ac_08_b_edge_form_key_and_value_percent_encoded_in_data_raw() {
    let body =
        ResolvedBody::FormUrlencoded(vec![("a&b".into(), "1".into()), ("x y".into(), "2".into())]);
    let text = render(&base("POST", "https://h/form", body));
    let w = words(&text);
    let payload = values_of(&w, "--data-raw");
    for want in ["a%26b=1", "x%20y=2"] {
        assert!(
            payload.iter().any(|p| p.contains(want)),
            "no --data-raw containing {want}:\n{text}"
        );
    }
    assert!(!text.contains("a&b="), "unencoded key a&b= left:\n{text}");
}

// ---- AC-08.c ----

/// AC-08.c: "Digest → `--digest -u 'alice:***'`"; the password is never printed.
#[test]
fn ac_08_c_digest_flag_and_masked_password() {
    let mut req = base("GET", "https://h/secure", ResolvedBody::None);
    req.auth = WireAuth::Digest {
        username: "alice".into(),
        password: "s3cret".into(),
        algorithm: None,
        qop: None,
    };
    let text = render(&req);
    let w = words(&text);
    assert!(w.iter().any(|w| w == "--digest"), "no --digest:\n{text}");
    assert!(
        values_of(&w, "-u").contains(&"alice:***"),
        "no -u alice:***:\n{text}"
    );
    assert!(!text.contains("s3cret"), "password leaked:\n{text}");
}

/// AC-08.c: "AWS SigV4 → `--aws-sigv4 'aws:amz:eu-west-1:s3' -u 'AKID:***'`"; the secret key
/// and session token are never printed.
#[test]
fn ac_08_c_sigv4_flag_and_masked_secret_key() {
    let mut req = base("GET", "https://b.s3.amazonaws.com/k", ResolvedBody::None);
    req.auth = WireAuth::AwsSigV4 {
        access_key: "AKID".into(),
        secret_key: "wJalrSECRETKEY".into(),
        session_token: Some("SESSIONtok42".into()),
        region: "eu-west-1".into(),
        service: "s3".into(),
        add_to: AuthPlacement::Header,
    };
    let text = render(&req);
    let w = words(&text);
    assert!(
        values_of(&w, "--aws-sigv4").contains(&"aws:amz:eu-west-1:s3"),
        "no --aws-sigv4 aws:amz:eu-west-1:s3:\n{text}"
    );
    assert!(
        values_of(&w, "-u").contains(&"AKID:***"),
        "no -u AKID:***:\n{text}"
    );
    for secret in ["wJalrSECRETKEY", "SESSIONtok42"] {
        assert!(!text.contains(secret), "{secret} leaked:\n{text}");
    }
}

/// AC-08.c: "follow + `max_redirects: 3` → `-L --max-redirs 3`".
#[test]
fn ac_08_c_follow_with_max_redirects_flags() {
    let mut req = base("GET", "https://h/r", ResolvedBody::None);
    req.settings.follow_redirects = true;
    req.settings.max_redirects = 3;
    let text = render(&req);
    let w = words(&text);
    assert!(w.iter().any(|w| w == "-L"), "no -L:\n{text}");
    assert!(
        values_of(&w, "--max-redirs").contains(&"3"),
        "no --max-redirs 3:\n{text}"
    );
}

/// AC-08.c: "proxy có mật khẩu → `-x 'http://user:***@proxy:8080'`".
#[test]
fn ac_08_c_proxy_password_masked() {
    let mut req = base("GET", "https://h/p", ResolvedBody::None);
    req.settings.proxy = Some("http://user:pr0xyPw@proxy:8080".into());
    let text = render(&req);
    assert!(
        values_of(&words(&text), "-x").contains(&"http://user:***@proxy:8080"),
        "no -x http://user:***@proxy:8080:\n{text}"
    );
    assert!(!text.contains("pr0xyPw"), "proxy password leaked:\n{text}");
}

// ---- AC-08.d ----

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' if i + 2 < b.len() => {
                let hex = std::str::from_utf8(&b[i + 1..i + 3]).unwrap();
                out.push(u8::from_str_radix(hex, 16).unwrap());
                i += 3;
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8(out).unwrap()
}

/// `fields` as the form a parsed body sends: its own fields, or the pairs a raw
/// `application/x-www-form-urlencoded` payload decodes to.
fn form_pairs(body: &Body) -> Option<Vec<(String, String)>> {
    match body {
        Body::FormUrlencoded { fields, .. } => Some(
            (fields.iter())
                .filter(|f| f.enabled)
                .map(|f| (f.key.clone(), f.value.clone()))
                .collect(),
        ),
        Body::Raw { text, .. } => Some(
            text.split('&')
                .map(|pair| {
                    let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
                    (percent_decode(k), percent_decode(v))
                })
                .collect(),
        ),
        _ => None,
    }
}

fn assert_same_body(name: &str, parsed: &Body, case: &ResolvedBody) {
    match (case, parsed) {
        (ResolvedBody::None, Body::None) => {}
        (ResolvedBody::Raw { text: want, .. }, Body::Raw { text, .. }) => {
            assert_eq!(text, want, "{name}");
        }
        (ResolvedBody::FormUrlencoded(want), body) => {
            assert_eq!(form_pairs(body).as_ref(), Some(want), "{name}: {body:?}");
        }
        (ResolvedBody::Multipart(want), Body::Multipart { parts, .. }) => {
            assert_eq!(parts.len(), want.len(), "{name}: {parts:?}");
            for (got, want) in parts.iter().zip(want) {
                assert_eq!(got.name, want.name, "{name}");
                match (&want.value, &got.value) {
                    (ResolvedPartValue::Text(w), PartValue::Text { value, .. }) => {
                        assert_eq!(value, w, "{name}");
                    }
                    (
                        ResolvedPartValue::File {
                            path: wp,
                            content_type: wct,
                            ..
                        },
                        PartValue::File {
                            path, content_type, ..
                        },
                    ) => {
                        assert_eq!(Path::new(path), wp.as_path(), "{name}");
                        assert_eq!(content_type, wct, "{name}");
                    }
                    (w, g) => panic!("{name}: part {g:?} != {w:?}"),
                }
            }
        }
        (ResolvedBody::Binary(want), Body::Binary { path, .. }) => {
            assert_eq!(Path::new(path), want.as_path(), "{name}");
        }
        (want, got) => panic!("{name}: body {got:?} != {want:?}"),
    }
}

/// AC-08.d: "mỗi ca golden (trừ HEAD) `curl::parse_request(export::curl::render(r).text)` cho
/// cùng method/URL/params/header/body". A form body may come back as its encoded payload; a
/// form without a Content-Type comes back with none or `application/x-www-form-urlencoded`.
#[test]
fn ac_08_d_golden_cases_round_trip_through_parse() {
    for (name, case) in common::cases(Path::new("/tmp/sendrook-t7")) {
        if case.method == "HEAD" {
            continue;
        }
        let text = render(&case);
        let (parsed, _) =
            curl::parse_request(&text).unwrap_or_else(|e| panic!("{name}: {e:?}\n{text}"));
        assert_eq!(parsed.method, case.method, "{name}\n{text}");
        assert_eq!(parsed.url, case.url, "{name}\n{text}");
        let params: Vec<(String, String)> = (parsed.params.iter())
            .filter(|p| p.enabled)
            .map(|p| (p.key.clone(), p.value.clone()))
            .collect();
        assert_eq!(params, case.params, "{name}\n{text}");

        let is_ct = |n: &str| n.eq_ignore_ascii_case("content-type");
        let got: Vec<(String, String)> = (parsed.headers.iter())
            .filter(|h| h.enabled)
            .map(|h| (h.key.clone(), h.value.clone()))
            .collect();
        let want: Vec<(String, String)> = (case.headers.iter())
            .map(|h| (h.name.clone(), h.value.clone()))
            .collect();
        let without_ct = |v: &[(String, String)]| {
            v.iter()
                .filter(|(n, _)| !is_ct(n))
                .cloned()
                .collect::<Vec<_>>()
        };
        assert_eq!(without_ct(&got), without_ct(&want), "{name}\n{text}");
        let ct = |v: &[(String, String)]| {
            v.iter()
                .filter(|(n, _)| is_ct(n))
                .map(|(_, v)| v.clone())
                .collect::<Vec<_>>()
        };
        let want_ct = ct(&want);
        let got_ct = ct(&got);
        if want_ct.is_empty() && matches!(case.body, ResolvedBody::FormUrlencoded(_)) {
            assert!(
                got_ct.is_empty() || got_ct == ["application/x-www-form-urlencoded"],
                "{name}: {got_ct:?}\n{text}"
            );
        } else {
            assert_eq!(got_ct, want_ct, "{name}\n{text}");
        }

        assert_same_body(name, &parsed.body, &case.body);
    }
}
