//! AC-12.d: AWS Signature v4 against the AWS test suite (`tests/fixtures/sigv4`,
//! Apache-2.0) plus S3 single-encoding, checked with an independent ring oracle.

use sendrook_auth::sigv4::{self, SigV4Input, SigV4Output};
use sendrook_model::AuthPlacement;
use url::Url;

use crate::common::{Oracle, aws_now, fixture, sha256_hex};

const AK: &str = "AKIDEXAMPLE";
const SK: &str = "wJalrXUtnFEMI/K7MDENG+bPxRfiCYEXAMPLEKEY";
const EMPTY: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

fn input(method: &str, url: &str, headers: &[(&str, &str)], body_sha256: &str) -> SigV4Input {
    SigV4Input {
        method: method.into(),
        url: Url::parse(url).unwrap(),
        headers: headers
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
        body_sha256: body_sha256.into(),
        access_key: AK.into(),
        secret_key: SK.into(),
        session_token: None,
        region: "us-east-1".into(),
        service: "service".into(),
        add_to: AuthPlacement::Header,
    }
}

fn sign(i: &SigV4Input) -> SigV4Output {
    sigv4::sign(i, aws_now()).unwrap()
}

fn expected(case: &str) -> String {
    fixture(&format!("sigv4/{case}/header-signature.txt"))
        .trim()
        .to_string()
}

fn out_header<'a>(out: &'a SigV4Output, name: &str) -> &'a str {
    out.headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
        .unwrap_or_else(|| panic!("no {name} in {:?}", out.headers))
}

#[test]
fn ac12_d_get_vanilla() {
    let out = sign(&input("GET", "https://example.amazonaws.com/", &[], EMPTY));
    assert_eq!(
        out.signature,
        "5fa00fa31553b73ebf1942676e86291e8372ff2a2260956d9b8aae1d763fbf31"
    );
    assert_eq!(out.signature, expected("get-vanilla"));
    assert_eq!(out_header(&out, "x-amz-date"), "20150830T123600Z");
    let auth = out_header(&out, "authorization");
    assert!(
        auth.starts_with(
            "AWS4-HMAC-SHA256 Credential=AKIDEXAMPLE/20150830/us-east-1/service/aws4_request, SignedHeaders=host;x-amz-date, Signature="
        ),
        "{auth}"
    );
    assert!(auth.ends_with(&out.signature), "{auth}");
}

#[test]
fn ac12_d_get_vanilla_query_order_key_case() {
    let out = sign(&input(
        "GET",
        "https://example.amazonaws.com/?Param2=value2&Param1=value1",
        &[],
        EMPTY,
    ));
    assert_eq!(out.signature, expected("get-vanilla-query-order-key-case"));
}

#[test]
fn ac12_d_post_x_www_form_urlencoded() {
    let body_sha = sha256_hex(b"Param1=value1");
    let out = sign(&input(
        "POST",
        "https://example.amazonaws.com/",
        &[
            ("Content-Type", "application/x-www-form-urlencoded"),
            ("Content-Length", "13"),
            ("x-amz-content-sha256", &body_sha),
        ],
        &body_sha,
    ));
    assert_eq!(out.signature, expected("post-x-www-form-urlencoded"));
}

/// GET on example.amazonaws.com with `canonical_uri`, through the independent oracle.
fn vanilla_oracle(canonical_uri: &str) -> String {
    Oracle {
        method: "GET",
        canonical_uri,
        canonical_query: "",
        headers: vec![
            ("host", "example.amazonaws.com".into()),
            ("x-amz-date", "20150830T123600Z".into()),
        ],
        payload_hash: EMPTY,
        secret_key: SK,
        date: "20150830",
        amz_date: "20150830T123600Z",
        region: "us-east-1",
        service: "service",
    }
    .signature()
}

/// The suite feeds the raw path as the wire path (its canonical URI = the path encoded
/// once). `SigV4Input.url` is already the wire URL (encoded once by `Url::parse`), and
/// non-S3 services encode the wire path again — so the signer must equal the suite's
/// canonical request with the double-encoded path. The oracle first reproduces the
/// fixture signature from the fixture's own canonical URI.
fn suite_path_case(case: &str, raw_path: &str, single: &str, double: &str) {
    assert_eq!(
        vanilla_oracle(single),
        expected(case),
        "oracle vs fixture {case}"
    );
    let i = input(
        "GET",
        &format!("https://example.amazonaws.com{raw_path}"),
        &[],
        EMPTY,
    );
    assert_eq!(i.url.path(), single);
    assert_eq!(sign(&i).signature, vanilla_oracle(double), "{case}");
}

#[test]
fn ac12_d_get_utf8() {
    suite_path_case("get-utf8", "/ሴ", "/%E1%88%B4", "/%25E1%2588%25B4");
}

#[test]
fn ac12_d_get_space() {
    suite_path_case(
        "get-space-normalized",
        "/example space/",
        "/example%20space/",
        "/example%2520space/",
    );
}

fn sts(case: &str, method: &str) {
    let ctx: serde_json::Value =
        serde_json::from_str(&fixture(&format!("sigv4/{case}/context.json"))).unwrap();
    let token = ctx["credentials"]["token"].as_str().unwrap().to_string();
    let mut i = input(method, "https://example.amazonaws.com/", &[], EMPTY);
    i.session_token = Some(token.clone());
    let out = sign(&i);
    assert_eq!(out.signature, expected(case), "{case}");
    assert_eq!(out_header(&out, "x-amz-security-token"), token);
    let auth = out_header(&out, "authorization");
    assert!(
        auth.contains("SignedHeaders=host;x-amz-date;x-amz-security-token"),
        "{auth}"
    );
}

#[test]
fn ac12_d_post_sts_token_session_token_header() {
    sts("post-sts-header-before", "POST");
    sts("get-vanilla-with-session-token", "GET");
}

#[test]
fn ac12_d_query_placement_carries_signature() {
    let mut i = input("GET", "https://example.amazonaws.com/", &[], EMPTY);
    i.add_to = AuthPlacement::Query;
    let out = sign(&i);
    let q = |k: &str| {
        out.query
            .iter()
            .find(|(n, _)| n == k)
            .map(|(_, v)| v.clone())
            .unwrap_or_else(|| panic!("no {k} in {:?}", out.query))
    };
    assert_eq!(q("X-Amz-Algorithm"), "AWS4-HMAC-SHA256");
    assert_eq!(q("X-Amz-Signature"), out.signature);
    assert!(q("X-Amz-Credential").starts_with("AKIDEXAMPLE/20150830/us-east-1/service"));
    assert!(
        !out.headers
            .iter()
            .any(|(k, _)| k.eq_ignore_ascii_case("authorization")),
        "query placement adds no Authorization: {:?}",
        out.headers
    );
}

#[test]
fn ac12_d_s3_single_encodes_path_and_signs_content_sha256() {
    let body_sha = sha256_hex(b"hello");
    let url = "https://bucket.s3.amazonaws.com/my%20key/a.txt";
    let oracle = |service: &'static str, canonical_uri: &'static str, with_sha: bool| {
        let mut headers = vec![
            ("host", "bucket.s3.amazonaws.com".to_string()),
            ("x-amz-date", "20150830T123600Z".to_string()),
        ];
        if with_sha {
            headers.push(("x-amz-content-sha256", body_sha.clone()));
        }
        Oracle {
            method: "PUT",
            canonical_uri,
            canonical_query: "",
            headers,
            payload_hash: &body_sha,
            secret_key: SK,
            date: "20150830",
            amz_date: "20150830T123600Z",
            region: "us-east-1",
            service,
        }
        .signature()
    };

    // The oracle itself reproduces get-vanilla.
    let vanilla = Oracle {
        method: "GET",
        canonical_uri: "/",
        canonical_query: "",
        headers: vec![
            ("host", "example.amazonaws.com".into()),
            ("x-amz-date", "20150830T123600Z".into()),
        ],
        payload_hash: EMPTY,
        secret_key: SK,
        date: "20150830",
        amz_date: "20150830T123600Z",
        region: "us-east-1",
        service: "service",
    };
    assert_eq!(vanilla.signature(), expected("get-vanilla"));

    let mut i = input("PUT", url, &[], &body_sha);
    i.service = "s3".into();
    let out = sign(&i);
    assert_eq!(out_header(&out, "x-amz-content-sha256"), body_sha);
    assert_eq!(
        out.signature,
        oracle("s3", "/my%20key/a.txt", true),
        "S3 signs the wire path encoded once"
    );

    // Any other service double-encodes the path segments.
    let mut other = input("PUT", url, &[], &body_sha);
    other.service = "execute-api".into();
    let out = sign(&other);
    assert_eq!(
        out.signature,
        oracle("execute-api", "/my%2520key/a.txt", false)
    );
}
