//! AC-12.g PKCE (RFC 7636 App. B), AC-12.h OAuth 2.0 sans-IO, and the pure
//! parts of AC-09.a/d/g (token request forms, authorize URL).

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use sendrook_auth::oauth2::{
    FormRequest, OAuth2Error, PollOutcome, TokenGrant, authorize_url, parse_callback,
    parse_device_response, parse_token_response, poll_outcome, token_request,
};
use sendrook_auth::pkce;
use sendrook_model::{AuthPlacement, OAuth2Auth, OAuth2ClientAuth, OAuth2Grant};
use url::Url;

const RFC7636_ENTROPY: [u8; 32] = [
    116, 24, 223, 180, 151, 153, 224, 37, 79, 250, 96, 125, 216, 173, 187, 186, 22, 212, 37, 77,
    105, 214, 191, 240, 91, 88, 5, 88, 83, 132, 141, 121,
];
const RFC7636_VERIFIER: &str = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
const RFC7636_CHALLENGE: &str = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";
const CALLBACK: &str = "http://127.0.0.1:5555/callback";

fn now() -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(1_700_000_000)
}

fn cfg(grant: OAuth2Grant, client_auth: OAuth2ClientAuth) -> OAuth2Auth {
    OAuth2Auth {
        grant,
        token_url: "http://127.0.0.1:9/token".to_owned(),
        auth_url: Some("http://127.0.0.1:9/authorize".to_owned()),
        device_url: Some("http://127.0.0.1:9/device".to_owned()),
        client_id: "cid".to_owned(),
        client_secret: Some("csec".to_owned()),
        scope: Some("s".to_owned()),
        audience: None,
        resource: None,
        username: Some("alice".to_owned()),
        password: Some("pw".to_owned()),
        pkce: true,
        callback_url: Some(CALLBACK.to_owned()),
        client_auth,
        token_prefix: None,
        add_to: AuthPlacement::Header,
        auto_refresh: true,
        extra_params: None,
        extra: serde_json::Map::new(),
    }
}

fn form<'a>(req: &'a FormRequest, key: &str) -> Option<&'a str> {
    req.form
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.as_str())
}

fn header<'a>(req: &'a FormRequest, name: &str) -> Option<&'a str> {
    req.headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}

// ---- AC-12.g PKCE ----

#[test]
fn ac12_g_rfc7636_app_b_challenge() {
    assert_eq!(pkce::challenge_s256(RFC7636_VERIFIER), RFC7636_CHALLENGE);
}

#[test]
fn ac12_g_rfc7636_app_b_verifier_from_entropy() {
    assert_eq!(pkce::verifier(&RFC7636_ENTROPY), RFC7636_VERIFIER);
}

#[test]
fn ac12_g_verifier_length_and_charset() {
    let unreserved = |c: char| c.is_ascii_alphanumeric() || "-._~".contains(c);
    for len in [32usize, 64, 96, 200] {
        let entropy: Vec<u8> = (0..len).map(|i| (i * 37 % 256) as u8).collect();
        let v = pkce::verifier(&entropy);
        assert!(
            (43..=128).contains(&v.len()),
            "len {} for {len} bytes",
            v.len()
        );
        assert!(v.chars().all(unreserved), "unreserved only: {v}");
        assert_eq!(v, pkce::verifier(&entropy), "deterministic");
    }
    assert_ne!(pkce::verifier(&[1u8; 32]), pkce::verifier(&[2u8; 32]));
}

// ---- token requests (AC-09.a/d/g pure part) ----

#[test]
fn ac09_a_client_credentials_basic_auth() {
    let c = cfg(OAuth2Grant::ClientCredentials, OAuth2ClientAuth::Basic);
    let req = token_request(&TokenGrant::ClientCredentials, &c);
    assert_eq!(req.url, c.token_url);
    assert_eq!(form(&req, "grant_type"), Some("client_credentials"));
    assert_eq!(form(&req, "scope"), Some("s"));
    let basic = format!("Basic {}", STANDARD.encode("cid:csec"));
    assert_eq!(header(&req, "Authorization"), Some(basic.as_str()));
    assert_eq!(form(&req, "client_secret"), None);
}

#[test]
fn ac09_a_client_credentials_body_auth() {
    let c = cfg(OAuth2Grant::ClientCredentials, OAuth2ClientAuth::Body);
    let req = token_request(&TokenGrant::ClientCredentials, &c);
    assert_eq!(form(&req, "grant_type"), Some("client_credentials"));
    assert_eq!(form(&req, "scope"), Some("s"));
    assert_eq!(form(&req, "client_id"), Some("cid"));
    assert_eq!(form(&req, "client_secret"), Some("csec"));
    assert_eq!(header(&req, "Authorization"), None);
}

#[test]
fn ac09_d_refresh_token_request() {
    let c = cfg(OAuth2Grant::ClientCredentials, OAuth2ClientAuth::Body);
    let req = token_request(
        &TokenGrant::Refresh {
            refresh_token: "rt1".to_owned(),
        },
        &c,
    );
    assert_eq!(form(&req, "grant_type"), Some("refresh_token"));
    assert_eq!(form(&req, "refresh_token"), Some("rt1"));
}

#[test]
fn ac09_g_authorization_code_request_carries_verifier() {
    let c = cfg(OAuth2Grant::AuthorizationCode, OAuth2ClientAuth::Body);
    let req = token_request(
        &TokenGrant::AuthorizationCode {
            code: "c1".to_owned(),
            verifier: Some(RFC7636_VERIFIER.to_owned()),
        },
        &c,
    );
    assert_eq!(form(&req, "grant_type"), Some("authorization_code"));
    assert_eq!(form(&req, "code"), Some("c1"));
    assert_eq!(form(&req, "code_verifier"), Some(RFC7636_VERIFIER));
}

#[test]
fn uc43_password_and_device_code_requests() {
    let c = cfg(OAuth2Grant::Password, OAuth2ClientAuth::Body);
    let req = token_request(&TokenGrant::Password, &c);
    assert_eq!(form(&req, "grant_type"), Some("password"));
    assert_eq!(form(&req, "username"), Some("alice"));
    assert_eq!(form(&req, "password"), Some("pw"));

    let c = cfg(OAuth2Grant::DeviceCode, OAuth2ClientAuth::Body);
    let req = token_request(
        &TokenGrant::DeviceCode {
            device_code: "dc1".to_owned(),
        },
        &c,
    );
    assert_eq!(
        form(&req, "grant_type"),
        Some("urn:ietf:params:oauth:grant-type:device_code")
    );
    assert_eq!(form(&req, "device_code"), Some("dc1"));
}

#[test]
fn ac09_g_authorize_url_with_pkce() {
    let c = cfg(OAuth2Grant::AuthorizationCode, OAuth2ClientAuth::Body);
    let url = Url::parse(&authorize_url(&c, "st4te", Some(RFC7636_CHALLENGE))).expect("url");
    assert_eq!(
        url.as_str().split('?').next(),
        Some("http://127.0.0.1:9/authorize")
    );
    let q: Vec<(String, String)> = url.query_pairs().into_owned().collect();
    let get = |k: &str| q.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
    assert_eq!(get("response_type"), Some("code"));
    assert_eq!(get("client_id"), Some("cid"));
    assert_eq!(get("redirect_uri"), Some(CALLBACK));
    assert_eq!(get("state"), Some("st4te"));
    assert_eq!(get("scope"), Some("s"));
    assert_eq!(get("code_challenge"), Some(RFC7636_CHALLENGE));
    assert_eq!(get("code_challenge_method"), Some("S256"));
}

// ---- AC-12.h parsing ----

#[test]
fn ac12_h_token_response_expires_at_now_plus_expires_in() {
    let body = br#"{"access_token":"a","expires_in":3600,"refresh_token":"r"}"#;
    let tok = parse_token_response(200, body, now()).expect("token");
    assert_eq!(tok.access_token, "a");
    assert_eq!(tok.refresh_token.as_deref(), Some("r"));
    assert_eq!(tok.expires_at, Some(now() + Duration::from_secs(3600)));
}

#[test]
fn ac12_h_token_response_error_body() {
    let body = br#"{"error":"invalid_client","error_description":"bad client"}"#;
    assert_eq!(
        parse_token_response(400, body, now()),
        Err(OAuth2Error {
            status: 400,
            error: "invalid_client".to_owned(),
            description: Some("bad client".to_owned()),
        })
    );
    let err =
        parse_token_response(400, br#"{"error":"invalid_grant"}"#, now()).expect_err("error reply");
    assert_eq!(err.error, "invalid_grant");
    assert_eq!(err.description, None);
}

#[test]
fn ac12_h_device_response_default_interval() {
    let body = br#"{"device_code":"dc","user_code":"UC-1","verification_uri":"http://127.0.0.1:9/activate","expires_in":600}"#;
    let dev = parse_device_response(200, body).expect("device");
    assert_eq!(dev.device_code, "dc");
    assert_eq!(dev.user_code, "UC-1");
    assert_eq!(dev.verification_uri, "http://127.0.0.1:9/activate");
    assert_eq!(dev.verification_uri_complete, None);
    assert_eq!(dev.interval, Duration::from_secs(5));
    assert_eq!(dev.expires_in, Duration::from_secs(600));

    let body = br#"{"device_code":"dc","user_code":"U","verification_uri":"v","verification_uri_complete":"v?c=U","expires_in":600,"interval":7}"#;
    let dev = parse_device_response(200, body).expect("device");
    assert_eq!(dev.interval, Duration::from_secs(7));
    assert_eq!(dev.verification_uri_complete.as_deref(), Some("v?c=U"));
}

#[test]
fn ac12_h_poll_outcomes() {
    let five = Duration::from_secs(5);
    let poll = |body: &[u8]| poll_outcome(400, body, now(), five);
    assert_eq!(
        poll(br#"{"error":"authorization_pending"}"#),
        PollOutcome::Pending
    );
    assert_eq!(
        poll(br#"{"error":"slow_down"}"#),
        PollOutcome::SlowDown {
            interval: Duration::from_secs(10)
        }
    );
    assert_eq!(poll(br#"{"error":"access_denied"}"#), PollOutcome::Denied);
    assert_eq!(poll(br#"{"error":"expired_token"}"#), PollOutcome::Expired);
    match poll(br#"{"error":"invalid_client"}"#) {
        PollOutcome::Failed(e) => {
            assert_eq!(e.status, 400);
            assert_eq!(e.error, "invalid_client");
        }
        other => panic!("expected Failed, got {other:?}"),
    }
    match poll_outcome(
        200,
        br#"{"access_token":"a","token_type":"Bearer","expires_in":60}"#,
        now(),
        five,
    ) {
        PollOutcome::Token(t) => {
            assert_eq!(t.access_token, "a");
            assert_eq!(t.expires_at, Some(now() + Duration::from_secs(60)));
        }
        other => panic!("expected Token, got {other:?}"),
    }
}

#[test]
fn ac12_h_parse_callback_checks_state() {
    assert_eq!(
        parse_callback("code=c1&state=s1", "s1").as_deref(),
        Ok("c1")
    );
    assert_eq!(
        parse_callback("state=s1&code=c%2F1", "s1").as_deref(),
        Ok("c/1")
    );
    assert!(parse_callback("code=c1&state=evil", "s1").is_err());
}
