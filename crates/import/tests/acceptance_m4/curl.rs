//! AC-05.a–e: cURL import — Chrome (bash, cmd) and Firefox "Copy as cURL" fixtures
//! shipped in M1 (regression, no new fixture), auth flags → `Auth` (D15), unsupported
//! options warn with a position and still yield the request.

use sendrook_import::{ImportFormat, curl};
use sendrook_model::{Auth, AwsSigV4Auth, BasicAuth, BearerAuth, DigestAuth, Request, from_yaml};

use crate::helpers::*;

/// `tests/fixtures/<name>.txt` parsed equals `<name>.expected.yaml` (identity aside).
fn assert_fixture(name: &str) {
    let input = std::fs::read_to_string(shared_fixture(&format!("{name}.txt"))).unwrap();
    let expected = std::fs::read_to_string(shared_fixture(&format!("{name}.expected.yaml")))
        .unwrap_or_else(|e| panic!("{name}.expected.yaml: {e}"));
    let mut expected: Request =
        from_yaml(&expected).unwrap_or_else(|e| panic!("{name}.expected.yaml: {e}"));
    let (actual, _) = curl::parse_request(&input).unwrap_or_else(|e| panic!("{name}: {e:?}"));
    expected.id = actual.id;
    expected.name = actual.name.clone();
    assert_eq!(actual, expected, "fixture {name}");
}

fn header_names(r: &Request) -> Vec<String> {
    r.headers
        .iter()
        .map(|h| h.key.to_ascii_lowercase())
        .collect()
}

#[test]
fn ac05_a_chrome_bash_fixture() {
    assert_fixture("chrome_bash");
}

#[test]
fn ac05_b_chrome_cmd_fixture() {
    assert_fixture("chrome_cmd");
}

#[test]
fn ac05_c_firefox_bash_fixture() {
    assert_fixture("firefox_bash");
}

#[test]
fn ac05_d_auth_flags_map_to_auth_without_authorization_header() {
    let (r, _) = curl::parse_request("curl -u alice:pw https://x.test").unwrap();
    assert!(
        matches!(&r.auth, Auth::Basic(BasicAuth { username, password, .. })
            if username == "alice" && password == "pw"),
        "{:?}",
        r.auth
    );
    assert!(
        !header_names(&r).contains(&"authorization".into()),
        "{:?}",
        r.headers
    );

    let (r, _) = curl::parse_request("curl --oauth2-bearer T https://x.test").unwrap();
    assert!(
        matches!(&r.auth, Auth::Bearer(BearerAuth { token, .. }) if token == "T"),
        "{:?}",
        r.auth
    );
    assert!(!header_names(&r).contains(&"authorization".into()));

    let (r, _) = curl::parse_request("curl --digest -u a:b https://x.test").unwrap();
    assert!(
        matches!(&r.auth, Auth::Digest(DigestAuth { username, password, .. })
            if username == "a" && password == "b"),
        "{:?}",
        r.auth
    );
    assert!(!header_names(&r).contains(&"authorization".into()));

    let (r, _) =
        curl::parse_request("curl --aws-sigv4 \"aws:amz:eu-west-1:s3\" -u AK:SK https://x.test")
            .unwrap();
    assert!(
        matches!(&r.auth, Auth::AwsSigv4(AwsSigV4Auth { access_key, secret_key, region, service, .. })
            if access_key == "AK" && secret_key == "SK" && region == "eu-west-1" && service == "s3"),
        "{:?}",
        r.auth
    );
    assert!(!header_names(&r).contains(&"authorization".into()));
}

#[test]
fn ac05_d_m1_user_fixture_now_expects_basic_auth() {
    assert_fixture("user");
    let (r, _) =
        curl::parse_request(&std::fs::read_to_string(shared_fixture("user.txt")).unwrap()).unwrap();
    assert!(matches!(r.auth, Auth::Basic(_)), "{:?}", r.auth);
    assert!(!header_names(&r).contains(&"authorization".into()));
}

#[test]
fn ac05_e_unsupported_option_warns_with_position_and_request_still_made() {
    let input = "curl --limit-rate 1k https://x.test/a";
    let (r, warnings) = curl::parse_request(input).unwrap();
    assert_eq!(r.url, "https://x.test/a");
    let w = warning_where(
        &warnings,
        "import.curl_unsupported_option",
        "option",
        "--limit-rate",
    );
    let position: usize = arg(w, "position")
        .parse()
        .unwrap_or_else(|_| panic!("position is not a number: {w:?}"));
    assert!(position < input.len(), "{w:?}");

    let imported = sendrook_import::parse(ImportFormat::Curl, input.as_bytes()).unwrap();
    assert_eq!(all_requests(&imported.collections[0].items).len(), 1);
    assert!(
        codes(&imported.warnings).contains(&"import.curl_unsupported_option"),
        "{:?}",
        imported.warnings
    );
}
