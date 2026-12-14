//! M3B model contract (T1): secret variable rows (AC-01.b) and the `Auth`
//! YAML shape (AC-06.a/b/c) plus `RequestEdit::Auth` (AC-06.f).

use sendrook_model::{
    ApiKeyAuth, Auth, AuthPlacement, AwsSigV4Auth, BasicAuth, BearerAuth, Body, DigestAlgorithm,
    DigestAuth, Extra, Folder, Id, JwtAlgorithm, JwtAuth, OAuth1Auth, OAuth1Method,
    OAuth1Placement, OAuth2Auth, OAuth2ClientAuth, OAuth2Grant, Request, RequestEdit,
    RequestSettings, Variable, from_yaml, to_yaml,
};

fn s(v: &str) -> String {
    v.to_owned()
}

fn some(v: &str) -> Option<String> {
    Some(v.to_owned())
}

/// Top-level keys of a serialized YAML mapping, in written order.
fn key_order(yaml: &str) -> Vec<String> {
    yaml.lines()
        .filter(|l| !l.starts_with(' ') && !l.is_empty())
        .map(|l| l.split(':').next().unwrap().to_owned())
        .collect()
}

/// Value written for top-level `key` (unquoted text after `key: `).
fn value_of(yaml: &str, key: &str) -> String {
    let prefix = format!("{key}: ");
    yaml.lines()
        .find_map(|l| l.strip_prefix(&prefix))
        .unwrap_or_else(|| panic!("no `{key}` in:\n{yaml}"))
        .to_owned()
}

/// Serialize → parse equals the value, and a second save gives the same bytes.
fn assert_stable(auth: &Auth) -> String {
    let first = to_yaml(auth).unwrap();
    let back: Auth = from_yaml(&first).unwrap();
    assert_eq!(&back, auth, "yaml:\n{first}");
    assert_eq!(to_yaml(&back).unwrap(), first, "second save changed bytes");
    first
}

fn request(auth: Auth) -> Request {
    Request {
        kind: Default::default(),
        realtime: None,
        grpc: None,
        mcp: None,
        graphql_ws: None,
        socketio: None,
        mqtt: None,
        soap: None,
        id: Id::new(),
        name: "r".into(),
        method: "GET".into(),
        url: "https://example.com".into(),
        params: vec![],
        path_params: vec![],
        headers: vec![],
        disabled_auto_headers: vec![],
        body: Body::None,
        auth,
        settings: RequestSettings::default(),
        description: String::new(),
        extra: Extra::new(),
        scripts: Default::default(),
        assertions: vec![],
    }
}

fn variable(prompt: bool, secret: bool, description: Option<&str>) -> Variable {
    Variable {
        key: "token".into(),
        value: String::new(),
        enabled: true,
        prompt,
        secret,
        description: description.map(Into::into),
        extra: Extra::new(),
    }
}

// ---- full / minimal value of every variant ----

fn basic() -> Auth {
    Auth::Basic(BasicAuth {
        username: s("u"),
        password: s("{{pw}}"),
        extra: Extra::new(),
    })
}

fn bearer_full() -> Auth {
    Auth::Bearer(BearerAuth {
        token: s("{{token}}"),
        prefix: some("Token"),
        extra: Extra::new(),
    })
}

fn bearer_min() -> Auth {
    Auth::Bearer(BearerAuth {
        token: s("t"),
        prefix: None,
        extra: Extra::new(),
    })
}

fn api_key(add_to: AuthPlacement) -> Auth {
    Auth::ApiKey(ApiKeyAuth {
        key: s("X-Api-Key"),
        value: s("{{key}}"),
        add_to,
        extra: Extra::new(),
    })
}

fn digest_full() -> Auth {
    Auth::Digest(DigestAuth {
        username: s("Mufasa"),
        password: s("Circle of Life"),
        algorithm: Some(DigestAlgorithm::Sha256),
        qop: some("auth"),
        extra: Extra::new(),
    })
}

fn digest_min() -> Auth {
    Auth::Digest(DigestAuth {
        username: s("u"),
        password: s("p"),
        algorithm: None,
        qop: None,
        extra: Extra::new(),
    })
}

fn oauth2_full() -> Auth {
    Auth::Oauth2(OAuth2Auth {
        grant: OAuth2Grant::AuthorizationCode,
        token_url: s("https://idp/token"),
        auth_url: some("https://idp/authorize"),
        device_url: some("https://idp/device"),
        client_id: s("cid"),
        client_secret: some("{{cs}}"),
        scope: some("read write"),
        audience: some("api"),
        resource: some("https://api"),
        username: some("u"),
        password: some("p"),
        pkce: true,
        callback_url: some("http://127.0.0.1/cb"),
        client_auth: OAuth2ClientAuth::Body,
        token_prefix: some("Bearer"),
        add_to: AuthPlacement::Query,
        auto_refresh: true,
        extra_params: some("prompt=consent"),
        extra: Extra::new(),
    })
}

fn oauth2_min(grant: OAuth2Grant, client_auth: OAuth2ClientAuth) -> Auth {
    Auth::Oauth2(OAuth2Auth {
        grant,
        token_url: s("https://idp/token"),
        auth_url: None,
        device_url: None,
        client_id: s("cid"),
        client_secret: None,
        scope: None,
        audience: None,
        resource: None,
        username: None,
        password: None,
        pkce: false,
        callback_url: None,
        client_auth,
        token_prefix: None,
        add_to: AuthPlacement::Header,
        auto_refresh: false,
        extra_params: None,
        extra: Extra::new(),
    })
}

fn sigv4_full() -> Auth {
    Auth::AwsSigv4(AwsSigV4Auth {
        access_key: s("AKIDEXAMPLE"),
        secret_key: s("{{aws_secret}}"),
        session_token: some("{{aws_session}}"),
        region: s("us-east-1"),
        service: s("execute-api"),
        add_to: AuthPlacement::Header,
        extra: Extra::new(),
    })
}

fn sigv4_min() -> Auth {
    Auth::AwsSigv4(AwsSigV4Auth {
        access_key: s("AKID"),
        secret_key: s("sk"),
        session_token: None,
        region: s("eu-west-1"),
        service: s("s3"),
        add_to: AuthPlacement::Query,
        extra: Extra::new(),
    })
}

fn jwt_full() -> Auth {
    Auth::Jwt(JwtAuth {
        algorithm: JwtAlgorithm::Rs256,
        secret: some("{{jwt_secret}}"),
        secret_base64: true,
        private_key: some("{{pem}}"),
        key_path: some("keys/private.pem"),
        header_json: some(r#"{"kid":"k1"}"#),
        payload_json: s(r#"{"sub":"u"}"#),
        add_to: AuthPlacement::Query,
        prefix: some("JWT"),
        query_key: some("token"),
        extra: Extra::new(),
    })
}

fn jwt_min(algorithm: JwtAlgorithm) -> Auth {
    Auth::Jwt(JwtAuth {
        algorithm,
        secret: None,
        secret_base64: false,
        private_key: None,
        key_path: None,
        header_json: None,
        payload_json: s("{}"),
        add_to: AuthPlacement::Header,
        prefix: None,
        query_key: None,
        extra: Extra::new(),
    })
}

fn oauth1_full() -> Auth {
    Auth::Oauth1(OAuth1Auth {
        signature_method: OAuth1Method::HmacSha1,
        consumer_key: s("dpf43f3p2l4k3l03"),
        consumer_secret: some("{{cs}}"),
        token: some("nnch734d00sl2jdk"),
        token_secret: some("{{ts}}"),
        callback: some("http://printer.example.com/ready"),
        verifier: some("hfdp7dh39dks9884"),
        realm: some("Photos"),
        add_to: OAuth1Placement::Body,
        include_body_hash: true,
        extra: Extra::new(),
    })
}

fn oauth1_min(signature_method: OAuth1Method, add_to: OAuth1Placement) -> Auth {
    Auth::Oauth1(OAuth1Auth {
        signature_method,
        consumer_key: s("ck"),
        consumer_secret: None,
        token: None,
        token_secret: None,
        callback: None,
        verifier: None,
        realm: None,
        add_to,
        include_body_hash: false,
        extra: Extra::new(),
    })
}

// ---- AC-01.b: `secret` defaults to false and is skipped when false ----

#[test]
fn ac01b_non_secret_variable_serializes_like_m3() {
    let yaml = to_yaml(&variable(false, false, None)).unwrap();
    assert_eq!(yaml, "key: token\nvalue: \"\"\n");
    let described = to_yaml(&variable(true, false, Some("d"))).unwrap();
    assert_eq!(
        key_order(&described),
        ["key", "value", "prompt", "description"]
    );
    assert!(!described.contains("secret"), "yaml:\n{described}");
}

#[test]
fn ac01b_secret_written_after_prompt_before_description() {
    let yaml = to_yaml(&variable(true, true, Some("API token"))).unwrap();
    assert_eq!(
        key_order(&yaml),
        ["key", "value", "prompt", "secret", "description"],
        "yaml:\n{yaml}"
    );
    assert_eq!(value_of(&yaml, "secret"), "true");
    let back: Variable = from_yaml(&yaml).unwrap();
    assert_eq!(back, variable(true, true, Some("API token")));
    assert_eq!(to_yaml(&back).unwrap(), yaml);
}

#[test]
fn ac01b_missing_secret_reads_as_false() {
    let v: Variable = from_yaml("key: token\nvalue: x\n").unwrap();
    assert!(!v.secret);
    assert!(v.extra.is_empty(), "secret must be a known key");
    let v: Variable = from_yaml("key: token\nvalue: ''\nsecret: true\n").unwrap();
    assert!(v.secret);
    assert!(v.extra.is_empty(), "secret must not land in extra");
}

// ---- AC-06.a: tag + fixed key order per variant, lossless round-trip ----

#[test]
fn ac06a_type_tags_are_snake_case() {
    let cases = [
        (Auth::Inherit, "inherit"),
        (Auth::None, "none"),
        (basic(), "basic"),
        (bearer_min(), "bearer"),
        (api_key(AuthPlacement::Header), "api_key"),
        (digest_min(), "digest"),
        (
            oauth2_min(OAuth2Grant::ClientCredentials, OAuth2ClientAuth::Basic),
            "oauth2",
        ),
        (sigv4_min(), "aws_sigv4"),
        (jwt_min(JwtAlgorithm::Hs256), "jwt"),
        (
            oauth1_min(OAuth1Method::HmacSha1, OAuth1Placement::Header),
            "oauth1",
        ),
    ];
    for (auth, tag) in cases {
        let yaml = assert_stable(&auth);
        assert_eq!(key_order(&yaml)[0], "type", "yaml:\n{yaml}");
        assert_eq!(value_of(&yaml, "type"), tag, "yaml:\n{yaml}");
    }
}

#[test]
fn ac06a_full_variants_write_keys_in_contract_order() {
    let cases: [(Auth, &[&str]); 8] = [
        (basic(), &["type", "username", "password"]),
        (bearer_full(), &["type", "token", "prefix"]),
        (
            api_key(AuthPlacement::Query),
            &["type", "key", "value", "add_to"],
        ),
        (
            digest_full(),
            &["type", "username", "password", "algorithm", "qop"],
        ),
        (
            oauth2_full(),
            &[
                "type",
                "grant",
                "token_url",
                "auth_url",
                "device_url",
                "client_id",
                "client_secret",
                "scope",
                "audience",
                "resource",
                "username",
                "password",
                "pkce",
                "callback_url",
                "client_auth",
                "token_prefix",
                "add_to",
                "auto_refresh",
                "extra_params",
            ],
        ),
        (
            sigv4_full(),
            &[
                "type",
                "access_key",
                "secret_key",
                "session_token",
                "region",
                "service",
                "add_to",
            ],
        ),
        (
            jwt_full(),
            &[
                "type",
                "algorithm",
                "secret",
                "secret_base64",
                "private_key",
                "key_path",
                "header_json",
                "payload_json",
                "add_to",
                "prefix",
                "query_key",
            ],
        ),
        (
            oauth1_full(),
            &[
                "type",
                "signature_method",
                "consumer_key",
                "consumer_secret",
                "token",
                "token_secret",
                "callback",
                "verifier",
                "realm",
                "add_to",
                "include_body_hash",
            ],
        ),
    ];
    for (auth, keys) in cases {
        let yaml = assert_stable(&auth);
        assert_eq!(key_order(&yaml), keys, "yaml:\n{yaml}");
    }
}

#[test]
fn ac06a_optional_fields_are_omitted_when_unset() {
    let cases: [(Auth, &[&str]); 5] = [
        (bearer_min(), &["type", "token"]),
        (digest_min(), &["type", "username", "password"]),
        (
            oauth2_min(OAuth2Grant::Password, OAuth2ClientAuth::Basic),
            &[
                "type",
                "grant",
                "token_url",
                "client_id",
                "pkce",
                "client_auth",
                "add_to",
                "auto_refresh",
            ],
        ),
        (
            jwt_min(JwtAlgorithm::Es256),
            &["type", "algorithm", "payload_json", "add_to"],
        ),
        (
            oauth1_min(OAuth1Method::Plaintext, OAuth1Placement::Query),
            &["type", "signature_method", "consumer_key", "add_to"],
        ),
    ];
    for (auth, keys) in cases {
        let yaml = assert_stable(&auth);
        assert_eq!(key_order(&yaml), keys, "yaml:\n{yaml}");
    }
    assert_eq!(key_order(&assert_stable(&sigv4_min())).len(), 6);
}

#[test]
fn ac06a_enum_values_use_contract_spelling() {
    for (placement, text) in [
        (AuthPlacement::Header, "header"),
        (AuthPlacement::Query, "query"),
    ] {
        let yaml = assert_stable(&api_key(placement));
        assert_eq!(value_of(&yaml, "add_to"), text);
    }
    for (placement, text) in [
        (OAuth1Placement::Header, "header"),
        (OAuth1Placement::Query, "query"),
        (OAuth1Placement::Body, "body"),
    ] {
        let yaml = assert_stable(&oauth1_min(OAuth1Method::HmacSha1, placement));
        assert_eq!(value_of(&yaml, "add_to"), text);
    }
    for (method, text) in [
        (OAuth1Method::HmacSha1, "HMAC-SHA1"),
        (OAuth1Method::Plaintext, "PLAINTEXT"),
    ] {
        let yaml = assert_stable(&oauth1_min(method, OAuth1Placement::Header));
        assert_eq!(value_of(&yaml, "signature_method"), text);
    }
    for (alg, text) in [
        (JwtAlgorithm::Hs256, "HS256"),
        (JwtAlgorithm::Hs384, "HS384"),
        (JwtAlgorithm::Hs512, "HS512"),
        (JwtAlgorithm::Rs256, "RS256"),
        (JwtAlgorithm::Rs384, "RS384"),
        (JwtAlgorithm::Rs512, "RS512"),
        (JwtAlgorithm::Es256, "ES256"),
        (JwtAlgorithm::Es384, "ES384"),
    ] {
        let yaml = assert_stable(&jwt_min(alg));
        assert_eq!(value_of(&yaml, "algorithm"), text);
    }
    for (grant, text) in [
        (OAuth2Grant::ClientCredentials, "client_credentials"),
        (OAuth2Grant::AuthorizationCode, "authorization_code"),
        (OAuth2Grant::DeviceCode, "device_code"),
        (OAuth2Grant::Password, "password"),
    ] {
        let yaml = assert_stable(&oauth2_min(grant, OAuth2ClientAuth::Basic));
        assert_eq!(value_of(&yaml, "grant"), text);
    }
    for (client_auth, text) in [
        (OAuth2ClientAuth::Basic, "basic"),
        (OAuth2ClientAuth::Body, "body"),
    ] {
        let yaml = assert_stable(&oauth2_min(OAuth2Grant::ClientCredentials, client_auth));
        assert_eq!(value_of(&yaml, "client_auth"), text);
    }
    for alg in [
        DigestAlgorithm::Md5,
        DigestAlgorithm::Md5Sess,
        DigestAlgorithm::Sha256,
        DigestAlgorithm::Sha256Sess,
    ] {
        assert_stable(&Auth::Digest(DigestAuth {
            username: s("u"),
            password: s("p"),
            algorithm: Some(alg),
            qop: None,
            extra: Extra::new(),
        }));
    }
}

#[test]
fn ac06a_unknown_keys_are_kept_byte_for_byte() {
    let yaml = "type: basic\nusername: u\npassword: p\nx-note: keep me\n";
    let auth: Auth = from_yaml(yaml).unwrap();
    let Auth::Basic(b) = &auth else {
        panic!("expected basic, got {auth:?}");
    };
    assert_eq!(b.extra.get("x-note"), Some(&serde_json::json!("keep me")));
    assert_eq!(to_yaml(&auth).unwrap(), yaml);

    let yaml =
        "type: oauth1\nsignature_method: HMAC-SHA1\nconsumer_key: ck\nadd_to: header\nlegacy: 1\n";
    let auth: Auth = from_yaml(yaml).unwrap();
    assert_eq!(to_yaml(&auth).unwrap(), yaml);
}

#[test]
fn ac06a_unknown_type_is_a_parse_error() {
    assert!(from_yaml::<Auth>("type: kerberos\nprincipal: p\n").is_err());
}

// ---- AC-06.b: Basic in a `.req.yaml` ----

#[test]
fn ac06b_basic_request_writes_exact_auth_block() {
    let req = request(basic());
    let yaml = to_yaml(&req).unwrap();
    assert!(
        yaml.contains("auth:\n  type: basic\n  username: u\n  password: \"{{pw}}\"\n"),
        "yaml:\n{yaml}"
    );
    let back: Request = from_yaml(&yaml).unwrap();
    assert_eq!(back, req);
    assert_eq!(to_yaml(&back).unwrap(), yaml);
}

// ---- AC-06.c: Inherit omitted, None written as in M3 ----

#[test]
fn ac06c_inherit_writes_no_auth_key() {
    let yaml = to_yaml(&request(Auth::Inherit)).unwrap();
    assert!(!yaml.contains("auth"), "yaml:\n{yaml}");
    let folder = Folder {
        id: Id::new(),
        name: "f".into(),
        auth: Auth::Inherit,
        settings: RequestSettings::default(),
        description: String::new(),
        variables: vec![],
        headers: vec![],
        items: vec![],
        extra: Extra::new(),
        scripts: Default::default(),
    };
    assert!(!to_yaml(&folder).unwrap().contains("auth"));
}

#[test]
fn ac06c_none_writes_type_none() {
    let yaml = to_yaml(&request(Auth::None)).unwrap();
    assert!(yaml.contains("auth:\n  type: none\n"), "yaml:\n{yaml}");
    let back: Request = from_yaml(&yaml).unwrap();
    assert_eq!(back.auth, Auth::None);
}

#[test]
fn ac06c_inherit_and_none_count_as_m3_auth() {
    assert!(Auth::Inherit.is_basic_or_none());
    assert!(Auth::None.is_basic_or_none());
    assert!(Auth::Inherit.is_inherit());
    for auth in [
        Auth::None,
        basic(),
        bearer_min(),
        api_key(AuthPlacement::Header),
        digest_min(),
        oauth2_min(OAuth2Grant::DeviceCode, OAuth2ClientAuth::Basic),
        sigv4_min(),
        jwt_min(JwtAlgorithm::Hs512),
        oauth1_min(OAuth1Method::HmacSha1, OAuth1Placement::Header),
    ] {
        assert!(!auth.is_inherit(), "{auth:?}");
    }
}

// ---- AC-06.f: draft edit of auth ----

#[test]
fn ac06f_request_apply_auth_sets_auth() {
    let mut req = request(Auth::Inherit);
    for auth in [jwt_full(), oauth2_full(), Auth::None, Auth::Inherit] {
        req.apply(RequestEdit::Auth(auth.clone()));
        assert_eq!(req.auth, auth);
    }
}
