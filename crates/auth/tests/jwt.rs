//! AC-12.e — self-signed JWT (RFC 7515 A.1/A.2/A.3 keys, HS/RS/ES families).

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use ring::signature::{self, KeyPair as _};
use sendrook_auth::jwt::{JwtInput, sign};
use sendrook_model::JwtAlgorithm;
use serde_json::Value;

const RFC_A1_HEADER: &str = "{\"typ\":\"JWT\",\r\n \"alg\":\"HS256\"}";
const RFC_PAYLOAD: &str =
    "{\"iss\":\"joe\",\r\n \"exp\":1300819380,\r\n \"http://example.com/is_root\":true}";
const RFC_A1_KEY: &str =
    "AyM1SysPpbyDfgZld3umj1qzKObwVMkoqQ-EstJQLr_T-1qS0gZH75aKtMN3Yj0iPS4hcgUuTwjAzZr1Z9CAow";
const RFC_A1_SIGNATURE: &str = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
const RFC_A2_N: &str = "ofgWCuLjybRlzo0tZWJjNiuSfb4p4fAkd_wWJcyQoTbji9k0l8W26mPddxHmfHQp-Vaw-4qPCJrcS2mJPMEzP1Pt0Bm4d4QlL-yRT-SFd2lZS-pCgNMsD1W_YpRPEwOWvG6b32690r2jZ47soMZo9wGzjb_7OMg0LOL-bSf63kpaSHSXndS5z5rexMdbBYUsLA9e-KXBdQOS-UTo7WTBEMa2R2CapHg665xsmtdVMTBQY4uDZlxvb3qCo5ZwKh9kG4LT6_I5IhlJH7aGhyxXFvUK-DWNmoudF8NAco9_h9iaGNj8q2ethFkMLs91kzk2PAcDTW9gb54h4FRWyuXpoQ";
const RFC_A2_SIGNATURE: &str = "cC4hiUPoj9Eetdgtv3hF80EGrhuB__dzERat0XF9g2VtQgr9PJbu3XOiZj5RZmh7AAuHIm4Bh-0Qc_lF5YKt_O8W2Fp5jujGbds9uJdbF9CUAr7t1dnZcAcQjbKBYNX4BAynRFdiuB--f_nZLgrnbyTyWzO75vRK5h6xBArLIARNPvkSjtQBMHlb1L07Qe7K0GarZRmB_eSN9383LcOLn6_dO--xi12jzDwusC-eOkHWEsqtFZESc6BfI7noOPqvhJ1phCnvWh6IeYI2w9QOYEUipUTI8np6LbgGY9Fs98rqVt5AXLIhWkWywlVmtVrBp0igcN_IoypGlUPQGe77Rw";
const RFC_A3_X: &str = "f83OJ3D2xF1Bg8vub9tLe1gHMzV76e8Tus9uPHvRVEU";
const RFC_A3_Y: &str = "x_FEzRu9m36HLN_tue659LNpXW6pCyStikYjKIWI5a0";

const RSA_A2_PEM: &str = include_str!("fixtures/jwt/rsa_rfc7515_a2.pem");
const EC_P256_A3_PEM: &str = include_str!("fixtures/jwt/ec_p256_rfc7515_a3.pem");
const EC_P384_PEM: &str = include_str!("fixtures/jwt/ec_p384.pem");
const EC_P256_SEC1_PEM: &str = include_str!("fixtures/jwt/ec_p256_sec1.pem");

const NOW_SECS: u64 = 1_300_819_000;

fn now() -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(NOW_SECS)
}

fn b64url(s: &str) -> Vec<u8> {
    URL_SAFE_NO_PAD.decode(s).expect("base64url segment")
}

fn pem_der(pem: &str) -> Vec<u8> {
    let body: String = pem
        .lines()
        .filter(|l| !l.starts_with("-----"))
        .collect::<Vec<_>>()
        .concat();
    STANDARD.decode(body).expect("pem body")
}

fn input(algorithm: JwtAlgorithm) -> JwtInput {
    JwtInput {
        algorithm,
        secret: None,
        private_key_pem: None,
        header_json: None,
        payload_json: RFC_PAYLOAD.to_owned(),
    }
}

fn hmac_input(algorithm: JwtAlgorithm, secret: Vec<u8>) -> JwtInput {
    JwtInput {
        secret: Some(secret),
        ..input(algorithm)
    }
}

fn pem_input(algorithm: JwtAlgorithm, pem: &str) -> JwtInput {
    JwtInput {
        private_key_pem: Some(pem.to_owned()),
        ..input(algorithm)
    }
}

/// `(signing input, header, payload, signature bytes)` of a compact JWS.
fn parts(jwt: &str) -> (String, Value, Value, Vec<u8>) {
    let segs: Vec<&str> = jwt.split('.').collect();
    assert_eq!(segs.len(), 3, "compact JWS has 3 segments: {jwt}");
    for seg in &segs {
        assert!(
            !seg.contains('=') && !seg.contains('+') && !seg.contains('/'),
            "segment must be base64url without padding: {seg}"
        );
    }
    let header = serde_json::from_slice(&b64url(segs[0])).expect("header json");
    let payload = serde_json::from_slice(&b64url(segs[1])).expect("payload json");
    (
        format!("{}.{}", segs[0], segs[1]),
        header,
        payload,
        b64url(segs[2]),
    )
}

fn assert_rfc_claims_with_iat(payload: &Value) {
    assert_eq!(payload["iss"], "joe");
    assert_eq!(payload["exp"], 1_300_819_380);
    assert_eq!(payload["http://example.com/is_root"], true);
    assert_eq!(payload["iat"], NOW_SECS);
}

#[test]
fn ac12_e_rfc7515_a1_fixture_key_pins_rfc_signature() {
    // Pins the A.1 key/bytes used below to the RFC value.
    let key = ring::hmac::Key::new(ring::hmac::HMAC_SHA256, &b64url(RFC_A1_KEY));
    let signing_input = format!(
        "{}.{}",
        URL_SAFE_NO_PAD.encode(RFC_A1_HEADER),
        URL_SAFE_NO_PAD.encode(RFC_PAYLOAD)
    );
    let tag = ring::hmac::sign(&key, signing_input.as_bytes());
    assert_eq!(URL_SAFE_NO_PAD.encode(tag.as_ref()), RFC_A1_SIGNATURE);
}

#[test]
fn ac12_e_rfc7515_a1_hs256_signs_with_rfc_key() {
    let cfg = JwtInput {
        header_json: Some(RFC_A1_HEADER.to_owned()),
        ..hmac_input(JwtAlgorithm::Hs256, b64url(RFC_A1_KEY))
    };
    let jwt = sign(&cfg, now()).expect("sign HS256");
    let (signing_input, header, payload, sig) = parts(&jwt);
    assert_eq!(header["typ"], "JWT");
    assert_eq!(header["alg"], "HS256");
    assert_rfc_claims_with_iat(&payload);
    let key = ring::hmac::Key::new(ring::hmac::HMAC_SHA256, &b64url(RFC_A1_KEY));
    ring::hmac::verify(&key, signing_input.as_bytes(), &sig).expect("HS256 verifies");
}

#[test]
fn ac12_e_rfc7515_a2_fixture_key_pins_rfc_signature() {
    // The PKCS#8 fixture is the RFC A.2 JWK; RS256 is deterministic.
    let pair = signature::RsaKeyPair::from_pkcs8(&pem_der(RSA_A2_PEM)).expect("pkcs8 rsa");
    let signing_input = format!(
        "{}.{}",
        URL_SAFE_NO_PAD.encode("{\"alg\":\"RS256\"}"),
        URL_SAFE_NO_PAD.encode(RFC_PAYLOAD)
    );
    let mut sig = vec![0u8; pair.public().modulus_len()];
    pair.sign(
        &signature::RSA_PKCS1_SHA256,
        &ring::rand::SystemRandom::new(),
        signing_input.as_bytes(),
        &mut sig,
    )
    .expect("rsa sign");
    assert_eq!(URL_SAFE_NO_PAD.encode(&sig), RFC_A2_SIGNATURE);
}

#[test]
fn ac12_e_rfc7515_a2_rs256_verifies_with_rfc_public_key() {
    let cfg = JwtInput {
        header_json: Some("{\"alg\":\"RS256\"}".to_owned()),
        ..pem_input(JwtAlgorithm::Rs256, RSA_A2_PEM)
    };
    let jwt = sign(&cfg, now()).expect("sign RS256");
    let (signing_input, _, payload, sig) = parts(&jwt);
    assert_rfc_claims_with_iat(&payload);
    let public = signature::RsaPublicKeyComponents {
        n: b64url(RFC_A2_N),
        e: vec![1, 0, 1],
    };
    public
        .verify(
            &signature::RSA_PKCS1_2048_8192_SHA256,
            signing_input.as_bytes(),
            &sig,
        )
        .expect("RS256 verifies with RFC n/e");
}

#[test]
fn ac12_e_rfc7515_a3_es256_verifies_with_rfc_public_key() {
    let jwt = sign(&pem_input(JwtAlgorithm::Es256, EC_P256_A3_PEM), now()).expect("sign ES256");
    let (signing_input, header, payload, sig) = parts(&jwt);
    assert_eq!(header["alg"], "ES256");
    assert_rfc_claims_with_iat(&payload);
    let mut point = vec![0x04];
    point.extend(b64url(RFC_A3_X));
    point.extend(b64url(RFC_A3_Y));
    signature::UnparsedPublicKey::new(&signature::ECDSA_P256_SHA256_FIXED, point)
        .verify(signing_input.as_bytes(), &sig)
        .expect("ES256 verifies with RFC x/y");
}

#[test]
fn ac12_e_es384_verifies() {
    let jwt = sign(&pem_input(JwtAlgorithm::Es384, EC_P384_PEM), now()).expect("sign ES384");
    let (signing_input, header, _, sig) = parts(&jwt);
    assert_eq!(header["alg"], "ES384");
    let pair = signature::EcdsaKeyPair::from_pkcs8(
        &signature::ECDSA_P384_SHA384_FIXED_SIGNING,
        &pem_der(EC_P384_PEM),
        &ring::rand::SystemRandom::new(),
    )
    .expect("pkcs8 p384");
    signature::UnparsedPublicKey::new(
        &signature::ECDSA_P384_SHA384_FIXED,
        pair.public_key().as_ref(),
    )
    .verify(signing_input.as_bytes(), &sig)
    .expect("ES384 verifies");
}

#[test]
fn ac12_e_hs384_hs512_verify() {
    let secret = b"a-shared-secret".to_vec();
    for (alg, name, ring_alg) in [
        (JwtAlgorithm::Hs384, "HS384", ring::hmac::HMAC_SHA384),
        (JwtAlgorithm::Hs512, "HS512", ring::hmac::HMAC_SHA512),
    ] {
        let jwt = sign(&hmac_input(alg, secret.clone()), now()).expect("sign HS");
        let (signing_input, header, payload, sig) = parts(&jwt);
        assert_eq!(header["alg"], name);
        assert_rfc_claims_with_iat(&payload);
        let key = ring::hmac::Key::new(ring_alg, &secret);
        ring::hmac::verify(&key, signing_input.as_bytes(), &sig).expect("HS verifies");
    }
}

#[test]
fn ac12_e_rs384_rs512_verify() {
    let pair = signature::RsaKeyPair::from_pkcs8(&pem_der(RSA_A2_PEM)).expect("pkcs8 rsa");
    let public = pair.public_key().as_ref().to_vec();
    for (alg, name, verify_alg) in [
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
        let jwt = sign(&pem_input(alg, RSA_A2_PEM), now()).expect("sign RS");
        let (signing_input, header, _, sig) = parts(&jwt);
        assert_eq!(header["alg"], name);
        signature::UnparsedPublicKey::new(verify_alg, &public)
            .verify(signing_input.as_bytes(), &sig)
            .expect("RS verifies");
    }
}

#[test]
fn ac12_e_extra_header_fields_kept_and_alg_set() {
    let cfg = JwtInput {
        header_json: Some("{\"kid\":\"k1\"}".to_owned()),
        ..hmac_input(JwtAlgorithm::Hs256, b"s".to_vec())
    };
    let (_, header, _, _) = parts(&sign(&cfg, now()).expect("sign"));
    assert_eq!(header["kid"], "k1");
    assert_eq!(header["alg"], "HS256");
}

#[test]
fn ac12_e_sec1_ec_key_is_jwt_key_invalid() {
    let err = sign(&pem_input(JwtAlgorithm::Es256, EC_P256_SEC1_PEM), now())
        .expect_err("SEC1 key rejected");
    assert_eq!(err.code(), "auth.jwt_key_invalid");
}

#[test]
fn ac12_e_payload_not_object_is_jwt_claims_invalid() {
    for payload in ["[1,2]", "\"joe\"", "not json"] {
        let cfg = JwtInput {
            payload_json: payload.to_owned(),
            ..hmac_input(JwtAlgorithm::Hs256, b"s".to_vec())
        };
        let err = sign(&cfg, now()).expect_err("non-object payload rejected");
        assert_eq!(err.code(), "auth.jwt_claims_invalid", "payload {payload}");
    }
}

#[test]
fn ac12_e_missing_iat_is_injected_existing_iat_kept() {
    let (_, _, payload, _) =
        parts(&sign(&hmac_input(JwtAlgorithm::Hs256, b"s".to_vec()), now()).expect("sign"));
    assert_eq!(payload["iat"], NOW_SECS);

    let with_iat = "{\"sub\":\"u\",\"iat\":5}";
    let cfg = JwtInput {
        payload_json: with_iat.to_owned(),
        ..hmac_input(JwtAlgorithm::Hs256, b"s".to_vec())
    };
    let jwt = sign(&cfg, now()).expect("sign");
    let (_, _, payload, _) = parts(&jwt);
    assert_eq!(payload["iat"], 5);
    assert_eq!(payload["sub"], "u");
}
