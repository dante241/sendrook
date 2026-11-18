//! AC-12.b, AC-12.c, AC-12.i: Basic and Digest (RFC 7617 / 7616 / 2617).

use sendrook_auth::basic;
use sendrook_auth::digest::{self, Challenge, DigestCredentials};
use sendrook_model::DigestAlgorithm;

use crate::common::{header_params, param};

fn basic_token(user: &str, pass: &str) -> String {
    let v = basic::header_value(user, pass);
    v.strip_prefix("Basic ").unwrap_or(&v).to_string()
}

#[test]
fn ac12_i_basic_ascii_and_utf8_username() {
    assert_eq!(basic_token("u", "p"), "dTpw");
    assert_eq!(basic_token("ñ", "p"), "w7E6cA==");
    let full = basic::header_value("u", "p");
    assert!(full == "Basic dTpw" || full == "dTpw", "{full}");
}

fn only_digest(header: &str) -> Challenge {
    let list = digest::parse_challenges(header).unwrap();
    assert_eq!(list.len(), 1, "{header}");
    list.into_iter().next().unwrap()
}

fn response_of(value: &str) -> String {
    let params = header_params(value);
    param(&params, "response")
        .unwrap_or_else(|| panic!("no response= in {value}"))
        .to_string()
}

const RFC7616_NONCE: &str = "7ypf/xlj9XXwfDPEoM4URrv/xwf94BcCAzFZH4GiTo0v";
const RFC7616_OPAQUE: &str = "FQhe/qaU925kfnzjCev0ciny7QMkPqMAFRtzCUYo5tdS";
const RFC7616_CNONCE: &str = "f2/wE4q74E6zIJEtWaHKaf5wv/H5QzzpXusqGemxURZJ";

fn rfc7616(algorithm: &str) -> String {
    let ch = only_digest(&format!(
        "Digest realm=\"http-auth@example.org\", qop=\"auth, auth-int\", algorithm={algorithm}, nonce=\"{RFC7616_NONCE}\", opaque=\"{RFC7616_OPAQUE}\""
    ));
    let cred = DigestCredentials {
        username: "Mufasa".into(),
        password: "Circle of Life".into(),
    };
    digest::respond(&ch, &cred, "GET", "/dir/index.html", b"", RFC7616_CNONCE, 1).unwrap()
}

#[test]
fn ac12_b_digest_rfc7616_md5_and_sha256_vectors() {
    let md5 = rfc7616("MD5");
    assert_eq!(
        response_of(&md5),
        "8ca523f5e9506fed4657c9700eebdbec",
        "{md5}"
    );
    let p = header_params(&md5);
    assert_eq!(param(&p, "username"), Some("Mufasa"));
    assert_eq!(param(&p, "realm"), Some("http-auth@example.org"));
    assert_eq!(param(&p, "uri"), Some("/dir/index.html"));
    assert_eq!(param(&p, "nc"), Some("00000001"));
    assert_eq!(param(&p, "qop"), Some("auth"));
    assert_eq!(param(&p, "cnonce"), Some(RFC7616_CNONCE));
    assert_eq!(param(&p, "opaque"), Some(RFC7616_OPAQUE));

    let sha = rfc7616("SHA-256");
    assert_eq!(
        response_of(&sha),
        "753927fa0e85d155564e2e272a28d1802ca10daf4496794697cf8db5856cb6c1",
        "{sha}"
    );
}

#[test]
fn ac12_b_digest_rfc2617_md5_example() {
    let ch = only_digest(
        "Digest realm=\"testrealm@host.com\", qop=\"auth,auth-int\", nonce=\"dcd98b7102dd2f0e8b11d0f600bfb0c093\", opaque=\"5ccc069c403ebaf9f0171e9517f40e41\"",
    );
    assert_eq!(
        ch.algorithm,
        DigestAlgorithm::Md5,
        "algorithm defaults to MD5"
    );
    let cred = DigestCredentials {
        username: "Mufasa".into(),
        password: "Circle Of Life".into(),
    };
    let v = digest::respond(&ch, &cred, "GET", "/dir/index.html", b"", "0a4f113b", 1).unwrap();
    assert_eq!(response_of(&v), "6629fae49393a05397450978507c4ef1", "{v}");
}

#[test]
fn ac12_c_parser_picks_digest_prefers_qop_auth() {
    let ch =
        only_digest("Basic realm=\"a\", Digest realm=\"b\", nonce=\"n\", qop=\"auth,auth-int\"");
    assert_eq!(ch.realm, "b");
    assert_eq!(ch.nonce, "n");
    assert!(ch.qop.iter().any(|q| q == "auth"), "{:?}", ch.qop);
    assert!(ch.qop.iter().any(|q| q == "auth-int"), "{:?}", ch.qop);
    assert!(!ch.stale);
    let cred = DigestCredentials {
        username: "u".into(),
        password: "p".into(),
    };
    let v = digest::respond(&ch, &cred, "GET", "/p", b"", "c", 1).unwrap();
    assert_eq!(param(&header_params(&v), "qop"), Some("auth"), "{v}");
}

#[test]
fn ac12_c_quoted_string_escapes_are_decoded() {
    let ch = only_digest(r#"Digest realm="say \"hi\"", nonce="n\\1""#);
    assert_eq!(ch.realm, "say \"hi\"");
    assert_eq!(ch.nonce, "n\\1");
}

#[test]
fn ac12_c_stale_and_algorithm_parsed() {
    let ch = only_digest("Digest realm=\"r\", nonce=\"n2\", stale=true, algorithm=SHA-256-sess");
    assert!(ch.stale);
    assert_eq!(ch.algorithm, DigestAlgorithm::Sha256Sess);
}

#[test]
fn ac12_c_missing_nonce_is_challenge_invalid() {
    let err = digest::parse_challenges("Digest realm=\"b\", qop=\"auth\"").unwrap_err();
    assert_eq!(err.code(), "auth.digest_challenge_invalid");
}
