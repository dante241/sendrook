//! AC-01 (Postman collection v2.0/v2.1 → `Imported`) and AC-02.a/b (Postman
//! environment / globals → `Imported`), through `postman::{parse, parse_environment}`
//! and the `parse(ImportFormat, …)` dispatch.

use std::collections::BTreeSet;

use sendrook_import::{ImportFormat, postman};
use sendrook_model::{
    ApiKeyAuth, Auth, AuthPlacement, BasicAuth, BearerAuth, Body, DigestAuth, Id, Item, PartValue,
    RawLang, SecretScope,
};

use crate::common::{assert_golden, renumber};
use crate::helpers::*;

const SHOP: &str = "Shop API";

#[test]
fn ac01_a_tree_in_file_order_with_fresh_distinct_ulids() {
    let imported = shop();
    assert_eq!(imported.collections.len(), 1);
    let c = &imported.collections[0];
    assert_eq!(c.name, SHOP);
    assert_eq!(names(&c.items), ["Auth", "Orders"]);
    assert_eq!(names(&folder(&c.items, "Auth").items), ["Login"]);
    assert_eq!(
        names(&folder(&c.items, "Orders").items),
        [
            "List orders",
            "Get order",
            "Upload receipt",
            "Create order",
            "Legacy"
        ]
    );

    let mut ids: Vec<Id> = vec![c.id];
    for item in &c.items {
        if let Item::Folder(f) = item {
            ids.push(f.id);
        }
    }
    ids.extend(all_requests(&c.items).iter().map(|r| r.id));
    ids.extend(imported.examples.iter().map(|e| e.example.id));
    let distinct: BTreeSet<String> = ids.iter().map(|i| i.to_string()).collect();
    assert_eq!(distinct.len(), ids.len(), "ids are not distinct: {ids:?}");
    for id in &ids {
        assert_eq!(id.to_string().len(), 26, "not a ULID: {id}");
    }

    let again = shop();
    assert_ne!(
        again.collections[0].id, c.id,
        "ids must be new on every import"
    );
}

#[test]
fn ac01_b_query_without_disabled_param_and_disabled_rows_kept() {
    let imported = shop();
    let r = request(&imported.collections[0], "List orders");
    assert_eq!(r.method, "GET");
    assert_eq!(r.url, "{{baseUrl}}/orders");
    assert_eq!(
        kvs(&r.params),
        [kv_row("page", "1", true), kv_row("debug", "1", false)]
    );
    assert_eq!(
        kvs(&r.headers),
        [
            kv_row("Accept", "application/json", true),
            kv_row("X-Trace", "1", false)
        ]
    );
}

#[test]
fn ac01_c_path_variable_becomes_path_param() {
    let imported = shop();
    let r = request(&imported.collections[0], "Get order");
    assert_eq!(r.url, "{{baseUrl}}/orders/:id");
    assert_eq!(kvs(&r.path_params), [kv_row("id", "42", true)]);
}

#[test]
fn ac01_d_body_modes_of_shop_api() {
    let imported = shop();
    let c = &imported.collections[0];

    match &request(c, "Login").body {
        Body::Raw { lang, text, .. } => {
            assert_eq!(*lang, RawLang::Json);
            assert_eq!(text, "{\"user\":\"a\"}");
        }
        other => panic!("Login body: {other:?}"),
    }
    match &request(c, "Create order").body {
        Body::FormUrlencoded { fields, .. } => assert_eq!(kvs(fields), [kv_row("a", "1", true)]),
        other => panic!("Create order body: {other:?}"),
    }
    match &request(c, "Upload receipt").body {
        Body::Multipart { parts, .. } => {
            assert_eq!(parts.len(), 2, "{parts:?}");
            assert_eq!(parts[0].name, "note");
            assert!(
                matches!(&parts[0].value, PartValue::Text { value, .. } if value == "hi"),
                "{parts:?}"
            );
            assert_eq!(parts[1].name, "receipt");
            assert!(
                matches!(&parts[1].value, PartValue::File { path, .. } if path == "/tmp/r.png"),
                "{parts:?}"
            );
        }
        other => panic!("Upload receipt body: {other:?}"),
    }
    let w = warning_where(
        &imported.warnings,
        "import.file_outside_workspace",
        "location",
        "Shop API / Orders / Upload receipt",
    );
    assert_eq!(arg(w, "path"), "/tmp/r.png");
}

#[test]
fn ac01_d_file_mode_is_binary_and_graphql_is_raw_json() {
    let imported = postman::parse(&fixture("extras.postman_collection.json")).unwrap();
    let c = &imported.collections[0];
    assert!(
        matches!(request(c, "Binary").body, Body::Binary { .. }),
        "{:?}",
        request(c, "Binary").body
    );
    match &request(c, "GraphQL").body {
        Body::Raw { lang, text, .. } => {
            assert_eq!(*lang, RawLang::Json);
            let v: serde_json::Value = serde_json::from_str(text).unwrap();
            assert_eq!(v["query"], "{ me { id } }");
            assert!(v.get("variables").is_some(), "{text}");
        }
        other => panic!("GraphQL body: {other:?}"),
    }
    warning_where(
        &imported.warnings,
        "import.graphql_as_raw",
        "location",
        "Extras / GraphQL",
    );
}

#[test]
fn ac01_e_auth_kinds_map_to_the_same_values() {
    let imported = shop();
    let c = &imported.collections[0];
    assert!(
        matches!(&c.auth, Auth::Bearer(BearerAuth { token, .. }) if token == "{{token}}"),
        "collection auth: {:?}",
        c.auth
    );
    assert_eq!(request(c, "Login").auth, Auth::None);
    assert_eq!(request(c, "List orders").auth, Auth::Inherit);

    let extras = postman::parse(&fixture("extras.postman_collection.json")).unwrap();
    let e = &extras.collections[0];
    assert!(
        matches!(&request(e, "Basic").auth,
            Auth::Basic(BasicAuth { username, password, .. }) if username == "alice" && password == "pw"),
        "{:?}",
        request(e, "Basic").auth
    );
    assert!(
        matches!(&request(e, "ApiKey").auth,
            Auth::ApiKey(ApiKeyAuth { key, value, add_to: AuthPlacement::Header, .. })
                if key == "X-Key" && value == "k1"),
        "{:?}",
        request(e, "ApiKey").auth
    );
    assert!(
        matches!(&request(e, "Digest").auth,
            Auth::Digest(DigestAuth { username, password, .. }) if username == "dave" && password == "dpw"),
        "{:?}",
        request(e, "Digest").auth
    );
}

#[test]
fn ac01_f_unsupported_auth_is_none_never_inherit_with_warning() {
    let imported = shop();
    assert_eq!(request(&imported.collections[0], "Legacy").auth, Auth::None);
    let w = warning_where(
        &imported.warnings,
        "import.auth_unsupported",
        "location",
        "Shop API / Orders / Legacy",
    );
    assert_eq!(arg(w, "kind"), "ntlm");
}

#[test]
fn ac01_g_events_kept_verbatim_on_request_folder_and_collection() {
    let imported = shop();
    let login = request(&imported.collections[0], "Login");
    let raw = fixture_json("shop.postman_collection.json");
    assert_eq!(
        login.extra.get("scripts"),
        Some(&raw["item"][0]["item"][0]["event"]),
        "Login extra: {:?}",
        login.extra
    );
    warning_where(
        &imported.warnings,
        "import.script_kept",
        "location",
        "Shop API / Auth / Login",
    );

    let extras = postman::parse(&fixture("extras.postman_collection.json")).unwrap();
    let raw = fixture_json("extras.postman_collection.json");
    let c = &extras.collections[0];
    assert_eq!(c.extra.get("scripts"), Some(&raw["event"]), "{:?}", c.extra);
    let f = folder(&c.items, "F");
    assert_eq!(
        f.extra.get("scripts"),
        Some(&raw["item"][0]["event"]),
        "{:?}",
        f.extra
    );
    warning_where(&extras.warnings, "import.script_kept", "location", "Extras");
    warning_where(
        &extras.warnings,
        "import.script_kept",
        "location",
        "Extras / F",
    );
}

#[test]
fn ac01_h_response_becomes_example_of_its_request() {
    let imported = shop();
    assert_eq!(imported.examples.len(), 1);
    let e = &imported.examples[0];
    let create = request(&imported.collections[0], "Create order");
    assert_eq!(e.example.request_id, create.id);
    assert_eq!(e.example.name, "Created");
    assert_eq!(e.example.response.status, 201);
    assert_eq!(e.body, b"{\"id\":1}".to_vec());
}

#[test]
fn ac01_i_collection_variables_templates_and_unknown_keys_kept() {
    let imported = shop();
    let c = &imported.collections[0];
    let vars: Vec<(String, String)> = c
        .variables
        .iter()
        .map(|v| (v.key.clone(), v.value.clone()))
        .collect();
    assert_eq!(
        vars,
        [("baseUrl".to_string(), "https://api.shop.test".to_string())]
    );
    for r in all_requests(&c.items) {
        assert!(r.url.starts_with("{{baseUrl}}/"), "{}: {}", r.name, r.url);
    }
    assert!(
        format!("{:?}", c.extra).contains("_postman_id"),
        "collection extra: {:?}",
        c.extra
    );
    let get = request(c, "Get order");
    assert!(
        format!("{:?}", get.extra).contains("protocolProfileBehavior"),
        "Get order extra: {:?}",
        get.extra
    );
    for w in &imported.warnings {
        let text = format!("{w:?}");
        assert!(
            !text.contains("_postman_id") && !text.contains("protocolProfileBehavior"),
            "unknown keys must not warn: {w:?}"
        );
    }
}

#[test]
fn ac01_j_v2_0_schema_gives_the_same_import() {
    let v21 = fixture_text("shop.postman_collection.json");
    let v20 = v21.replace(
        "https://schema.getpostman.com/json/collection/v2.1.0/collection.json",
        "https://schema.getpostman.com/json/collection/v2.0.0/collection.json",
    );
    assert_ne!(v20, v21);
    let a = renumber(postman::parse(v21.as_bytes()).unwrap());
    let b = renumber(postman::parse(v20.as_bytes()).unwrap());
    assert_eq!(b, a);
}

#[test]
fn ac01_j_postman_v1_is_unsupported_version() {
    let (code, args) = err_of(postman::parse(&fixture("old_v1.postman_collection.json")));
    assert_eq!(code, "import.unsupported_version");
    assert_eq!(args.get("format").map(String::as_str), Some("postman"));
    assert_eq!(args.get("version").map(String::as_str), Some("1"));
}

#[test]
fn ac01_k_goldens_of_every_postman_fixture_match() {
    let dir = shared_fixture("postman");
    let mut checked = 0;
    let mut entries: Vec<_> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .map(|e| e.unwrap().path())
        .collect();
    entries.sort();
    for path in entries {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let Some(stem) = name.strip_suffix(".json") else {
            continue;
        };
        let expected = dir.join(format!("{stem}.expected.yaml"));
        if !expected.exists() {
            continue;
        }
        let bytes = std::fs::read(&path).unwrap();
        let format =
            sendrook_import::detect(&bytes, name).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        let imported =
            sendrook_import::parse(format, &bytes).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        assert_golden(&expected, &renumber(imported));
        checked += 1;
    }
    assert!(
        checked >= 3,
        "expected goldens for collection, environment and globals in {}, found {checked}",
        dir.display()
    );
}

#[test]
fn ac01_l_disabled_body_is_none_with_warning() {
    let imported = postman::parse(&fixture("extras.postman_collection.json")).unwrap();
    assert_eq!(
        request(&imported.collections[0], "Disabled body").body,
        Body::None
    );
    warning_where(
        &imported.warnings,
        "import.body_disabled",
        "location",
        "Extras / Disabled body",
    );
}

#[test]
fn ac01_m_item_not_an_array_is_invalid_at_collection() {
    let (code, args) = err_of(postman::parse(&fixture(
        "broken_item.postman_collection.json",
    )));
    assert_eq!(code, "import.invalid");
    assert_eq!(args.get("location").map(String::as_str), Some("Broken"));
}

#[test]
fn ac01_parse_dispatch_matches_postman_parse() {
    let bytes = fixture("shop.postman_collection.json");
    let via = sendrook_import::parse(ImportFormat::PostmanCollection, &bytes).unwrap();
    assert_eq!(renumber(via), renumber(shop()));
}

#[test]
fn ac02_a_environment_with_secret_row_and_imported_secret() {
    let imported = postman::parse_environment(&fixture("dev.postman_environment.json")).unwrap();
    assert!(imported.collections.is_empty());
    assert_eq!(imported.environments.len(), 1);
    let env = &imported.environments[0];
    assert_eq!(env.name, "Dev");
    let rows: Vec<(&str, &str, bool, bool)> = env
        .variables
        .iter()
        .map(|v| (v.key.as_str(), v.value.as_str(), v.enabled, v.secret))
        .collect();
    assert_eq!(
        rows,
        [
            ("baseUrl", "https://dev.shop.test", true, false),
            ("token", "", true, true),
            ("old", "x", false, false),
        ]
    );
    assert_eq!(imported.secrets.len(), 1);
    let s = &imported.secrets[0];
    assert_eq!(s.scope, SecretScope::Environment { id: env.id });
    assert_eq!(s.key, "token");
    assert_eq!(s.value, "s3cr3t");
    assert!(
        !format!("{s:?}").contains("s3cr3t"),
        "Debug of ImportedSecret leaks the value"
    );

    let via = sendrook_import::parse(
        ImportFormat::PostmanEnvironment,
        &fixture("dev.postman_environment.json"),
    )
    .unwrap();
    assert_eq!(renumber(via), renumber(imported));
}

#[test]
fn ac02_b_globals_rows_and_globals_secret() {
    let bytes = fixture("workspace.postman_globals.json");
    let imported = postman::parse_environment(&bytes).unwrap();
    assert!(imported.environments.is_empty());
    let rows: Vec<(&str, &str, bool)> = imported
        .globals
        .iter()
        .map(|v| (v.key.as_str(), v.value.as_str(), v.secret))
        .collect();
    assert_eq!(
        rows,
        [
            ("baseUrl", "https://global.shop.test", false),
            ("apiKey", "", true),
            ("region", "eu", false),
        ]
    );
    assert_eq!(imported.secrets.len(), 1);
    assert_eq!(imported.secrets[0].scope, SecretScope::Globals);
    assert_eq!(imported.secrets[0].key, "apiKey");
    assert_eq!(imported.secrets[0].value, "g-s3cr3t");

    let via = sendrook_import::parse(ImportFormat::PostmanGlobals, &bytes).unwrap();
    assert_eq!(renumber(via), renumber(imported));
}
