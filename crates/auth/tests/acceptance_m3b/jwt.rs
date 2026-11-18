//! AC-12.e: self-signed JWT (HS/RS/ES) verified independently with `ring`.

use ring::rand::SystemRandom;
use ring::signature::{self, EcdsaKeyPair, KeyPair, RsaKeyPair};
use sendrook_auth::jwt::{self, JwtInput};
use sendrook_model::JwtAlgorithm;
use serde_json::Value;

use crate::common::{at, b64url, b64url_decode, fixture, hmac_sha256, pem_der};

/// RFC 7515 A.1 JWK `k`.
const A1_KEY: &str =
    "AyM1SysPpbyDfgZld3umj1qzKObwVMkoqQ-EstJQLr_T-1qS0gZH75aKtMN3Yj0iPS4hcgUuTwjAzZr1Z9CAow";
const A1_HEADER: &str = "{\"typ\":\"JWT\",\r\n \"alg\":\"HS256\"}";
const A1_PAYLOAD: &str =
    "{\"iss\":\"joe\",\r\n \"exp\":1300819380,\r\n \"http://example.com/is_root\":true}";
const NOW: u64 = 1_700_000_000;

fn hs(alg: JwtAlgorithm, secret: &[u8], header: Option<&str>, payload: &str) -> String {
    jwt::sign(
        &JwtInput {
            algorithm: alg,
            secret: Some(secret.to_vec()),
            private_key_pem: None,
            header_json: header.map(str::to_string),
            payload_json: payload.into(),
        },
        at(NOW),
    )
    .unwrap()
}

fn with_key(
    alg: JwtAlgorithm,
    pem: &str,
    payload: &str,
) -> Result<String, sendrook_auth::AuthError> {
    jwt::sign(
        &JwtInput {
            algorithm: alg,
            secret: None,
            private_key_pem: Some(pem.into()),
            header_json: None,
            payload_json: payload.into(),
        },
        at(NOW),
    )
}

/// `(header json, payload json, signing input, signature bytes)`.
fn split(token: &str) -> (Value, Value, String, Vec<u8>) {
    let parts: Vec<&str> = token.split('.').collect();
    assert_eq!(parts.len(), 3, "{token}");
    for p in &parts {
        assert!(!p.contains('='), "no padding: {token}");
        assert!(!p.contains('+') && !p.contains('/'), "base64url: {token}");
    }
    let header = serde_json::from_slice(&b64url_decode(parts[0])).unwrap();
    let payload = serde_json::from_slice(&b64url_decode(parts[1])).unwrap();
    (
        header,
        payload,
        format!("{}.{}", parts[0], parts[1]),
        b64url_decode(parts[2]),
    )
}

#[test]
fn ac12_e_rfc7515_a1_key_fixture_reproduces_rfc_signature() {
    let input = "eyJ0eXAiOiJKV1QiLA0KICJhbGciOiJIUzI1NiJ9.eyJpc3MiOiJqb2UiLA0KICJleHAiOjEzMDA4MTkzODAsDQogImh0dHA6Ly9leGFtcGxlLmNvbS9pc19yb290Ijp0cnVlfQ";
    let sig = hmac_sha256(&b64url_decode(A1_KEY), input.as_bytes());
    assert_eq!(b64url(&sig), "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk");
}

#[test]
fn ac12_e_hs256_rfc7515_a1_verifies_with_rfc_key_and_adds_iat() {
    let key = b64url_decode(A1_KEY);
    let token = hs(JwtAlgorithm::Hs256, &key, Some(A1_HEADER), A1_PAYLOAD);
    let (header, payload, input, sig) = split(&token);
    assert_eq!(header["alg"], "HS256");
    assert_eq!(sig, hmac_sha256(&key, input.as_bytes()));
    assert_eq!(payload["iss"], "joe");
    assert_eq!(payload["exp"], 1_300_819_380);
    assert_eq!(payload["http://example.com/is_root"], true);
    assert_eq!(payload["iat"], NOW, "iat added from the injected clock");
}

#[test]
fn ac12_e_existing_iat_is_kept() {
    let token = hs(JwtAlgorithm::Hs256, b"k", None, r#"{"sub":"a","iat":42}"#);
    let (header, payload, _, _) = split(&token);
    assert_eq!(header["alg"], "HS256");
    assert_eq!(payload["iat"], 42);
}

#[test]
fn ac12_e_hs384_hs512_verify() {
    for (alg, name, algo) in [
        (JwtAlgorithm::Hs384, "HS384", ring::hmac::HMAC_SHA384),
        (JwtAlgorithm::Hs512, "HS512", ring::hmac::HMAC_SHA512),
    ] {
        let token = hs(alg, b"secret-key", None, r#"{"sub":"1"}"#);
        let (header, payload, input, sig) = split(&token);
        assert_eq!(header["alg"], name);
        assert_eq!(payload["sub"], "1");
        ring::hmac::verify(
            &ring::hmac::Key::new(algo, b"secret-key"),
            input.as_bytes(),
            &sig,
        )
        .unwrap_or_else(|_| panic!("{name} signature"));
    }
}

#[test]
fn ac12_e_rs256_rs384_rs512_rfc7515_a2_key_verify() {
    let pem = fixture("jwt/rsa_rfc7515_a2.pem");
    let pair = RsaKeyPair::from_pkcs8(&pem_der(&pem)).unwrap();
    let public = pair.public().as_ref().to_vec();
    for (alg, name, verify) in [
        (
            JwtAlgorithm::Rs256,
            "RS256",
            &signature::RSA_PKCS1_2048_8192_SHA256,
        ),
        (
            JwtAlgorithm::Rs384,
            "RS384",
            &signature::RSA_PKCS1_2048_8192_SHA384,
        ),
        (
            JwtAlgorithm::Rs512,
            "RS512",
            &signature::RSA_PKCS1_2048_8192_SHA512,
        ),
    ] {
        let token = with_key(alg, &pem, A1_PAYLOAD).unwrap();
        let (header, payload, input, sig) = split(&token);
        assert_eq!(header["alg"], name);
        assert_eq!(payload["iss"], "joe");
        signature::UnparsedPublicKey::new(verify, &public)
            .verify(input.as_bytes(), &sig)
            .unwrap_or_else(|_| panic!("{name} signature"));
    }
}

#[test]
fn ac12_e_es256_es384_verify() {
    let rng = SystemRandom::new();
    for (alg, name, file, signing, verify) in [
        (
            JwtAlgorithm::Es256,
            "ES256",
            "jwt/ec_p256_rfc7515_a3.pem",
            &signature::ECDSA_P256_SHA256_FIXED_SIGNING,
            &signature::ECDSA_P256_SHA256_FIXED,
        ),
        (
            JwtAlgorithm::Es384,
            "ES384",
            "jwt/ec_p384.pem",
            &signature::ECDSA_P384_SHA384_FIXED_SIGNING,
            &signature::ECDSA_P384_SHA384_FIXED,
        ),
    ] {
        let pem = fixture(file);
        let pair = EcdsaKeyPair::from_pkcs8(signing, &pem_der(&pem), &rng).unwrap();
        let token = with_key(alg, &pem, r#"{"sub":"e"}"#).unwrap();
        let (header, _, input, sig) = split(&token);
        assert_eq!(header["alg"], name);
        signature::UnparsedPublicKey::new(verify, pair.public_key().as_ref())
            .verify(input.as_bytes(), &sig)
            .unwrap_or_else(|_| panic!("{name} signature"));
    }
}

#[test]
fn ac12_e_es256_key_generated_in_test_verifies() {
    let rng = SystemRandom::new();
    let pkcs8 =
        EcdsaKeyPair::generate_pkcs8(&signature::ECDSA_P256_SHA256_FIXED_SIGNING, &rng).unwrap();
    let pem = format!(
        "-----BEGIN PRIVATE KEY-----\n{}\n-----END PRIVATE KEY-----\n",
        crate::common::b64(pkcs8.as_ref())
    );
    let pair = EcdsaKeyPair::from_pkcs8(
        &signature::ECDSA_P256_SHA256_FIXED_SIGNING,
        pkcs8.as_ref(),
        &rng,
    )
    .unwrap();
    let token = with_key(JwtAlgorithm::Es256, &pem, r#"{"a":1}"#).unwrap();
    let (_, _, input, sig) = split(&token);
    signature::UnparsedPublicKey::new(
        &signature::ECDSA_P256_SHA256_FIXED,
        pair.public_key().as_ref(),
    )
    .verify(input.as_bytes(), &sig)
    .unwrap();
}

#[test]
fn ac12_e_sec1_ec_key_is_key_invalid() {
    let pem = fixture("jwt/ec_p256_sec1.pem");
    assert!(pem.contains("BEGIN EC PRIVATE KEY"));
    let err = with_key(JwtAlgorithm::Es256, &pem, r#"{"a":1}"#).unwrap_err();
    assert_eq!(err.code(), "auth.jwt_key_invalid");
}

#[test]
fn ac12_e_non_object_claims_are_claims_invalid() {
    for payload in ["[1,2]", "\"s\"", "not json"] {
        let err = jwt::sign(
            &JwtInput {
                algorithm: JwtAlgorithm::Hs256,
                secret: Some(b"k".to_vec()),
                private_key_pem: None,
                header_json: None,
                payload_json: payload.into(),
            },
            at(NOW),
        )
        .unwrap_err();
        assert_eq!(err.code(), "auth.jwt_claims_invalid", "{payload}");
    }
}
