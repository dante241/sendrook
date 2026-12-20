//! Random trees → save → open equal → save again byte-identical (AR-102), with
//! every `Auth` variant and secret variable rows (M3B AC-01.f, AC-06.g).

use crate::common;

use common::{changed, snapshot};
use proptest::prelude::*;
use sendrook_model::{
    ApiKeyAuth, Auth, AuthPlacement, AwsSigV4Auth, BasicAuth, BearerAuth, Body, Collection,
    DigestAlgorithm, DigestAuth, Environment, Extra, Folder, Id, Item, JwtAlgorithm, JwtAuth,
    KeyValue, OAuth1Auth, OAuth1Method, OAuth1Placement, OAuth2Auth, OAuth2ClientAuth, OAuth2Grant,
    RawLang, Request, RequestSettings, Variable, Workspace,
};
use sendrook_workspace::{create, open, save};

/// Display names: Unicode, case variants, punctuation, Windows-reserved, slug clashes.
fn name() -> impl Strategy<Value = String> {
    prop_oneof![
        prop::sample::select(vec![
            "List",
            "list",
            "LIST",
            "List 2",
            "list-2",
            "Đăng nhập",
            "登录",
            "!!!",
            "",
            " ",
            "CON",
            "nul",
            "Com1",
            "API",
            "api",
            "a/b",
            "..",
            "x.req",
            "_folder",
            "émoji 🚀",
            "Users Service",
            "tab\there",
        ])
        .prop_map(String::from),
        "\\PC{0,12}",
    ]
}

fn extra() -> impl Strategy<Value = Extra> {
    prop::option::of("[a-z ]{0,6}").prop_map(|v| {
        let mut m = Extra::new();
        if let Some(v) = v {
            m.insert("x-custom".into(), serde_json::Value::String(v));
        }
        m
    })
}

fn settings() -> impl Strategy<Value = RequestSettings> {
    (
        prop::option::of(0u64..100_000),
        prop::option::of(any::<bool>()),
    )
        .prop_map(|(timeout_ms, follow_redirects)| RequestSettings {
            timeout_ms,
            follow_redirects,
            ..Default::default()
        })
}

/// Auth field text: templates, YAML-special words, Unicode.
fn text() -> BoxedStrategy<String> {
    prop_oneof![
        prop::sample::select(vec!["{{pw}}", "", "null", "~", "true", "a: b", "#x", "-"])
            .prop_map(String::from),
        "\\PC{0,10}",
    ]
    .boxed()
}

fn opt_text() -> BoxedStrategy<Option<String>> {
    prop::option::of(text()).boxed()
}

fn placement() -> impl Strategy<Value = AuthPlacement> {
    prop_oneof![Just(AuthPlacement::Header), Just(AuthPlacement::Query)]
}

/// Boxed: the unboxed strategy type of all variants overflows the test stack.
fn auth() -> BoxedStrategy<Auth> {
    prop_oneof![
        Just(Auth::Inherit),
        Just(Auth::None),
        (text(), text(), extra()).prop_map(|(username, password, extra)| {
            Auth::Basic(BasicAuth {
                username,
                password,
                extra,
            })
        }),
        (text(), opt_text(), extra()).prop_map(|(token, prefix, extra)| {
            Auth::Bearer(BearerAuth {
                token,
                prefix,
                extra,
            })
        }),
        (text(), text(), placement(), extra()).prop_map(|(key, value, add_to, extra)| {
            Auth::ApiKey(ApiKeyAuth {
                key,
                value,
                add_to,
                extra,
            })
        }),
        (
            text(),
            text(),
            prop::option::of(prop::sample::select(vec![
                DigestAlgorithm::Md5,
                DigestAlgorithm::Md5Sess,
                DigestAlgorithm::Sha256,
                DigestAlgorithm::Sha256Sess,
            ])),
            opt_text(),
            extra(),
        )
            .prop_map(|(username, password, algorithm, qop, extra)| {
                Auth::Digest(DigestAuth {
                    username,
                    password,
                    algorithm,
                    qop,
                    extra,
                })
            }),
        (
            (
                prop::sample::select(vec![
                    OAuth2Grant::ClientCredentials,
                    OAuth2Grant::AuthorizationCode,
                    OAuth2Grant::DeviceCode,
                    OAuth2Grant::Password,
                ]),
                text(),
                opt_text(),
                opt_text(),
                text(),
                opt_text(),
            ),
            (opt_text(), opt_text(), opt_text(), opt_text(), opt_text()),
            (
                any::<bool>(),
                opt_text(),
                prop::sample::select(vec![OAuth2ClientAuth::Basic, OAuth2ClientAuth::Body]),
                opt_text(),
                placement(),
                any::<bool>(),
            ),
            (opt_text(), extra()),
        )
            .prop_map(
                |(
                    (grant, token_url, auth_url, device_url, client_id, client_secret),
                    (scope, audience, resource, username, password),
                    (pkce, callback_url, client_auth, token_prefix, add_to, auto_refresh),
                    (extra_params, extra),
                )| {
                    Auth::Oauth2(OAuth2Auth {
                        grant,
                        token_url,
                        auth_url,
                        device_url,
                        client_id,
                        client_secret,
                        scope,
                        audience,
                        resource,
                        username,
                        password,
                        pkce,
                        callback_url,
                        client_auth,
                        token_prefix,
                        add_to,
                        auto_refresh,
                        extra_params,
                        extra,
                    })
                }
            ),
        (
            text(),
            text(),
            opt_text(),
            text(),
            text(),
            placement(),
            extra()
        )
            .prop_map(
                |(access_key, secret_key, session_token, region, service, add_to, extra)| {
                    Auth::AwsSigv4(AwsSigV4Auth {
                        access_key,
                        secret_key,
                        session_token,
                        region,
                        service,
                        add_to,
                        extra,
                    })
                }
            ),
        (
            (
                prop::sample::select(vec![
                    JwtAlgorithm::Hs256,
                    JwtAlgorithm::Hs384,
                    JwtAlgorithm::Hs512,
                    JwtAlgorithm::Rs256,
                    JwtAlgorithm::Rs384,
                    JwtAlgorithm::Rs512,
                    JwtAlgorithm::Es256,
                    JwtAlgorithm::Es384,
                ]),
                opt_text(),
                any::<bool>(),
                opt_text(),
                opt_text(),
            ),
            (
                opt_text(),
                text(),
                placement(),
                opt_text(),
                opt_text(),
                extra(),
            ),
        )
            .prop_map(
                |(
                    (algorithm, secret, secret_base64, private_key, key_path),
                    (header_json, payload_json, add_to, prefix, query_key, extra),
                )| {
                    Auth::Jwt(JwtAuth {
                        algorithm,
                        secret,
                        secret_base64,
                        private_key,
                        key_path,
                        header_json,
                        payload_json,
                        add_to,
                        prefix,
                        query_key,
                        extra,
                    })
                }
            ),
        (
            (
                prop::sample::select(vec![OAuth1Method::HmacSha1, OAuth1Method::Plaintext]),
                text(),
                opt_text(),
                opt_text(),
                opt_text(),
            ),
            (
                opt_text(),
                opt_text(),
                opt_text(),
                prop::sample::select(vec![
                    OAuth1Placement::Header,
                    OAuth1Placement::Query,
                    OAuth1Placement::Body,
                ]),
                any::<bool>(),
                extra(),
            ),
        )
            .prop_map(
                |(
                    (signature_method, consumer_key, consumer_secret, token, token_secret),
                    (callback, verifier, realm, add_to, include_body_hash, extra),
                )| {
                    Auth::Oauth1(OAuth1Auth {
                        signature_method,
                        consumer_key,
                        consumer_secret,
                        token,
                        token_secret,
                        callback,
                        verifier,
                        realm,
                        add_to,
                        include_body_hash,
                        extra,
                    })
                }
            ),
    ]
    .boxed()
}

fn body() -> impl Strategy<Value = Body> {
    prop_oneof![
        Just(Body::None),
        "\\PC{0,8}(\n\\PC{0,8}){0,2}".prop_map(|text| Body::raw(RawLang::Json, text)),
    ]
}

fn request() -> impl Strategy<Value = Request> {
    (
        name(),
        prop::sample::select(vec!["GET", "POST", "PURGE"]),
        prop::collection::vec(("[A-Za-z-]{1,8}", "\\PC{0,8}", any::<bool>()), 0..3),
        body(),
        auth(),
        settings(),
        extra(),
    )
        .prop_map(
            |(name, method, headers, body, auth, settings, extra)| Request {
                kind: Default::default(),
                realtime: None,
                grpc: None,
                mcp: None,
                graphql_ws: None,
                socketio: None,
                mqtt: None,
                soap: None,
                id: Id::new(),
                name,
                method: method.into(),
                url: "http://127.0.0.1:1/x".into(),
                params: vec![],
                path_params: vec![],
                headers: headers
                    .into_iter()
                    .map(|(key, value, enabled)| KeyValue {
                        enabled,
                        ..KeyValue::new(key, value)
                    })
                    .collect(),
                disabled_auto_headers: vec![],
                body,
                auth,
                settings,
                description: String::new(),
                extra,
                scripts: Default::default(),
                assertions: vec![],
            },
        )
}

/// Rows; a secret row carries a distinctive model value (`SECRETVAL…`) that must
/// never reach the disk.
fn variables() -> impl Strategy<Value = Vec<Variable>> {
    prop::collection::vec(
        (
            "[A-Za-z_][A-Za-z0-9_.]{0,8}",
            "\\PC{0,8}",
            any::<bool>(),
            any::<bool>(),
            (any::<bool>(), "[0-9a-f]{12}"),
            prop::option::of("[a-z ]{1,6}"),
            extra(),
        )
            .prop_map(
                |(key, value, enabled, prompt, (secret, nonce), description, extra)| Variable {
                    key,
                    value: if secret {
                        format!("SECRETVAL{nonce}")
                    } else {
                        value
                    },
                    enabled,
                    prompt,
                    secret,
                    description,
                    extra,
                },
            ),
        0..3,
    )
}

fn headers() -> impl Strategy<Value = Vec<KeyValue>> {
    prop::collection::vec(
        ("[A-Za-z-]{1,8}", "\\PC{0,8}", any::<bool>()).prop_map(|(key, value, enabled)| KeyValue {
            enabled,
            ..KeyValue::new(key, value)
        }),
        0..3,
    )
}

fn environments() -> impl Strategy<Value = Vec<Environment>> {
    prop::collection::vec(
        (name(), variables(), extra()).prop_map(|(name, variables, extra)| Environment {
            id: Id::new(),
            name,
            color: None,
            variables,
            extra,
        }),
        0..4,
    )
}

fn item() -> impl Strategy<Value = Item> {
    request()
        .prop_map(Item::Request)
        .prop_recursive(3, 24, 4, |inner| {
            (
                name(),
                auth(),
                settings(),
                extra(),
                (variables(), headers()),
                prop::collection::vec(inner, 0..4),
            )
                .prop_map(
                    |(name, auth, settings, extra, (variables, headers), items)| {
                        Item::Folder(Folder {
                            variables,
                            headers,
                            id: Id::new(),
                            name,
                            auth,
                            settings,
                            description: String::new(),
                            items,
                            extra,
                            scripts: Default::default(),
                        })
                    },
                )
        })
}

fn collections() -> impl Strategy<Value = Vec<Collection>> {
    prop::collection::vec(
        (
            name(),
            auth(),
            settings(),
            extra(),
            (variables(), headers()),
            prop::collection::vec(item(), 0..5),
        )
            .prop_map(
                |(name, auth, settings, extra, (variables, headers), items)| Collection {
                    variables,
                    headers,
                    id: Id::new(),
                    name,
                    auth,
                    settings,
                    description: String::new(),
                    items,
                    extra,
                    scripts: Default::default(),
                },
            ),
        0..4,
    )
}

/// Every variable row of the workspace, any scope.
fn all_vars(ws: &mut Workspace) -> Vec<&mut Variable> {
    fn nested<'a>(items: &'a mut [Item], out: &mut Vec<&'a mut Variable>) {
        for i in items {
            if let Item::Folder(f) = i {
                out.extend(f.variables.iter_mut());
                nested(&mut f.items, out);
            }
        }
    }
    let mut out: Vec<&mut Variable> = ws.variables.iter_mut().collect();
    for e in &mut ws.environments {
        out.extend(e.variables.iter_mut());
    }
    for c in &mut ws.collections {
        out.extend(c.variables.iter_mut());
        nested(&mut c.items, &mut out);
    }
    out
}

/// Every auth of the workspace (collections, folders, requests).
fn all_auth(ws: &Workspace) -> Vec<&Auth> {
    fn nested<'a>(items: &'a [Item], out: &mut Vec<&'a Auth>) {
        for i in items {
            match i {
                Item::Folder(f) => {
                    out.push(&f.auth);
                    nested(&f.items, out);
                }
                Item::Request(r) => out.push(&r.auth),
            }
        }
    }
    let mut out = vec![];
    for c in &ws.collections {
        out.push(&c.auth);
        nested(&c.items, &mut out);
    }
    out
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// AR-102 + AC-01.f + AC-06.g: random tree with any `Auth` and secret rows
    /// → save → open equal (secret values empty) → save again byte-identical;
    /// no file holds a secret row's model value; v4 exactly when a secret row or
    /// an auth other than Inherit/None is present.
    #[test]
    fn random_tree_round_trips_byte_identical(
        ws_name in name(),
        cols in collections(),
        globals in variables(),
        envs in environments(),
    ) {
        let dir = tempfile::tempdir().unwrap();
        let Ok(mut created) = create(dir.path(), &ws_name) else {
            panic!("create failed");
        };
        created.workspace.collections = cols;
        created.workspace.variables = globals;
        created.workspace.environments = envs;
        let secrets: Vec<String> = all_vars(&mut created.workspace)
            .into_iter()
            .filter(|v| v.secret)
            .map(|v| v.value.clone())
            .collect();
        let needs_v4 = !secrets.is_empty()
            || all_auth(&created.workspace)
                .iter()
                .any(|a| !matches!(a, Auth::Inherit | Auth::None));
        save(&created.workspace, dir.path(), &mut created.file_index).unwrap();
        let first = snapshot(dir.path());
        for (file, bytes) in &first {
            for s in &secrets {
                prop_assert!(
                    !bytes.windows(s.len()).any(|w| w == s.as_bytes()),
                    "{} holds secret value {}",
                    file,
                    s
                );
            }
        }

        let Ok(mut opened) = open(dir.path()) else {
            panic!("open failed");
        };
        // `open` lists environments by file name; the manifest version may rise;
        // secret rows come back with an empty value.
        let mut want = created.workspace.clone();
        want.environments
            .sort_by_key(|e| created.file_index.path(e.id).map(|p| p.to_path_buf()));
        for v in all_vars(&mut want) {
            if v.secret {
                v.value.clear();
            }
        }
        prop_assert!(opened.workspace.format_version >= want.format_version);
        if needs_v4 {
            prop_assert_eq!(opened.workspace.format_version, 4);
        } else {
            prop_assert!(opened.workspace.format_version < 4);
        }
        want.format_version = opened.workspace.format_version;
        prop_assert_eq!(&opened.workspace, &want);
        prop_assert!(opened.warnings.is_empty(), "{:?}", opened.warnings);

        save(&opened.workspace, dir.path(), &mut opened.file_index).unwrap();
        let second = snapshot(dir.path());
        prop_assert_eq!(changed(&first, &second), Vec::<String>::new());
    }
}
