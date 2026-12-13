//! AC-08.a–d: the pure cURL renderer `export::curl::render` — HEAD as `-I`, form keys
//! encoded, Digest/SigV4/redirect/proxy flags with secrets as `***`, and a round trip
//! through `curl::parse_request` for every golden case but HEAD.

use sendrook_import::{curl, export};
use sendrook_model::{
    Body, PartValue, Request, ResolvedBody, ResolvedPartValue, ResolvedRequest, WireAuth,
};

use crate::common::cases;
use crate::helpers::*;

fn render(r: &ResolvedRequest) -> String {
    export::curl::render(r).text
}

fn tokens(text: &str) -> Vec<String> {
    squash(text).split(' ').map(str::to_string).collect()
}

#[test]
fn ac08_a_head_is_dash_i_and_get_with_body_keeps_x_get() {
    let text = render(&resolved("HEAD", "https://x.test/h"));
    assert!(tokens(&text).contains(&"-I".to_string()), "{text}");
    assert!(!squash(&text).contains("-X HEAD"), "{text}");

    let mut get = resolved("GET", "https://x.test/g");
    get.body = raw_text("q");
    let text = render(&get);
    assert!(squash(&text).contains("-X GET"), "{text}");
}

#[test]
fn ac08_b_form_keys_and_values_percent_encoded() {
    let mut r = resolved("POST", "https://x.test/f");
    r.body = form(&[("a&b", "1"), ("x y", "2")]);
    let text = render(&r);
    assert!(text.contains("--data-raw"), "{text}");
    assert!(text.contains("a%26b=1"), "{text}");
    assert!(text.contains("x%20y=2"), "{text}");
    assert!(!text.contains("a&b="), "{text}");
}

#[test]
fn ac08_c_digest_sigv4_redirects_and_proxy_flags_mask_secrets() {
    let mut r = resolved("GET", "https://x.test/d");
    r.auth = WireAuth::Digest {
        username: "alice".into(),
        password: "digest-pw-9".into(),
        algorithm: None,
        qop: None,
    };
    let text = squash(&render(&r));
    assert!(text.contains("--digest"), "{text}");
    assert!(text.contains("-u 'alice:***'"), "{text}");
    assert!(!text.contains("digest-pw-9"), "{text}");

    let mut r = resolved("GET", "https://x.test/s");
    r.auth = WireAuth::AwsSigV4 {
        access_key: "AKID".into(),
        secret_key: "sigv4-secret-9".into(),
        session_token: Some("session-tok-9".into()),
        region: "eu-west-1".into(),
        service: "s3".into(),
        add_to: sendrook_model::AuthPlacement::Header,
    };
    let text = squash(&render(&r));
    assert!(
        text.contains("--aws-sigv4 'aws:amz:eu-west-1:s3'"),
        "{text}"
    );
    assert!(text.contains("-u 'AKID:***'"), "{text}");
    assert!(
        !text.contains("sigv4-secret-9") && !text.contains("session-tok-9"),
        "{text}"
    );

    let mut r = resolved("GET", "https://x.test/r");
    r.settings.follow_redirects = true;
    r.settings.max_redirects = 3;
    let t = tokens(&render(&r));
    assert!(t.contains(&"-L".to_string()), "{t:?}");
    assert!(squash(&render(&r)).contains("--max-redirs 3"), "{t:?}");

    let mut r = resolved("GET", "https://x.test/p");
    r.settings.proxy = Some("http://user:proxy-pw-9@proxy:8080".into());
    let text = squash(&render(&r));
    assert!(text.contains("-x 'http://user:***@proxy:8080'"), "{text}");
    assert!(!text.contains("proxy-pw-9"), "{text}");
}

/// The body as comparable data: form pairs (raw text decoded as a form when the other
/// side is a form), raw text, multipart `(name, text-or-path)` or a binary path.
#[derive(Debug, PartialEq)]
enum Shape {
    None,
    Text(String),
    Form(Vec<(String, String)>),
    Parts(Vec<(String, String)>),
    File(String),
}

fn pct_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("zz");
                match u8::from_str_radix(hex, 16) {
                    Ok(b) => {
                        out.push(b);
                        i += 3;
                    }
                    Err(_) => {
                        out.push(b'%');
                        i += 1;
                    }
                }
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8(out).unwrap()
}

fn decode_form(text: &str) -> Vec<(String, String)> {
    text.split('&')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let (k, v) = p.split_once('=').unwrap_or((p, ""));
            (pct_decode(k), pct_decode(v))
        })
        .collect()
}

fn resolved_shape(b: &ResolvedBody) -> Shape {
    match b {
        ResolvedBody::None => Shape::None,
        ResolvedBody::Raw { text, .. } => Shape::Text(text.clone()),
        ResolvedBody::FormUrlencoded(pairs) => Shape::Form(pairs.clone()),
        ResolvedBody::Multipart(parts) => Shape::Parts(
            parts
                .iter()
                .map(|p| {
                    let v = match &p.value {
                        ResolvedPartValue::Text(t) => t.clone(),
                        ResolvedPartValue::File { path, .. } => path.display().to_string(),
                    };
                    (p.name.clone(), v)
                })
                .collect(),
        ),
        ResolvedBody::Binary(path) => Shape::File(path.display().to_string()),
    }
}

fn parsed_shape(b: &Body, like: &Shape) -> Shape {
    match b {
        Body::None | Body::Graphql { .. } => Shape::None,
        Body::Raw { text, .. } if matches!(like, Shape::Form(_)) => Shape::Form(decode_form(text)),
        Body::Raw { text, .. } => Shape::Text(text.clone()),
        Body::FormUrlencoded { fields, .. } => Shape::Form(
            fields
                .iter()
                .map(|f| (f.key.clone(), f.value.clone()))
                .collect(),
        ),
        Body::Multipart { parts, .. } => Shape::Parts(
            parts
                .iter()
                .map(|p| {
                    let v = match &p.value {
                        PartValue::Text { value, .. } => value.clone(),
                        PartValue::File { path, .. } => path.clone(),
                    };
                    (p.name.clone(), v)
                })
                .collect(),
        ),
        Body::Binary { path, .. } => Shape::File(path.clone()),
    }
}

fn enabled_pairs(rows: &[sendrook_model::KeyValue]) -> Vec<(String, String)> {
    rows.iter()
        .filter(|r| r.enabled)
        .map(|r| (r.key.clone(), r.value.clone()))
        .collect()
}

#[test]
fn ac08_d_every_golden_case_but_head_round_trips() {
    let all = cases(root_path());
    let names: Vec<&str> = all.iter().map(|(n, _)| *n).collect();
    for want in [
        "get",
        "json_post",
        "form_dup_keys",
        "multipart_file",
        "binary",
        "unicode_quotes",
        "head",
    ] {
        assert!(
            names.contains(&want),
            "common::cases lacks {want}: {names:?}"
        );
    }
    for (name, r) in all.iter().filter(|(n, _)| *n != "head") {
        let text = render(r);
        let (back, _): (Request, _) =
            curl::parse_request(&text).unwrap_or_else(|e| panic!("{name}: {e:?} parsing\n{text}"));
        assert_eq!(back.method, r.method, "{name}: method\n{text}");
        assert_eq!(back.url, r.url, "{name}: url\n{text}");
        assert_eq!(
            enabled_pairs(&back.params),
            r.params,
            "{name}: params\n{text}"
        );
        let headers: Vec<(String, String)> = r
            .headers
            .iter()
            .map(|h| (h.name.clone(), h.value.clone()))
            .collect();
        assert_eq!(
            enabled_pairs(&back.headers),
            headers,
            "{name}: headers\n{text}"
        );
        let want = resolved_shape(&r.body);
        assert_eq!(
            parsed_shape(&back.body, &want),
            want,
            "{name}: body\n{text}"
        );
    }
}
