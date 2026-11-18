//! AWS Signature Version 4 vectors.
//!
//! `fixtures/sigv4/` = cases of the AWS signing test suite (Apache-2.0, see
//! `fixtures/sigv4/NOTICE`). Their `request.txt` request line carries the raw
//! path; `SigV4Input.url` is the wire URL, so `Url::parse` percent-encodes it once.
//!
//! Path encoding: non-S3 services URI-encode the wire path again ("double"), S3
//! signs the wire path as is ("single"). The suite feeds the raw path as the wire
//! path, so for `get-utf8`/`get-space` the expected values below are the suite's
//! canonical request with the double-encoded wire path (computed independently with
//! Python hmac/hashlib; the same reference reproduces every fixture signature).

use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use sendrook_auth::sigv4::{SigV4Input, SigV4Output, sign};
use sendrook_model::AuthPlacement;
use url::Url;

const EMPTY_SHA256: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

/// 2015-08-30T12:36:00Z
fn suite_now() -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(1_440_938_160)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn sha256_hex(body: &[u8]) -> String {
    hex(ring::digest::digest(&ring::digest::SHA256, body).as_ref())
}

fn fixture(case: &str, file: &str) -> String {
    let path: PathBuf = [
        env!("CARGO_MANIFEST_DIR"),
        "tests/fixtures/sigv4",
        case,
        file,
    ]
    .iter()
    .collect();
    let text =
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    text.trim_end_matches('\n').to_string()
}

fn header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}

/// Builds the signer input from a suite case (`request.txt` + `context.json`).
fn suite_input(case: &str, service: &str) -> SigV4Input {
    let request = fixture(case, "request.txt");
    let (head, body) = request.split_once("\n\n").unwrap_or((&request, ""));
    let mut lines = head.lines();
    let request_line = lines.next().expect("request line");
    let (method, rest) = request_line.split_once(' ').expect("method");
    let path = rest.strip_suffix(" HTTP/1.1").expect("HTTP/1.1");
    let mut host = None;
    let mut headers = Vec::new();
    for line in lines {
        let (name, value) = line.split_once(':').expect("header line");
        if name.eq_ignore_ascii_case("host") {
            host = Some(value.to_string());
        } else {
            headers.push((name.to_string(), value.to_string()));
        }
    }
    let host = host.expect("Host header");
    let body_sha256 = sha256_hex(body.as_bytes());

    let ctx: serde_json::Value =
        serde_json::from_str(&fixture(case, "context.json")).expect("context.json");
    if ctx["sign_body"].as_bool() == Some(true) {
        headers.push(("x-amz-content-sha256".to_string(), body_sha256.clone()));
    }
    let creds = &ctx["credentials"];
    SigV4Input {
        method: method.to_string(),
        url: Url::parse(&format!("https://{host}{path}")).expect("url"),
        headers,
        body_sha256,
        access_key: creds["access_key_id"].as_str().expect("key").to_string(),
        secret_key: creds["secret_access_key"]
            .as_str()
            .expect("secret")
            .to_string(),
        session_token: creds["token"].as_str().map(str::to_string),
        region: ctx["region"].as_str().expect("region").to_string(),
        service: service.to_string(),
        add_to: AuthPlacement::Header,
    }
}

fn expected_authorization(case: &str) -> String {
    let signed = fixture(case, "header-signed-request.txt");
    signed
        .lines()
        .find_map(|l| l.strip_prefix("Authorization:"))
        .expect("Authorization line")
        .to_string()
}

fn sign_ok(input: &SigV4Input, now: SystemTime) -> SigV4Output {
    sign(input, now).unwrap_or_else(|e| panic!("sign failed: {}", e.code()))
}

/// Signs a suite case with service `service` and checks it against the fixture output.
fn assert_suite_case(case: &str) -> SigV4Output {
    let input = suite_input(case, "service");
    let out = sign_ok(&input, suite_now());
    assert_eq!(
        out.signature,
        fixture(case, "header-signature.txt"),
        "{case}: signature"
    );
    assert_eq!(
        header(&out.headers, "authorization"),
        Some(expected_authorization(case).as_str()),
        "{case}: Authorization"
    );
    assert_eq!(
        header(&out.headers, "x-amz-date"),
        Some("20150830T123600Z"),
        "{case}: X-Amz-Date"
    );
    assert!(
        out.query.is_empty(),
        "{case}: header placement adds no query"
    );
    out
}

#[test]
fn ac12_d_get_vanilla() {
    let out = assert_suite_case("get-vanilla");
    assert_eq!(
        out.signature,
        "5fa00fa31553b73ebf1942676e86291e8372ff2a2260956d9b8aae1d763fbf31"
    );
    assert_eq!(header(&out.headers, "x-amz-security-token"), None);
    assert_eq!(header(&out.headers, "x-amz-content-sha256"), None);
}

#[test]
fn ac12_d_get_vanilla_query_order_key_case() {
    assert_suite_case("get-vanilla-query-order-key-case");
}

#[test]
fn ac12_d_post_x_www_form_urlencoded() {
    assert_suite_case("post-x-www-form-urlencoded");
}

#[test]
fn ac12_d_post_sts_token() {
    for case in ["post-sts-header-before", "get-vanilla-with-session-token"] {
        let input = suite_input(case, "service");
        let token = input.session_token.clone().expect("fixture has a token");
        let out = assert_suite_case(case);
        assert_eq!(
            header(&out.headers, "x-amz-security-token"),
            Some(token.as_str()),
            "{case}"
        );
    }
}

#[test]
fn ac12_d_get_utf8() {
    let input = suite_input("get-utf8", "service");
    assert_eq!(input.url.path(), "/%E1%88%B4");
    // Canonical URI `/%25E1%2588%25B4`.
    let out = sign_ok(&input, suite_now());
    assert_eq!(
        out.signature,
        "697b34846207a3f72246f99d74ae1ee4fe54f44bb06730c58a0d339eb079596d"
    );
}

#[test]
fn ac12_d_get_space() {
    let input = suite_input("get-space-normalized", "service");
    assert_eq!(input.url.path(), "/example%20space/");
    // Canonical URI `/example%2520space/`.
    let out = sign_ok(&input, suite_now());
    assert_eq!(
        out.signature,
        "446b817944c553435b35e813c261ff4e161fff982d1bacdef1c87f6785dd1662"
    );
}

#[test]
fn ac12_d_s3_single_encode_and_content_sha256() {
    for (case, expected) in [
        (
            "get-utf8",
            "2d8724728b412b4d130ccf7f94fbec1c0aa1433b90d284cc99c0a0380ed094e1",
        ),
        (
            "get-space-normalized",
            "4cb8bf8499585972f853e84c89b348898c3db771ff522aa635b803aaaf2fb1a2",
        ),
    ] {
        // Canonical URI = wire path; SignedHeaders=host;x-amz-content-sha256;x-amz-date.
        let out = sign_ok(&suite_input(case, "s3"), suite_now());
        assert_eq!(out.signature, expected, "{case}");
        assert_eq!(
            header(&out.headers, "x-amz-content-sha256"),
            Some(EMPTY_SHA256),
            "{case}"
        );
        let authz = header(&out.headers, "authorization").expect("Authorization");
        assert!(
            authz.contains("/20150830/us-east-1/s3/aws4_request,")
                && authz.contains("SignedHeaders=host;x-amz-content-sha256;x-amz-date,"),
            "{case}: {authz}"
        );
    }
}

#[test]
fn ac12_d_s3_docs_get_object_example() {
    // AWS S3 API reference, "Signature Calculations for the Authorization Header",
    // example GET Object (bytes 0-9 of examplebucket/test.txt).
    let input = SigV4Input {
        method: "GET".into(),
        url: Url::parse("https://examplebucket.s3.amazonaws.com/test.txt").expect("url"),
        headers: vec![("Range".into(), "bytes=0-9".into())],
        body_sha256: EMPTY_SHA256.into(),
        access_key: "AKIAIOSFODNN7EXAMPLE".into(),
        secret_key: "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY".into(),
        session_token: None,
        region: "us-east-1".into(),
        service: "s3".into(),
        add_to: AuthPlacement::Header,
    };
    // 2013-05-24T00:00:00Z
    let out = sign_ok(&input, UNIX_EPOCH + Duration::from_secs(1_369_353_600));
    assert_eq!(
        out.signature,
        "f0e8bdb87c964420e857bd35b5d6ed310bd44f0170aba48dd91039c6036bdb41"
    );
    assert_eq!(
        header(&out.headers, "authorization"),
        Some(
            "AWS4-HMAC-SHA256 Credential=AKIAIOSFODNN7EXAMPLE/20130524/us-east-1/s3/aws4_request, \
             SignedHeaders=host;range;x-amz-content-sha256;x-amz-date, \
             Signature=f0e8bdb87c964420e857bd35b5d6ed310bd44f0170aba48dd91039c6036bdb41"
        )
    );
    assert_eq!(header(&out.headers, "x-amz-date"), Some("20130524T000000Z"));
}

#[test]
fn ac12_d_query_placement() {
    let mut input = suite_input("get-vanilla", "service");
    input.add_to = AuthPlacement::Query;
    let out = sign_ok(&input, suite_now());
    assert_eq!(header(&out.headers, "authorization"), None);
    assert_eq!(
        header(&out.query, "X-Amz-Algorithm"),
        Some("AWS4-HMAC-SHA256")
    );
    assert_eq!(
        header(&out.query, "X-Amz-Credential"),
        Some("AKIDEXAMPLE/20150830/us-east-1/service/aws4_request")
    );
    assert_eq!(header(&out.query, "X-Amz-Date"), Some("20150830T123600Z"));
    let signed: Vec<&str> = header(&out.query, "X-Amz-SignedHeaders")
        .expect("X-Amz-SignedHeaders")
        .split(';')
        .collect();
    assert!(
        signed.contains(&"host") && signed.contains(&"x-amz-date"),
        "{signed:?}"
    );
    assert_eq!(
        header(&out.query, "X-Amz-Signature"),
        Some(out.signature.as_str())
    );
}

#[test]
fn ac12_d_missing_fields_are_invalid() {
    let base = suite_input("get-vanilla", "service");
    let blanks: [fn(&mut SigV4Input); 4] = [
        |i| i.region.clear(),
        |i| i.service.clear(),
        |i| i.access_key.clear(),
        |i| i.secret_key.clear(),
    ];
    for (n, blank) in blanks.iter().enumerate() {
        let mut input = base.clone();
        blank(&mut input);
        let err = sign(&input, suite_now()).expect_err("must fail");
        assert_eq!(err.code(), "auth.sigv4_invalid", "case {n}");
    }
}
