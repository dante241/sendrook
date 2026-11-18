//! AC-12.f (OAuth 1.0a), AC-12.g (PKCE), AC-12.h (OAuth 2.0 sans-IO).

use std::time::Duration;

use ring::hmac;
use sendrook_auth::oauth1::{self, OAuth1Input, OAuth1Output};
use sendrook_auth::oauth2::{self, PollOutcome};
use sendrook_auth::pkce;
use sendrook_model::{OAuth1Method, OAuth1Placement};
use url::Url;

use crate::common::{at, b64, header_params, param, pct_decode};

const PHOTOS: &str = "http://photos.example.net/photos?file=vacation.jpg&size=original";

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

#[test]
fn ac12_f_rfc5849_base_string_and_hmac_sha1_signature() {
    let url = Url::parse(PHOTOS).unwrap();
    let params = pairs(&[
        ("file", "vacation.jpg"),
        ("size", "original"),
        ("oauth_consumer_key", "dpf43f3p2l4k3l03"),
        ("oauth_token", "nnch734d00sl2jdk"),
        ("oauth_signature_method", "HMAC-SHA1"),
        ("oauth_timestamp", "137131202"),
        ("oauth_nonce", "chapoH"),
    ]);
    let base = oauth1::base_string("GET", &url, &params);
    assert_eq!(
        base,
        "GET&http%3A%2F%2Fphotos.example.net%2Fphotos&file%3Dvacation.jpg%26oauth_consumer_key%3Ddpf43f3p2l4k3l03%26oauth_nonce%3DchapoH%26oauth_signature_method%3DHMAC-SHA1%26oauth_timestamp%3D137131202%26oauth_token%3Dnnch734d00sl2jdk%26size%3Doriginal"
    );
    let key = hmac::Key::new(
        hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY,
        b"kd94hf93k423kf44&pfkkdhi9sl3r4s00",
    );
    assert_eq!(
        b64(hmac::sign(&key, base.as_bytes()).as_ref()),
        "MdpQcU8iPSUjWoN/UDMsK2sui9I="
    );
}

fn photos(method_sig: OAuth1Method, add_to: OAuth1Placement) -> OAuth1Input {
    OAuth1Input {
        method: "GET".into(),
        url: Url::parse(PHOTOS).unwrap(),
        form: vec![],
        consumer_key: "dpf43f3p2l4k3l03".into(),
        consumer_secret: "kd94hf93k423kf44".into(),
        token: Some("nnch734d00sl2jdk".into()),
        token_secret: Some("pfkkdhi9sl3r4s00".into()),
        method_sig,
        callback: None,
        verifier: None,
        realm: None,
        add_to,
    }
}

/// Decoded `oauth_*` pairs of an output, wherever they were placed.
fn oauth_params(out: &OAuth1Output) -> Vec<(String, String)> {
    if let Some(h) = &out.header {
        assert!(h.starts_with("OAuth "), "{h}");
        return header_params(h)
            .into_iter()
            .map(|(k, v)| (k, pct_decode(&v)))
            .collect();
    }
    if !out.query.is_empty() {
        return out.query.clone();
    }
    out.form.clone()
}

#[test]
fn ac12_f_sign_header_signature_matches_its_own_base_string() {
    let out = oauth1::sign(
        &photos(OAuth1Method::HmacSha1, OAuth1Placement::Header),
        at(137_131_202),
        "chapoH",
    )
    .unwrap();
    let p = oauth_params(&out);
    assert_eq!(param(&p, "oauth_consumer_key"), Some("dpf43f3p2l4k3l03"));
    assert_eq!(param(&p, "oauth_token"), Some("nnch734d00sl2jdk"));
    assert_eq!(param(&p, "oauth_nonce"), Some("chapoH"));
    assert_eq!(param(&p, "oauth_timestamp"), Some("137131202"));
    assert_eq!(param(&p, "oauth_signature_method"), Some("HMAC-SHA1"));
    let sig = param(&p, "oauth_signature").unwrap().to_string();

    let mut signed: Vec<(String, String)> =
        pairs(&[("file", "vacation.jpg"), ("size", "original")]);
    signed.extend(
        p.iter()
            .filter(|(k, _)| k != "oauth_signature" && k != "realm")
            .cloned(),
    );
    let base = oauth1::base_string("GET", &Url::parse(PHOTOS).unwrap(), &signed);
    let key = hmac::Key::new(
        hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY,
        b"kd94hf93k423kf44&pfkkdhi9sl3r4s00",
    );
    assert_eq!(sig, b64(hmac::sign(&key, base.as_bytes()).as_ref()));
    if param(&p, "oauth_version").is_none() {
        // Without oauth_version the parameters are exactly RFC 5849 §1.2.
        assert_eq!(sig, "MdpQcU8iPSUjWoN/UDMsK2sui9I=");
    }
}

#[test]
fn ac12_f_query_and_body_placement() {
    let q = oauth1::sign(
        &photos(OAuth1Method::HmacSha1, OAuth1Placement::Query),
        at(137_131_202),
        "chapoH",
    )
    .unwrap();
    assert!(q.header.is_none());
    assert!(
        param(&q.query, "oauth_signature").is_some(),
        "{:?}",
        q.query
    );
    let b = oauth1::sign(
        &photos(OAuth1Method::HmacSha1, OAuth1Placement::Body),
        at(137_131_202),
        "chapoH",
    )
    .unwrap();
    assert!(b.header.is_none());
    assert!(param(&b.form, "oauth_signature").is_some(), "{:?}", b.form);
}

#[test]
fn ac12_f_plaintext_is_encoded_secrets_joined() {
    let out = oauth1::sign(
        &photos(OAuth1Method::Plaintext, OAuth1Placement::Header),
        at(137_131_202),
        "chapoH",
    )
    .unwrap();
    let p = oauth_params(&out);
    assert_eq!(param(&p, "oauth_signature_method"), Some("PLAINTEXT"));
    assert_eq!(
        param(&p, "oauth_signature"),
        Some("kd94hf93k423kf44&pfkkdhi9sl3r4s00")
    );

    let mut odd = photos(OAuth1Method::Plaintext, OAuth1Placement::Query);
    odd.consumer_secret = "a b".into();
    odd.token_secret = Some("c&d".into());
    let out = oauth1::sign(&odd, at(1), "n").unwrap();
    assert_eq!(param(&out.query, "oauth_signature"), Some("a%20b&c%26d"));
}

#[test]
fn ac12_g_pkce_rfc7636_appendix_b() {
    assert_eq!(
        pkce::challenge_s256("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
        "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
    );
}

#[test]
fn ac12_g_verifier_from_entropy_is_43_to_128_unreserved() {
    for n in [32usize, 48, 64, 96] {
        let entropy: Vec<u8> = (0..n as u32).map(|i| (i * 37 + 11) as u8).collect();
        let v = pkce::verifier(&entropy);
        assert!((43..=128).contains(&v.len()), "{n}: {} {v}", v.len());
        assert!(
            v.chars()
                .all(|c| c.is_ascii_alphanumeric() || "-._~".contains(c)),
            "{v}"
        );
        assert_eq!(v, pkce::verifier(&entropy), "deterministic");
    }
}

#[test]
fn ac12_h_parse_token_response_expires_at_from_injected_now() {
    let now = at(1_700_000_000);
    let set = oauth2::parse_token_response(
        200,
        br#"{"access_token":"a","token_type":"Bearer","expires_in":3600,"refresh_token":"r"}"#,
        now,
    )
    .unwrap();
    assert_eq!(set.access_token, "a");
    assert_eq!(set.refresh_token.as_deref(), Some("r"));
    assert_eq!(set.expires_at, Some(now + Duration::from_secs(3600)));

    let bare = oauth2::parse_token_response(
        200,
        br#"{"access_token":"a","expires_in":3600,"refresh_token":"r"}"#,
        now,
    )
    .unwrap();
    assert_eq!(bare.expires_at, Some(now + Duration::from_secs(3600)));
}

#[test]
fn ac12_h_error_body_is_error_and_description() {
    let err = oauth2::parse_token_response(
        400,
        br#"{"error":"invalid_client","error_description":"bad id"}"#,
        at(1),
    )
    .unwrap_err();
    assert_eq!(err.status, 400);
    assert_eq!(err.error, "invalid_client");
    assert_eq!(err.description.as_deref(), Some("bad id"));

    let err =
        oauth2::parse_token_response(400, br#"{"error":"invalid_grant"}"#, at(1)).unwrap_err();
    assert_eq!(err.error, "invalid_grant");
    assert_eq!(err.description, None);
}

#[test]
fn ac12_h_poll_outcomes() {
    let five = Duration::from_secs(5);
    let poll = |body: &str| oauth2::poll_outcome(400, body.as_bytes(), at(1), five);
    assert_eq!(
        poll(r#"{"error":"authorization_pending"}"#),
        PollOutcome::Pending
    );
    assert_eq!(
        poll(r#"{"error":"slow_down"}"#),
        PollOutcome::SlowDown {
            interval: Duration::from_secs(10)
        }
    );
    assert_eq!(poll(r#"{"error":"access_denied"}"#), PollOutcome::Denied);
    assert_eq!(poll(r#"{"error":"expired_token"}"#), PollOutcome::Expired);
    match oauth2::poll_outcome(
        200,
        br#"{"access_token":"t","token_type":"Bearer"}"#,
        at(1),
        five,
    ) {
        PollOutcome::Token(set) => assert_eq!(set.access_token, "t"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn ac12_h_parse_callback_checks_state() {
    assert_eq!(
        oauth2::parse_callback("code=c1&state=s1", "s1").unwrap(),
        "c1"
    );
    let err = oauth2::parse_callback("code=c1&state=s1", "s2").unwrap_err();
    assert_eq!(err.code(), "auth.oauth2_state_mismatch");
}
