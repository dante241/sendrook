//! Random trees → save → open equal → save again byte-identical.

mod common;

use common::{changed, snapshot};
use proptest::prelude::*;
use sendrook_model::{
    Auth, Body, Collection, Environment, Extra, Folder, Id, Item, KeyValue, RawLang, Request,
    RequestSettings, Variable,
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

fn auth() -> impl Strategy<Value = Auth> {
    prop_oneof![Just(Auth::Inherit), Just(Auth::None)]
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
            },
        )
}

fn variables() -> impl Strategy<Value = Vec<Variable>> {
    prop::collection::vec(
        (
            "[A-Za-z_][A-Za-z0-9_.]{0,8}",
            "\\PC{0,8}",
            any::<bool>(),
            any::<bool>(),
            prop::option::of("[a-z ]{1,6}"),
            extra(),
        )
            .prop_map(
                |(key, value, enabled, prompt, description, extra)| Variable {
                    key,
                    value,
                    enabled,
                    prompt,
                    secret: false,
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
                },
            ),
        0..4,
    )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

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
        save(&created.workspace, dir.path(), &mut created.file_index).unwrap();
        let first = snapshot(dir.path());

        let Ok(mut opened) = open(dir.path()) else {
            panic!("open failed");
        };
        // `open` lists environments by file name; the manifest version may rise.
        let mut want = created.workspace.clone();
        want.environments
            .sort_by_key(|e| created.file_index.path(e.id).map(|p| p.to_path_buf()));
        prop_assert!(opened.workspace.format_version >= want.format_version);
        want.format_version = opened.workspace.format_version;
        prop_assert_eq!(&opened.workspace, &want);
        prop_assert!(opened.warnings.is_empty(), "{:?}", opened.warnings);

        save(&opened.workspace, dir.path(), &mut opened.file_index).unwrap();
        let second = snapshot(dir.path());
        prop_assert_eq!(changed(&first, &second), Vec::<String>::new());
    }
}
