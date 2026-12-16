//! Hardening of the HAR and OpenAPI 3 collection exporters.
//!
//! Clause map (ship-review convergence decision):
//! - `export.auth_unsupported` from HAR/OpenAPI carries `lang` (`har`/`openapi3`) and `auth`
//!   (the auth kind id): `auth_unsupported_names_lang_and_auth_*`.
//! - a plugin auth exported to Postman is `{"type":"noauth"}` after its
//!   `export.auth_unsupported`, never inheritance of the parent's credentials:
//!   `plugin_auth_is_noauth_in_postman`.
//! - a URL userinfo password (HAR `request.url`, OpenAPI `servers[].url`) is written as
//!   `user:***@` with one `export.credential_masked {location}`: `userinfo_password_*`.
//! - every non-empty `extra` key the exporter does not map (e.g. `bruno`) gives
//!   `export.field_dropped {format}`; an empty one gives nothing: `unmapped_extra_*`.

use sendrook_import::export::postman::ExampleIn;
use sendrook_import::export::{har, openapi, postman};
use sendrook_model::{Collection, Diagnostic, Exported, Item, from_yaml};
use serde_json::Value;

const DIGEST: &str = r#"
id: "00000000000000000000000001"
name: Legacy API
items:
  - type: request
    id: "00000000000000000000000002"
    name: Legacy
    method: GET
    url: "https://api.test/legacy"
    auth:
      type: digest
      username: bob
      password: s3cret
"#;

const PLUGIN_UNDER_BEARER: &str = r#"
id: "00000000000000000000000001"
name: Plugin API
auth:
  type: bearer
  token: parent-token
items:
  - type: request
    id: "00000000000000000000000002"
    name: Signed
    method: GET
    url: "https://api.test/x"
    auth:
      type: plugin
      plugin: acme-sign
      auth_type: hmac
"#;

const USERINFO: &str = r#"
id: "00000000000000000000000001"
name: Userinfo API
items:
  - type: request
    id: "00000000000000000000000002"
    name: Private
    method: GET
    url: "https://ann:hunter2@api.test/x"
"#;

const BRUNO_EXTRA: &str = r#"
id: "00000000000000000000000001"
name: Bruno API
items:
  - type: request
    id: "00000000000000000000000002"
    name: Scripted
    method: GET
    url: "https://api.test/x"
    bruno:
      script:pre-request: "req.setHeader('X-A', '1');"
"#;

const EMPTY_EXTRA: &str = r#"
id: "00000000000000000000000001"
name: Bruno API
items:
  - type: request
    id: "00000000000000000000000002"
    name: Plain
    method: GET
    url: "https://api.test/x"
    bruno: {}
"#;

const PLAIN: &str = r#"
id: "00000000000000000000000001"
name: Bruno API
items:
  - type: request
    id: "00000000000000000000000002"
    name: Plain
    method: GET
    url: "https://api.test/x"
"#;

fn collection(yaml: &str) -> Collection {
    from_yaml(yaml).unwrap()
}

fn warnings<'a>(exported: &'a Exported, code: &str) -> Vec<&'a Diagnostic> {
    exported
        .warnings
        .iter()
        .filter(|w| w.code == code)
        .collect()
}

fn arg<'a>(d: &'a Diagnostic, name: &str) -> Option<&'a str> {
    d.args.get(name).map(|v| v.as_str())
}

/// The serde id of the auth kind of the only request of `c`.
fn auth_id(c: &Collection) -> String {
    let Some(Item::Request(r)) = c.items.first() else {
        panic!("no request")
    };
    serde_json::to_value(&r.auth).unwrap()["type"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn assert_auth_unsupported(exported: &Exported, lang: &str, auth: &str) {
    let found = warnings(exported, "export.auth_unsupported");
    assert_eq!(found.len(), 1, "{:?}", exported.warnings);
    assert_eq!(arg(found[0], "lang"), Some(lang), "{:?}", found[0]);
    assert_eq!(arg(found[0], "auth"), Some(auth), "{:?}", found[0]);
}

#[test]
fn auth_unsupported_names_lang_and_auth_in_har() {
    let c = collection(DIGEST);
    assert_auth_unsupported(&har::export(&c, &[]), "har", &auth_id(&c));
}

#[test]
fn auth_unsupported_names_lang_and_auth_in_openapi() {
    let c = collection(DIGEST);
    assert_auth_unsupported(&openapi::export(&c, &[]), "openapi3", &auth_id(&c));
}

#[test]
fn plugin_auth_is_noauth_in_postman() {
    let exported = postman::export(&collection(PLUGIN_UNDER_BEARER), &[]);
    assert_auth_unsupported(&exported, "postman", "plugin");
    let v: Value = serde_json::from_str(&exported.text).unwrap();
    assert_eq!(v["auth"]["type"], "bearer", "{v}");
    assert_eq!(
        v["item"][0]["request"]["auth"],
        serde_json::json!({ "type": "noauth" }),
        "{v}"
    );
}

fn assert_one_masked(exported: &Exported) {
    let masked = warnings(exported, "export.credential_masked");
    assert_eq!(masked.len(), 1, "{:?}", exported.warnings);
    assert!(
        arg(masked[0], "location").is_some_and(|l| !l.is_empty()),
        "{:?}",
        masked[0]
    );
}

#[test]
fn userinfo_password_masked_in_har_request_url() {
    let exported = har::export(&collection(USERINFO), &[]);
    assert!(!exported.text.contains("hunter2"), "{}", exported.text);
    let doc: Value = serde_json::from_str(&exported.text).unwrap();
    let url = doc["log"]["entries"][0]["request"]["url"].as_str().unwrap();
    assert!(url.contains("ann:***@api.test"), "{url}");
    assert_one_masked(&exported);
}

#[test]
fn userinfo_password_masked_in_openapi_servers() {
    let exported = openapi::export(&collection(USERINFO), &[]);
    assert!(!exported.text.contains("hunter2"), "{}", exported.text);
    let doc = sendrook_import::openapi::decode(exported.text.as_bytes()).unwrap();
    let mut lists: Vec<&Value> = vec![&doc["servers"]];
    for ops in doc["paths"]
        .as_object()
        .into_iter()
        .flat_map(|p| p.values())
    {
        lists.extend(
            ops.as_object()
                .into_iter()
                .flat_map(|o| o.values())
                .map(|op| &op["servers"]),
        );
    }
    let urls: Vec<&str> = lists
        .into_iter()
        .flat_map(|l| l.as_array().into_iter().flatten())
        .filter_map(|s| s["url"].as_str())
        .collect();
    assert!(
        urls.iter().any(|u| u.contains("ann:***@api.test")),
        "{urls:?}"
    );
    assert_one_masked(&exported);
}

/// `export.field_dropped` warnings of `exported` with `format`.
fn dropped(exported: &Exported, format: &str) -> usize {
    let found = warnings(exported, "export.field_dropped");
    for w in &found {
        assert_eq!(arg(w, "format"), Some(format), "{w:?}");
    }
    found.len()
}

/// `export.field_dropped` count with `yaml` minus the same request without `extra.bruno`.
fn extra_dropped(
    export: fn(&Collection, &[ExampleIn<'_>]) -> Exported,
    yaml: &str,
    format: &str,
) -> isize {
    let with = dropped(&export(&collection(yaml), &[]), format);
    let without = dropped(&export(&collection(PLAIN), &[]), format);
    with as isize - without as isize
}

#[test]
fn unmapped_extra_key_reported_as_field_dropped_in_har() {
    assert_eq!(extra_dropped(har::export, BRUNO_EXTRA, "har"), 1);
}

#[test]
fn unmapped_extra_key_reported_as_field_dropped_in_openapi() {
    assert_eq!(extra_dropped(openapi::export, BRUNO_EXTRA, "openapi3"), 1);
}

#[test]
fn unmapped_extra_key_that_is_empty_is_not_reported() {
    assert_eq!(extra_dropped(har::export, EMPTY_EXTRA, "har"), 0);
    assert_eq!(extra_dropped(openapi::export, EMPTY_EXTRA, "openapi3"), 0);
}
