//! HTTP Digest vectors: RFC 7616 §3.9.1, RFC 2617 §3.5; `-sess` and `auth-int`
//! values were computed independently (Python hashlib) from the same inputs.

use std::collections::HashMap;

use sendrook_auth::digest::{Challenge, DigestCredentials, parse_challenges, respond};
use sendrook_model::DigestAlgorithm;

const RFC7616_REALM: &str = "http-auth@example.org";
const RFC7616_NONCE: &str = "7ypf/xlj9XXwfDPEoM4URrv/xwf94BcCAzFZH4GiTo0v";
const RFC7616_OPAQUE: &str = "FQhe/qaU925kfnzjCev0ciny7QMkPqMAFRtzCUYo5tdS";
const RFC7616_CNONCE: &str = "f2/wE4q74E6zIJEtWaHKaf5wv/H5QzzpXusqGemxURZJ";

fn mufasa() -> DigestCredentials {
    DigestCredentials {
        username: "Mufasa".into(),
        password: "Circle of Life".into(),
    }
}

fn rfc7616_challenge(algorithm: DigestAlgorithm) -> Challenge {
    Challenge {
        realm: RFC7616_REALM.into(),
        nonce: RFC7616_NONCE.into(),
        opaque: Some(RFC7616_OPAQUE.into()),
        algorithm,
        qop: vec!["auth".into(), "auth-int".into()],
        stale: false,
    }
}

/// Parameters of an `Authorization: Digest …` value. Values keep whether they were quoted.
fn params(header: &str) -> HashMap<String, (String, bool)> {
    let rest = header
        .strip_prefix("Digest ")
        .unwrap_or_else(|| panic!("not a Digest header: {header}"));
    let mut out = HashMap::new();
    let mut chars = rest.chars().peekable();
    loop {
        while matches!(chars.peek(), Some(' ' | ',')) {
            chars.next();
        }
        let mut name = String::new();
        while let Some(&c) = chars.peek() {
            if c == '=' {
                break;
            }
            name.push(c);
            chars.next();
        }
        if name.is_empty() {
            break;
        }
        assert_eq!(chars.next(), Some('='), "param {name} without value");
        let mut value = String::new();
        let quoted = chars.peek() == Some(&'"');
        if quoted {
            chars.next();
            while let Some(c) = chars.next() {
                match c {
                    '\\' => value.extend(chars.next()),
                    '"' => break,
                    _ => value.push(c),
                }
            }
        } else {
            while let Some(&c) = chars.peek() {
                if c == ',' {
                    break;
                }
                value.push(c);
                chars.next();
            }
        }
        out.insert(name.trim().to_ascii_lowercase(), (value, quoted));
    }
    out
}

fn get<'a>(p: &'a HashMap<String, (String, bool)>, name: &str) -> &'a str {
    &p.get(name)
        .unwrap_or_else(|| panic!("missing param {name}"))
        .0
}

#[test]
fn ac12_b_rfc7616_md5() {
    let h = respond(
        &rfc7616_challenge(DigestAlgorithm::Md5),
        &mufasa(),
        "GET",
        "/dir/index.html",
        b"",
        RFC7616_CNONCE,
        1,
    )
    .expect("respond");
    let p = params(&h);
    assert_eq!(get(&p, "response"), "8ca523f5e9506fed4657c9700eebdbec");
    assert_eq!(get(&p, "username"), "Mufasa");
    assert_eq!(get(&p, "realm"), RFC7616_REALM);
    assert_eq!(get(&p, "nonce"), RFC7616_NONCE);
    assert_eq!(get(&p, "uri"), "/dir/index.html");
    assert_eq!(get(&p, "cnonce"), RFC7616_CNONCE);
    assert_eq!(get(&p, "opaque"), RFC7616_OPAQUE);
    assert!(get(&p, "algorithm").eq_ignore_ascii_case("MD5"));
    // RFC 7616 §3.4: qop and nc are unquoted tokens.
    assert_eq!(p["qop"], ("auth".to_string(), false));
    assert_eq!(p["nc"], ("00000001".to_string(), false));
}

#[test]
fn ac12_b_rfc7616_sha256() {
    let h = respond(
        &rfc7616_challenge(DigestAlgorithm::Sha256),
        &mufasa(),
        "GET",
        "/dir/index.html",
        b"",
        RFC7616_CNONCE,
        1,
    )
    .expect("respond");
    let p = params(&h);
    assert_eq!(
        get(&p, "response"),
        "753927fa0e85d155564e2e272a28d1802ca10daf4496794697cf8db5856cb6c1"
    );
    assert!(get(&p, "algorithm").eq_ignore_ascii_case("SHA-256"));
    assert_eq!(get(&p, "qop"), "auth");
}

#[test]
fn ac12_b_rfc7616_parsed_header_round_trip() {
    let header = format!(
        "Digest realm=\"{RFC7616_REALM}\", qop=\"auth, auth-int\", algorithm=SHA-256, \
         nonce=\"{RFC7616_NONCE}\", opaque=\"{RFC7616_OPAQUE}\""
    );
    let chs = parse_challenges(&header).expect("parse");
    assert_eq!(chs, vec![rfc7616_challenge(DigestAlgorithm::Sha256)]);
    let h = respond(
        &chs[0],
        &mufasa(),
        "GET",
        "/dir/index.html",
        b"",
        RFC7616_CNONCE,
        1,
    )
    .expect("respond");
    assert_eq!(
        get(&params(&h), "response"),
        "753927fa0e85d155564e2e272a28d1802ca10daf4496794697cf8db5856cb6c1"
    );
}

#[test]
fn ac12_b_rfc2617_md5() {
    let header = "Digest realm=\"testrealm@host.com\", qop=\"auth,auth-int\", \
                  nonce=\"dcd98b7102dd2f0e8b11d0f600bfb0c093\", \
                  opaque=\"5ccc069c403ebaf9f0171e9517f40e41\"";
    let chs = parse_challenges(header).expect("parse");
    assert_eq!(chs.len(), 1);
    assert_eq!(
        chs[0].algorithm,
        DigestAlgorithm::Md5,
        "absent algorithm = MD5"
    );
    let cred = DigestCredentials {
        username: "Mufasa".into(),
        password: "Circle Of Life".into(),
    };
    let h = respond(&chs[0], &cred, "GET", "/dir/index.html", b"", "0a4f113b", 1).expect("respond");
    let p = params(&h);
    assert_eq!(get(&p, "response"), "6629fae49393a05397450978507c4ef1");
    assert_eq!(get(&p, "opaque"), "5ccc069c403ebaf9f0171e9517f40e41");
}

#[test]
fn ac12_b_sess_variants() {
    for (alg, token, expected) in [
        (
            DigestAlgorithm::Md5Sess,
            "MD5-sess",
            "e783283f46242139c486a698fec7211d",
        ),
        (
            DigestAlgorithm::Sha256Sess,
            "SHA-256-sess",
            "2fd51b3a77ad75bad6afad6003e818d767133c46d9e2749e7f5232ae1ea3efd7",
        ),
    ] {
        let h = respond(
            &rfc7616_challenge(alg),
            &mufasa(),
            "GET",
            "/dir/index.html",
            b"",
            RFC7616_CNONCE,
            1,
        )
        .expect("respond");
        let p = params(&h);
        assert_eq!(get(&p, "response"), expected, "{token}");
        assert!(get(&p, "algorithm").eq_ignore_ascii_case(token), "{token}");
    }
}

#[test]
fn ac12_b_auth_int_hashes_body() {
    let ch = Challenge {
        realm: "r".into(),
        nonce: "n1".into(),
        opaque: None,
        algorithm: DigestAlgorithm::Sha256,
        qop: vec!["auth-int".into()],
        stale: false,
    };
    let cred = DigestCredentials {
        username: "u".into(),
        password: "p".into(),
    };
    let h = respond(&ch, &cred, "POST", "/p", br#"{"a":1}"#, "c1", 1).expect("respond");
    let p = params(&h);
    assert_eq!(
        get(&p, "response"),
        "36c927596bde63987a1e11705cd2c5b85819d7736df1f1e9d8413ee62f9337fa"
    );
    assert_eq!(get(&p, "qop"), "auth-int");
    assert!(
        !p.contains_key("opaque"),
        "no opaque in challenge → none echoed"
    );
}

#[test]
fn ac12_b_nc_is_eight_hex_digits() {
    let ch = Challenge {
        realm: "r".into(),
        nonce: "n1".into(),
        opaque: None,
        algorithm: DigestAlgorithm::Md5,
        qop: vec!["auth".into()],
        stale: false,
    };
    let cred = DigestCredentials {
        username: "u".into(),
        password: "p".into(),
    };
    let h = respond(&ch, &cred, "GET", "/b", b"", "c1", 2).expect("respond");
    let p = params(&h);
    assert_eq!(get(&p, "nc"), "00000002");
    assert_eq!(get(&p, "uri"), "/b");
    assert_eq!(get(&p, "response"), "bb2f299113330fba5ae460d37ab456c1");
}

#[test]
fn ac12_c_picks_digest_among_schemes_and_prefers_auth() {
    let chs =
        parse_challenges(r#"Basic realm="a", Digest realm="b", nonce="n", qop="auth,auth-int""#)
            .expect("parse");
    assert_eq!(
        chs,
        vec![Challenge {
            realm: "b".into(),
            nonce: "n".into(),
            opaque: None,
            algorithm: DigestAlgorithm::Md5,
            qop: vec!["auth".into(), "auth-int".into()],
            stale: false,
        }]
    );
    let cred = DigestCredentials {
        username: "u".into(),
        password: "p".into(),
    };
    let h = respond(&chs[0], &cred, "POST", "/p", b"body", "c1", 1).expect("respond");
    assert_eq!(get(&params(&h), "qop"), "auth");
}

#[test]
fn ac12_c_multiple_digest_challenges() {
    let chs = parse_challenges(
        r#"Digest realm="r", nonce="a", algorithm=SHA-256-sess, stale=TRUE, Digest realm="r", nonce="b", algorithm=MD5-sess"#,
    )
    .expect("parse");
    assert_eq!(chs.len(), 2);
    assert_eq!(chs[0].nonce, "a");
    assert_eq!(chs[0].algorithm, DigestAlgorithm::Sha256Sess);
    assert!(chs[0].stale);
    assert_eq!(chs[1].nonce, "b");
    assert_eq!(chs[1].algorithm, DigestAlgorithm::Md5Sess);
    assert!(!chs[1].stale);
}

#[test]
fn ac12_c_quoted_string_escapes() {
    let chs = parse_challenges(r#"Digest realm="say \"hi\", a\\b", nonce="n""#).expect("parse");
    assert_eq!(chs.len(), 1);
    assert_eq!(chs[0].realm, r#"say "hi", a\b"#);
    assert_eq!(chs[0].nonce, "n");
}

#[test]
fn ac12_c_missing_nonce_is_invalid() {
    let err = parse_challenges(r#"Digest realm="r", qop="auth""#).expect_err("must fail");
    assert_eq!(err.code(), "auth.digest_challenge_invalid");
}

#[test]
fn ac08_a_authorization_shape() {
    let chs = parse_challenges(r#"Digest realm="r", nonce="n1", qop="auth", algorithm=MD5"#)
        .expect("parse");
    let cred = DigestCredentials {
        username: "u".into(),
        password: "p".into(),
    };
    let h = respond(&chs[0], &cred, "GET", "/p", b"", "c1", 1).expect("respond");
    assert!(h.starts_with("Digest "), "{h}");
    let p = params(&h);
    for (name, value, quoted) in [
        ("username", "u", true),
        ("realm", "r", true),
        ("nonce", "n1", true),
        ("uri", "/p", true),
        ("cnonce", "c1", true),
        ("qop", "auth", false),
        ("nc", "00000001", false),
    ] {
        assert_eq!(p[name], (value.to_string(), quoted), "{name}");
    }
    assert!(get(&p, "algorithm").eq_ignore_ascii_case("MD5"));
    assert!(p["response"].1, "response is quoted");
}
