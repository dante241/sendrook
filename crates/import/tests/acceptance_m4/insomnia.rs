//! AC-03: Insomnia v4 JSON and v5 YAML exports → `Imported` through `insomnia::parse`.

use std::collections::BTreeSet;

use sendrook_import::{ImportFormat, Imported, insomnia};
use sendrook_model::{Auth, BasicAuth, BearerAuth, Body, Item, PartValue, RawLang};

use crate::common::renumber;
use crate::helpers::*;

fn v4() -> Imported {
    insomnia::parse(&fixture("shop.insomnia4.json")).unwrap_or_else(|e| panic!("v4: {e:?}"))
}

fn v5() -> Imported {
    insomnia::parse(&fixture("shop.insomnia5.yaml")).unwrap_or_else(|e| panic!("v5: {e:?}"))
}

#[test]
fn ac03_a_workspace_group_and_meta_sort_key_order() {
    let imported = v4();
    assert_eq!(imported.collections.len(), 1);
    let c = &imported.collections[0];
    assert_eq!(c.name, "Shop");
    // `Hello` (gRPC) is listed: M7B imports gRPC (AC-18.a/b).
    assert_eq!(
        names(&c.items),
        ["Orders", "Form", "Upload", "Token", "Hello", "Live"]
    );
    assert_eq!(names(&folder(&c.items, "Orders").items), ["Create", "List"]);
}

#[test]
fn ac03_b_underscore_templates_rewritten_and_tags_kept_with_warning() {
    let imported = v4();
    let c = &imported.collections[0];
    assert_eq!(request(c, "List").url, "{{baseUrl}}/orders");
    assert_eq!(request(c, "Create").url, "{{baseUrl}}/orders");
    assert!(
        matches!(&request(c, "List").auth, Auth::Bearer(BearerAuth { token, .. }) if token == "{{token}}"),
        "{:?}",
        request(c, "List").auth
    );
    let token = request(c, "Token");
    assert_eq!(
        kvs(&token.headers),
        [kv_row(
            "Authorization",
            "Bearer {% response 'body', 'req_1', '$.token' %}",
            true
        )]
    );
    let w = warning_where(&imported.warnings, "import.template_tag", "tag", "response");
    assert!(arg(w, "location").contains("Token"), "{w:?}");
}

#[test]
fn ac03_c_base_env_to_collection_vars_flattened_and_sub_env() {
    let imported = v4();
    let c = &imported.collections[0];
    let vars: Vec<(&str, &str)> = c
        .variables
        .iter()
        .map(|v| (v.key.as_str(), v.value.as_str()))
        .collect();
    assert!(
        vars.contains(&("baseUrl", "https://api.shop.test")),
        "{vars:?}"
    );
    assert!(vars.contains(&("db.host", "h")), "{vars:?}");
    let w = warning_where(&imported.warnings, "import.var_flattened", "key", "db.host");
    assert!(!arg(w, "location").is_empty());

    assert_eq!(imported.environments.len(), 1);
    let prod = &imported.environments[0];
    assert_eq!(prod.name, "Prod");
    assert!(
        prod.variables
            .iter()
            .any(|v| v.key == "baseUrl" && v.value == "https://prod.shop.test"),
        "{:?}",
        prod.variables
    );
}

#[test]
fn ac03_d_bodies_auth_and_disabled_rows() {
    let imported = v4();
    let c = &imported.collections[0];

    match &request(c, "Create").body {
        Body::Raw { lang, text, .. } => {
            assert_eq!(*lang, RawLang::Json);
            assert_eq!(text, "{\"a\":1}");
        }
        other => panic!("Create body: {other:?}"),
    }
    match &request(c, "Form").body {
        Body::FormUrlencoded { fields, .. } => assert_eq!(kvs(fields), [kv_row("a", "1", true)]),
        other => panic!("Form body: {other:?}"),
    }
    match &request(c, "Upload").body {
        Body::Multipart { parts, .. } => {
            assert!(
                parts.iter().any(|p| p.name == "file"
                    && matches!(&p.value, PartValue::File { path, .. } if path == "/tmp/r.png")),
                "{parts:?}"
            );
        }
        other => panic!("Upload body: {other:?}"),
    }

    assert!(
        matches!(&request(c, "Create").auth,
            Auth::Basic(BasicAuth { username, password, .. }) if username == "alice" && password == "pw"),
        "{:?}",
        request(c, "Create").auth
    );
    assert_eq!(request(c, "Upload").auth, Auth::None);
    assert_eq!(request(c, "Token").auth, Auth::None);
    warning_where(
        &imported.warnings,
        "import.auth_unsupported",
        "kind",
        "ntlm",
    );
    warning_where(
        &imported.warnings,
        "import.auth_unsupported",
        "kind",
        "hawk",
    );

    let list = request(c, "List");
    assert_eq!(
        kvs(&list.params),
        [kv_row("page", "1", true), kv_row("debug", "1", false)]
    );
    assert_eq!(
        kvs(&list.headers),
        [
            kv_row("Accept", "application/json", true),
            kv_row("X-Trace", "1", false)
        ]
    );
}

#[test]
fn ac03_e_unsupported_resources_skipped_one_warning_each() {
    let imported = v4();
    let skipped = with_code(&imported.warnings, "import.resource_skipped");
    let kinds: Vec<&str> = skipped.iter().map(|w| arg(w, "kind")).collect();
    let set: BTreeSet<&str> = kinds.iter().copied().collect();
    assert_eq!(
        kinds.len(),
        set.len(),
        "one warning per resource: {kinds:?}"
    );
    // No "grpc", and `Hello` counts as a request: M7B imports gRPC (AC-18.a/b).
    assert_eq!(
        set,
        BTreeSet::from(["cookie_jar", "unit_test_suite", "api_spec"])
    );
    for w in &skipped {
        assert!(!arg(w, "location").is_empty(), "{w:?}");
    }
    assert_eq!(all_requests(&imported.collections[0].items).len(), 7);
}

#[test]
fn ac03_f_v5_yaml_equals_v4() {
    // The v5 fixture has no WebSocket request; the v4 one (`Live`) is left out here.
    let mut a = v4();
    a.collections[0].items.retain(|item| {
        !matches!(item, Item::Request(r) if r.kind == sendrook_model::RequestKind::Websocket)
    });
    let a = renumber(a);
    let b = renumber(v5());
    assert_eq!(b.collections, a.collections);
    assert_eq!(b.environments, a.environments);

    let via =
        sendrook_import::parse(ImportFormat::Insomnia5, &fixture("shop.insomnia5.yaml")).unwrap();
    assert_eq!(renumber(via).collections, a.collections);
}

#[test]
fn ac03_g_export_format_3_is_unsupported_version() {
    let text = fixture_text("shop.insomnia4.json")
        .replace("\"__export_format\": 4", "\"__export_format\": 3");
    assert!(text.contains("\"__export_format\": 3"));
    let (code, args) = err_of(insomnia::parse(text.as_bytes()));
    assert_eq!(code, "import.unsupported_version");
    assert_eq!(args.get("format").map(String::as_str), Some("insomnia"));
    assert_eq!(args.get("version").map(String::as_str), Some("3"));
}
