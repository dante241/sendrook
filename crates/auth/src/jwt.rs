//! Self-signed JWT (RFC 7515/7519): HS*, RS*, ES*.

use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ring::rand::SystemRandom;
use ring::signature::{self, EcdsaKeyPair, RsaKeyPair};
use rustls_pki_types::PrivatePkcs8KeyDer;
use rustls_pki_types::pem::PemObject as _;
use sendrook_model::JwtAlgorithm;
use serde_json::{Map, Value};

use crate::AuthError;

#[derive(Clone, PartialEq, Eq)]
pub struct JwtInput {
    pub algorithm: JwtAlgorithm,
    /// HMAC key bytes (HS*).
    pub secret: Option<Vec<u8>>,
    /// PKCS#8 PEM (RS*/ES*).
    pub private_key_pem: Option<String>,
    /// Extra header fields as a JSON object.
    pub header_json: Option<String>,
    /// Claims as a JSON object; `iat` is added when missing.
    pub payload_json: String,
}

/// Compact `header.payload.signature`, base64url without padding.
pub fn sign(cfg: &JwtInput, now: SystemTime) -> Result<String, AuthError> {
    let mut header = match &cfg.header_json {
        Some(json) => object(json, "header")?,
        None => Map::new(),
    };
    header.insert("alg".into(), Value::from(alg_name(cfg.algorithm)));
    header.entry("typ").or_insert_with(|| Value::from("JWT"));

    let mut claims = object(&cfg.payload_json, "payload")?;
    if !claims.contains_key("iat") {
        let secs = now
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or_default();
        claims.insert("iat".into(), Value::from(secs));
    }

    let signing_input = format!("{}.{}", encode_json(&header)?, encode_json(&claims)?);
    let sig = signature_bytes(cfg, signing_input.as_bytes())?;
    Ok(format!("{signing_input}.{}", URL_SAFE_NO_PAD.encode(sig)))
}

fn alg_name(alg: JwtAlgorithm) -> &'static str {
    match alg {
        JwtAlgorithm::Hs256 => "HS256",
        JwtAlgorithm::Hs384 => "HS384",
        JwtAlgorithm::Hs512 => "HS512",
        JwtAlgorithm::Rs256 => "RS256",
        JwtAlgorithm::Rs384 => "RS384",
        JwtAlgorithm::Rs512 => "RS512",
        JwtAlgorithm::Es256 => "ES256",
        JwtAlgorithm::Es384 => "ES384",
    }
}

fn object(json: &str, what: &str) -> Result<Map<String, Value>, AuthError> {
    match serde_json::from_str(json) {
        Ok(Value::Object(map)) => Ok(map),
        Ok(_) => Err(AuthError::JwtClaimsInvalid(format!(
            "{what} is not a JSON object"
        ))),
        Err(e) => Err(AuthError::JwtClaimsInvalid(format!(
            "{what} is not valid JSON (line {}, column {})",
            e.line(),
            e.column()
        ))),
    }
}

fn encode_json(map: &Map<String, Value>) -> Result<String, AuthError> {
    serde_json::to_vec(map)
        .map(|bytes| URL_SAFE_NO_PAD.encode(bytes))
        .map_err(|_| AuthError::JwtClaimsInvalid("cannot serialize JSON".into()))
}

fn signature_bytes(cfg: &JwtInput, msg: &[u8]) -> Result<Vec<u8>, AuthError> {
    let hmac = |alg| {
        let secret = cfg
            .secret
            .as_deref()
            .ok_or_else(|| AuthError::JwtKeyInvalid("HMAC secret is missing".into()))?;
        Ok(ring::hmac::sign(&ring::hmac::Key::new(alg, secret), msg)
            .as_ref()
            .to_vec())
    };
    match cfg.algorithm {
        JwtAlgorithm::Hs256 => hmac(ring::hmac::HMAC_SHA256),
        JwtAlgorithm::Hs384 => hmac(ring::hmac::HMAC_SHA384),
        JwtAlgorithm::Hs512 => hmac(ring::hmac::HMAC_SHA512),
        JwtAlgorithm::Rs256 => rsa(cfg, &signature::RSA_PKCS1_SHA256, msg),
        JwtAlgorithm::Rs384 => rsa(cfg, &signature::RSA_PKCS1_SHA384, msg),
        JwtAlgorithm::Rs512 => rsa(cfg, &signature::RSA_PKCS1_SHA512, msg),
        JwtAlgorithm::Es256 => ecdsa(cfg, &signature::ECDSA_P256_SHA256_FIXED_SIGNING, msg),
        JwtAlgorithm::Es384 => ecdsa(cfg, &signature::ECDSA_P384_SHA384_FIXED_SIGNING, msg),
    }
}

/// DER of a `BEGIN PRIVATE KEY` (PKCS#8) PEM; SEC1/PKCS#1 PEMs are rejected.
fn pkcs8_der(cfg: &JwtInput) -> Result<PrivatePkcs8KeyDer<'static>, AuthError> {
    let pem = cfg
        .private_key_pem
        .as_deref()
        .ok_or_else(|| AuthError::JwtKeyInvalid("private key is missing".into()))?;
    PrivatePkcs8KeyDer::from_pem_slice(pem.as_bytes()).map_err(|_| {
        AuthError::JwtKeyInvalid(
            "expected a PKCS#8 PEM (BEGIN PRIVATE KEY); convert with `openssl pkcs8 -topk8 -nocrypt`"
                .into(),
        )
    })
}

fn rsa(
    cfg: &JwtInput,
    alg: &'static dyn signature::RsaEncoding,
    msg: &[u8],
) -> Result<Vec<u8>, AuthError> {
    let der = pkcs8_der(cfg)?;
    let pair = RsaKeyPair::from_pkcs8(der.secret_pkcs8_der())
        .map_err(|_| AuthError::JwtKeyInvalid("not an RSA PKCS#8 key".into()))?;
    let mut sig = vec![0u8; pair.public().modulus_len()];
    pair.sign(alg, &SystemRandom::new(), msg, &mut sig)
        .map_err(|_| AuthError::JwtKeyInvalid("RSA signing failed".into()))?;
    Ok(sig)
}

fn ecdsa(
    cfg: &JwtInput,
    alg: &'static signature::EcdsaSigningAlgorithm,
    msg: &[u8],
) -> Result<Vec<u8>, AuthError> {
    let der = pkcs8_der(cfg)?;
    let rng = SystemRandom::new();
    let pair = EcdsaKeyPair::from_pkcs8(alg, der.secret_pkcs8_der(), &rng)
        .map_err(|_| AuthError::JwtKeyInvalid("not an EC PKCS#8 key for this curve".into()))?;
    pair.sign(&rng, msg)
        .map(|sig| sig.as_ref().to_vec())
        .map_err(|_| AuthError::JwtKeyInvalid("ECDSA signing failed".into()))
}
