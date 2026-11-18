//! AC-12.f — OAuth 1.0a signing (RFC 5849 §1.2, §3.4.1).

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use sendrook_auth::oauth1::{OAuth1Input, base_string, sign};
use sendrook_model::{OAuth1Method, OAuth1Placement};
use url::Url;

const RFC_BASE_STRING: &str = "GET&http%3A%2F%2Fphotos.example.net%2Fphotos&file%3Dvacation.jpg%26oauth_consumer_key%3Ddpf43f3p2l4k3l03%26oauth_nonce%3DchapoH%26oauth_signature_method%3DHMAC-SHA1%26oauth_timestamp%3D137131202%26oauth_token%3Dnnch734d00sl2jdk%26size%3Doriginal";
const RFC_SIGNATURE: &str = "MdpQcU8iPSUjWoN/UDMsK2sui9I=";

fn at(secs: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(secs)
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

fn rfc_input(add_to: OAuth1Placement) -> OAuth1Input {
    OAuth1Input {
        method: "GET".to_owned(),
        url: Url::parse("http://photos.example.net/photos?file=vacation.jpg&size=original")
            .expect("url"),
        form: Vec::new(),
        consumer_key: "dpf43f3p2l4k3l03".to_owned(),
        consumer_secret: "kd94hf93k423kf44".to_owned(),
        token: Some("nnch734d00sl2jdk".to_owned()),
        token_secret: Some("pfkkdhi9sl3r4s00".to_owned()),
        method_sig: OAuth1Method::HmacSha1,
        callback: None,
        verifier: None,
        realm: None,
        add_to,
    }
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).expect("hex");
            out.push(u8::from_str_radix(hex, 16).expect("hex digit"));
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).expect("utf8")
}

/// `Authorization: OAuth k="v", …` → decoded pairs.
fn header_params(header: &str) -> Vec<(String, String)> {
    let rest = header.strip_prefix("OAuth ").expect("OAuth scheme");
    rest.split(',')
        .map(|p| {
            let (k, v) = p.trim().split_once('=').expect("k=v");
            let v = v
                .strip_prefix('"')
                .and_then(|v| v.strip_suffix('"'))
                .expect("quoted value");
            (k.to_owned(), percent_decode(v))
        })
        .collect()
}

fn get<'a>(list: &'a [(String, String)], key: &str) -> Option<&'a str> {
    list.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
}

fn assert_rfc_oauth_params(params: &[(String, String)], signature: &str) {
    assert_eq!(get(params, "oauth_consumer_key"), Some("dpf43f3p2l4k3l03"));
    assert_eq!(get(params, "oauth_token"), Some("nnch734d00sl2jdk"));
    assert_eq!(get(params, "oauth_signature_method"), Some("HMAC-SHA1"));
    assert_eq!(get(params, "oauth_timestamp"), Some("137131202"));
    assert_eq!(get(params, "oauth_nonce"), Some("chapoH"));
    assert_eq!(get(params, "oauth_signature"), Some(signature));
    assert_eq!(get(params, "oauth_version"), None);
}

#[test]
fn ac12_f_rfc5849_1_2_base_string() {
    // URL without query: query params are passed only via `params`.
    let url = Url::parse("http://photos.example.net/photos").expect("url");
    let params = pairs(&[
        ("file", "vacation.jpg"),
        ("size", "original"),
        ("oauth_consumer_key", "dpf43f3p2l4k3l03"),
        ("oauth_token", "nnch734d00sl2jdk"),
        ("oauth_signature_method", "HMAC-SHA1"),
        ("oauth_timestamp", "137131202"),
        ("oauth_nonce", "chapoH"),
    ]);
    assert_eq!(base_string("GET", &url, &params), RFC_BASE_STRING);
}

#[test]
fn ac12_f_rfc5849_1_2_hmac_sha1_header() {
    let cfg = OAuth1Input {
        realm: Some("Photos".to_owned()),
        ..rfc_input(OAuth1Placement::Header)
    };
    let out = sign(&cfg, at(137_131_202), "chapoH").expect("sign");
    let header = out.header.expect("Authorization header");
    assert!(
        header.contains("oauth_signature=\"MdpQcU8iPSUjWoN%2FUDMsK2sui9I%3D\""),
        "signature percent-encoded in header: {header}"
    );
    let params = header_params(&header);
    assert_rfc_oauth_params(&params, RFC_SIGNATURE);
    assert_eq!(get(&params, "realm"), Some("Photos"));
    assert!(out.query.is_empty());
    assert!(out.form.is_empty());
}

#[test]
fn ac12_f_placement_query_and_body() {
    let out = sign(
        &rfc_input(OAuth1Placement::Query),
        at(137_131_202),
        "chapoH",
    )
    .expect("sign");
    assert_eq!(out.header, None);
    assert_rfc_oauth_params(&out.query, RFC_SIGNATURE);
    assert!(out.form.is_empty());

    let out = sign(&rfc_input(OAuth1Placement::Body), at(137_131_202), "chapoH").expect("sign");
    assert_eq!(out.header, None);
    assert!(out.query.is_empty());
    assert_rfc_oauth_params(&out.form, RFC_SIGNATURE);
}

#[test]
fn ac12_f_rfc5849_3_4_1_1_form_and_query_params_signed() {
    let url =
        Url::parse("http://example.com/request?b5=%3D%253D&a3=a&c%40=&a2=r%20b").expect("url");
    let form = pairs(&[("c2", ""), ("a3", "2 q")]);
    let expected = "POST&http%3A%2F%2Fexample.com%2Frequest&a2%3Dr%2520b%26a3%3D2%2520q%26a3%3Da%26b5%3D%253D%25253D%26c%2540%3D%26c2%3D%26oauth_consumer_key%3D9djdj82h48djs9d2%26oauth_nonce%3D7d8f3e4a%26oauth_signature_method%3DHMAC-SHA1%26oauth_timestamp%3D137131201%26oauth_token%3Dkkk9d7dh3k39sjv7";

    let mut params = pairs(&[("b5", "=%3D"), ("a3", "a"), ("c@", ""), ("a2", "r b")]);
    params.extend(form.clone());
    params.extend(pairs(&[
        ("oauth_consumer_key", "9djdj82h48djs9d2"),
        ("oauth_token", "kkk9d7dh3k39sjv7"),
        ("oauth_signature_method", "HMAC-SHA1"),
        ("oauth_timestamp", "137131201"),
        ("oauth_nonce", "7d8f3e4a"),
    ]));
    let bare = Url::parse("http://example.com/request").expect("url");
    assert_eq!(base_string("POST", &bare, &params), expected);

    let cfg = OAuth1Input {
        method: "POST".to_owned(),
        url,
        form,
        consumer_key: "9djdj82h48djs9d2".to_owned(),
        consumer_secret: "c secret".to_owned(),
        token: Some("kkk9d7dh3k39sjv7".to_owned()),
        token_secret: Some("t&secret".to_owned()),
        realm: Some("Example".to_owned()),
        ..rfc_input(OAuth1Placement::Header)
    };
    let out = sign(&cfg, at(137_131_201), "7d8f3e4a").expect("sign");
    let key = ring::hmac::Key::new(
        ring::hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY,
        b"c%20secret&t%26secret",
    );
    let want = STANDARD.encode(ring::hmac::sign(&key, expected.as_bytes()).as_ref());
    let params = header_params(&out.header.expect("header"));
    assert_eq!(get(&params, "oauth_signature"), Some(want.as_str()));
}

#[test]
fn ac12_f_base_string_uri_normalized() {
    let url = Url::parse("http://EXAMPLE.COM:80/r%20v/X").expect("url");
    let base = base_string("GET", &url, &pairs(&[("id", "123")]));
    assert_eq!(base, "GET&http%3A%2F%2Fexample.com%2Fr%2520v%2FX&id%3D123");

    let url = Url::parse("https://www.example.net:8080/").expect("url");
    let base = base_string("GET", &url, &pairs(&[("q", "1")]));
    assert_eq!(base, "GET&https%3A%2F%2Fwww.example.net%3A8080%2F&q%3D1");
}

#[test]
fn ac12_f_plaintext_signature_is_encoded_secrets() {
    let cfg = OAuth1Input {
        method_sig: OAuth1Method::Plaintext,
        ..rfc_input(OAuth1Placement::Query)
    };
    let out = sign(&cfg, at(137_131_202), "chapoH").expect("sign");
    assert_eq!(get(&out.query, "oauth_signature_method"), Some("PLAINTEXT"));
    assert_eq!(
        get(&out.query, "oauth_signature"),
        Some("kd94hf93k423kf44&pfkkdhi9sl3r4s00")
    );

    let cfg = OAuth1Input {
        method_sig: OAuth1Method::Plaintext,
        consumer_secret: "a b&c".to_owned(),
        token: None,
        token_secret: None,
        ..rfc_input(OAuth1Placement::Query)
    };
    let out = sign(&cfg, at(137_131_202), "chapoH").expect("sign");
    assert_eq!(get(&out.query, "oauth_signature"), Some("a%20b%26c&"));
}

#[test]
fn ac12_f_callback_and_verifier_are_sent() {
    let cfg = OAuth1Input {
        callback: Some("http://printer.example.com/ready".to_owned()),
        verifier: Some("hfdp7dh39dks9884".to_owned()),
        ..rfc_input(OAuth1Placement::Query)
    };
    let out = sign(&cfg, at(137_131_202), "chapoH").expect("sign");
    assert_eq!(
        get(&out.query, "oauth_callback"),
        Some("http://printer.example.com/ready")
    );
    assert_eq!(get(&out.query, "oauth_verifier"), Some("hfdp7dh39dks9884"));
    // Signed parameters changed → signature differs from the RFC one.
    assert_ne!(get(&out.query, "oauth_signature"), Some(RFC_SIGNATURE));
}
