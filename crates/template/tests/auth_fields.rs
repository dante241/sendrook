//! T12: auth fields go through templates (D3) — `resolve`, `analyze` and
//! `references` see every string field of `Request.auth` as `TemplateField::Auth {
//! key }` with warning field `auth.<key>`.
//!
//! Clauses: AC-07.d.

use std::collections::BTreeMap;

use sendrook_model::{
    ApiKeyAuth, Auth, AuthPlacement, AwsSigV4Auth, BasicAuth, BearerAuth, Body, DigestAuth, Extra,
    Id, JwtAlgorithm, JwtAuth, OAuth1Auth, OAuth1Method, OAuth1Placement, OAuth2Auth,
    OAuth2ClientAuth, OAuth2Grant, Request, RequestSettings, TemplateField, VarScopes, Variable,
    Variables,
};
use sendrook_template::{TemplateValues, analyze, references, resolve};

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
        name: "R".into(),
        method: "GET".into(),
        url: "http://h/".into(),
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

fn var(key: &str, value: &str) -> Variable {
    Variable {
        key: key.into(),
        value: value.into(),
        enabled: true,
        prompt: false,
        secret: false,
        description: None,
        extra: Extra::new(),
    }
}

/// Environment rows (the request's own scopes).
fn env(pairs: &[(&str, &str)]) -> VarScopes {
    VarScopes {
        environment: pairs.iter().map(|(k, v)| var(k, v)).collect(),
        ..VarScopes::default()
    }
}

fn run(req: &Request, scopes: &VarScopes) -> sendrook_template::TemplateResolution {
    let process_env = Variables::new();
    let responses = BTreeMap::new();
    resolve(
        req,
        scopes,
        &mut TemplateValues {
            dynamic: None,
            process_env: &process_env,
            responses: &responses,
            functions: None,
        },
    )
}

fn auth_field(key: &str) -> TemplateField {
    TemplateField::Auth { key: key.into() }
}

fn bearer(token: &str) -> Auth {
    Auth::Bearer(BearerAuth {
        token: token.into(),
        prefix: None,
        extra: Extra::new(),
    })
}

fn basic(username: &str, password: &str) -> Auth {
    Auth::Basic(BasicAuth {
        username: username.into(),
        password: password.into(),
        extra: Extra::new(),
    })
}

#[test]
fn ac07_d_bearer_token_resolves_with_request_scopes() {
    let out = run(&request(bearer("{{token}}")), &env(&[("token", "t1")]));
    assert_eq!(out.request.auth, bearer("t1"));
    assert!(out.issues.is_empty(), "{:?}", out.issues);
}

#[test]
fn ac07_d_basic_username_and_password_resolve() {
    let scopes = env(&[("user", "u"), ("pw", "p")]);
    let out = run(&request(basic("{{user}}", "{{pw}}")), &scopes);
    assert_eq!(out.request.auth, basic("u", "p"));
}

#[test]
fn ac07_d_undefined_in_token_stays_literal_with_auth_token_field() {
    let out = run(&request(bearer("{{nope}}")), &env(&[]));
    assert_eq!(out.request.auth, bearer("{{nope}}"));
    let issue = out
        .issues
        .iter()
        .find(|i| i.diagnostic.code == "template.undefined")
        .unwrap_or_else(|| panic!("no template.undefined: {:?}", out.issues));
    assert_eq!(issue.field, auth_field("token"));
    assert_eq!(issue.diagnostic.args.get("name").unwrap(), "nope");
    assert_eq!(issue.diagnostic.args.get("field").unwrap(), "auth.token");
}

/// `(field, warning field label)` of every issue, as an unordered collection.
fn labels(issues: &[sendrook_model::TemplateIssue]) -> Vec<(TemplateField, String)> {
    issues
        .iter()
        .map(|i| {
            let label = i.diagnostic.args.get("field").cloned().unwrap_or_default();
            (i.field.clone(), label)
        })
        .collect()
}

#[test]
fn ac07_d_warning_field_is_auth_dot_snake_case_field_name() {
    let req = request(basic("{{a}}", "{{b}}"));
    let got = labels(&analyze(&req, &env(&[])));
    for want in [
        (auth_field("username"), "auth.username".to_owned()),
        (auth_field("password"), "auth.password".to_owned()),
    ] {
        assert!(got.contains(&want), "{want:?} not in {got:?}");
    }

    let req = request(Auth::AwsSigv4(AwsSigV4Auth {
        access_key: "AKID".into(),
        secret_key: "s".into(),
        session_token: Some("{{st}}".into()),
        region: "us-east-1".into(),
        service: "execute-api".into(),
        add_to: AuthPlacement::Header,
        extra: Extra::new(),
    }));
    let got = labels(&analyze(&req, &env(&[])));
    let want = (auth_field("session_token"), "auth.session_token".to_owned());
    assert!(got.contains(&want), "{want:?} not in {got:?}");
}

#[test]
fn ac07_d_every_auth_kind_interpolates_its_credentials() {
    let scopes = env(&[("v", "X")]);
    let cases = [
        (
            Auth::ApiKey(ApiKeyAuth {
                key: "{{v}}-Token".into(),
                value: "k{{v}}".into(),
                add_to: AuthPlacement::Header,
                extra: Extra::new(),
            }),
            Auth::ApiKey(ApiKeyAuth {
                key: "X-Token".into(),
                value: "kX".into(),
                add_to: AuthPlacement::Header,
                extra: Extra::new(),
            }),
        ),
        (
            Auth::Digest(DigestAuth {
                username: "{{v}}".into(),
                password: "p{{v}}".into(),
                algorithm: None,
                qop: None,
                extra: Extra::new(),
            }),
            Auth::Digest(DigestAuth {
                username: "X".into(),
                password: "pX".into(),
                algorithm: None,
                qop: None,
                extra: Extra::new(),
            }),
        ),
        (
            Auth::AwsSigv4(AwsSigV4Auth {
                access_key: "{{v}}".into(),
                secret_key: "s{{v}}".into(),
                session_token: Some("t{{v}}".into()),
                region: "{{v}}".into(),
                service: "{{v}}".into(),
                add_to: AuthPlacement::Query,
                extra: Extra::new(),
            }),
            Auth::AwsSigv4(AwsSigV4Auth {
                access_key: "X".into(),
                secret_key: "sX".into(),
                session_token: Some("tX".into()),
                region: "X".into(),
                service: "X".into(),
                add_to: AuthPlacement::Query,
                extra: Extra::new(),
            }),
        ),
        (
            Auth::Jwt(jwt("{{v}}", r#"{"sub":"{{v}}"}"#)),
            Auth::Jwt(jwt("X", r#"{"sub":"X"}"#)),
        ),
        (
            Auth::Oauth1(oauth1("{{v}}", "{{v}}s", "t{{v}}")),
            Auth::Oauth1(oauth1("X", "Xs", "tX")),
        ),
        (
            Auth::Oauth2(oauth2("{{v}}", "c{{v}}")),
            Auth::Oauth2(oauth2("X", "cX")),
        ),
    ];
    for (auth, want) in cases {
        let out = run(&request(auth), &scopes);
        assert_eq!(out.request.auth, want);
        assert!(out.issues.is_empty(), "{:?}", out.issues);
    }
}

fn jwt(secret: &str, payload: &str) -> JwtAuth {
    JwtAuth {
        algorithm: JwtAlgorithm::Hs256,
        secret: Some(secret.into()),
        secret_base64: false,
        private_key: None,
        key_path: None,
        header_json: None,
        payload_json: payload.into(),
        add_to: AuthPlacement::Header,
        prefix: None,
        query_key: None,
        extra: Extra::new(),
    }
}

fn oauth1(consumer_key: &str, consumer_secret: &str, token: &str) -> OAuth1Auth {
    OAuth1Auth {
        signature_method: OAuth1Method::HmacSha1,
        consumer_key: consumer_key.into(),
        consumer_secret: Some(consumer_secret.into()),
        token: Some(token.into()),
        token_secret: None,
        callback: None,
        verifier: None,
        realm: None,
        add_to: OAuth1Placement::Header,
        include_body_hash: false,
        extra: Extra::new(),
    }
}

fn oauth2(client_id: &str, client_secret: &str) -> OAuth2Auth {
    OAuth2Auth {
        grant: OAuth2Grant::ClientCredentials,
        token_url: "http://h/token".into(),
        auth_url: None,
        device_url: None,
        client_id: client_id.into(),
        client_secret: Some(client_secret.into()),
        scope: None,
        audience: None,
        resource: None,
        username: None,
        password: None,
        pkce: false,
        callback_url: None,
        client_auth: OAuth2ClientAuth::Basic,
        token_prefix: None,
        add_to: AuthPlacement::Header,
        auto_refresh: true,
        extra_params: None,
        extra: Extra::new(),
    }
}

#[test]
fn ac07_d_references_walk_auth_fields() {
    let mut scopes = env(&[]);
    scopes.environment.push(Variable {
        prompt: true,
        ..var("otp", "")
    });
    let req = request(basic("{{process.env.API_USER}}", "{{otp}}"));
    let refs = references(&req, &scopes);
    assert!(refs.process_env.contains("API_USER"), "{refs:?}");
    assert!(refs.prompts.contains("otp"), "{refs:?}");

    let req = request(bearer(r#"{{response("Login").body.token}}"#));
    let refs = references(&req, &scopes);
    assert!(
        refs.responses.iter().any(|r| r.target == "Login"),
        "{refs:?}"
    );
}

#[test]
fn ac07_d_inherit_and_none_are_untouched() {
    for auth in [Auth::Inherit, Auth::None] {
        let out = run(&request(auth.clone()), &env(&[("v", "X")]));
        assert_eq!(out.request.auth, auth);
        assert!(out.issues.is_empty());
    }
}
