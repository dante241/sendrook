//! Plugin auth in request files: secret fields and the format version 11 (M11B).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use sendrook_model::{Auth, BearerAuth, CURRENT_FORMAT_VERSION, Extra, Item, KeyValue, PluginAuth};
use sendrook_workspace::{
    AUTH_FORMAT_VERSION, MQTT_SOAP_FORMAT_VERSION, Opened, PLUGIN_FORMAT_VERSION, create, open,
    save,
};

use super::{format_version, manifest, text};
use crate::common::{changed, collection, folder, request, snapshot};

fn plugin_auth() -> Auth {
    Auth::Plugin(PluginAuth {
        plugin: "auth-const".into(),
        auth_type: "token".into(),
        fields: BTreeMap::from([
            ("user".to_string(), "{{user}}".to_string()),
            ("key".to_string(), "k-secret-1".to_string()),
        ]),
        extra: Extra::new(),
    })
}

fn bearer() -> Auth {
    Auth::Bearer(BearerAuth {
        token: "{{user}}".into(),
        prefix: None,
        extra: Extra::new(),
    })
}

fn get_me_file(dir: &Path) -> PathBuf {
    dir.join("collections").join("shop").join("get-me.req.yaml")
}

/// Workspace W (storage part): collection `Shop` (auth Bearer) → request `Get me`
/// with `request_auth`; saved once.
fn shop(dir: &Path, collection_auth: Auth, request_auth: Auth) -> Opened {
    let mut o = create(dir, "Shop").unwrap();
    let mut get_me = request("Get me");
    get_me.headers.push(KeyValue {
        key: "Accept".into(),
        value: "application/json".into(),
        enabled: true,
        description: None,
        extra: Extra::new(),
    });
    get_me.auth = request_auth;
    let mut c = collection("Shop", vec![Item::Request(get_me)]);
    c.auth = collection_auth;
    o.workspace.collections.push(c);
    save(&o.workspace, dir, &mut o.file_index).unwrap();
    o
}

/// Load → save without edits.
fn resave(dir: &Path) {
    let mut o = open(dir).unwrap();
    save(&o.workspace, dir, &mut o.file_index).unwrap();
}

/// The `auth:` block of a request file: from `auth:` up to the next top-level key.
fn auth_block(yaml: &str) -> String {
    let start = yaml
        .find("\nauth:\n")
        .unwrap_or_else(|| panic!("no top-level auth block:\n{yaml}"))
        + 1;
    let rest = &yaml[start..];
    let end = rest
        .match_indices('\n')
        .map(|(i, _)| i + 1)
        .find(|&i| i < rest.len() && !rest[i..].starts_with(' '))
        .unwrap_or(rest.len());
    rest[..end].to_string()
}

/// AC-21.a: W saved with `Get me` on plugin auth → `sendrook.yaml` `format_version: 11`.
#[test]
fn ac21_a_plugin_auth_on_request_raises_format_version_to_11() {
    let dir = tempfile::tempdir().unwrap();
    shop(dir.path(), bearer(), plugin_auth());

    let m = text(&manifest(dir.path()));
    assert!(m.contains("format_version: 11\n"), "{m}");
    assert_eq!(format_version(dir.path()), 11);
}

/// AC-21.b: the request file carries `auth:` with `type: plugin`, `plugin`,
/// `auth_type`, and `fields` whose keys are sorted by name.
#[test]
fn ac21_b_request_file_has_plugin_auth_block_with_sorted_fields() {
    let dir = tempfile::tempdir().unwrap();
    shop(dir.path(), bearer(), plugin_auth());

    let yaml = text(&get_me_file(dir.path()));
    let auth = auth_block(&yaml);
    assert!(auth.contains("type: plugin\n"), "{auth}");
    assert!(auth.contains("plugin: auth-const\n"), "{auth}");
    assert!(auth.contains("auth_type: token\n"), "{auth}");
    let fields = auth
        .find("fields:\n")
        .unwrap_or_else(|| panic!("no fields map:\n{auth}"));
    let key = auth[fields..]
        .find("key: k-secret-1\n")
        .unwrap_or_else(|| panic!("no `key` field:\n{auth}"));
    let user = auth[fields..]
        .find("user: ")
        .unwrap_or_else(|| panic!("no `user` field:\n{auth}"));
    assert!(key < user, "fields keys must be sorted by name:\n{auth}");
    assert!(auth[fields..].contains("{{user}}"), "{auth}");

    let o = open(dir.path()).unwrap();
    let Item::Request(r) = &o.workspace.collections[0].items[0] else {
        panic!("expected request");
    };
    assert_eq!(r.auth, plugin_auth());
}

/// AC-21.b: a hand-added unknown key `x: 1` in the plugin auth block survives
/// load → save.
#[test]
fn ac21_b_unknown_auth_key_survives_load_save() {
    let dir = tempfile::tempdir().unwrap();
    shop(dir.path(), bearer(), plugin_auth());
    let file = get_me_file(dir.path());
    let yaml = text(&file);
    let line = yaml
        .lines()
        .find(|l| l.trim_start() == "auth_type: token")
        .unwrap_or_else(|| panic!("no auth_type line:\n{yaml}"));
    let indent = &line[..line.len() - line.trim_start().len()];
    let edited = yaml.replacen(&format!("{line}\n"), &format!("{line}\n{indent}x: 1\n"), 1);
    assert_ne!(edited, yaml);
    fs::write(&file, &edited).unwrap();

    let mut o = open(dir.path()).unwrap();
    let Item::Request(r) = &mut o.workspace.collections[0].items[0] else {
        panic!("expected request");
    };
    let Auth::Plugin(p) = &r.auth else {
        panic!("expected plugin auth, got {:?}", r.auth);
    };
    assert!(p.extra.contains_key("x"), "extra lost: {:?}", p.extra);
    // Force a rewrite of the request file through an unrelated edit.
    r.description = "edited".into();
    save(&o.workspace, dir.path(), &mut o.file_index).unwrap();

    let auth = auth_block(&text(&file));
    assert!(auth.contains("x: 1\n"), "unknown key dropped:\n{auth}");
    assert!(auth.contains("type: plugin\n"), "{auth}");
}

/// AC-21.b / AR-22: load → save without edits leaves every file byte-identical.
#[test]
fn ac21_b_load_save_unchanged_is_byte_identical() {
    let dir = tempfile::tempdir().unwrap();
    shop(dir.path(), bearer(), plugin_auth());
    let before = snapshot(dir.path());

    resave(dir.path());

    assert_eq!(
        changed(&before, &snapshot(dir.path())),
        Vec::<String>::new()
    );
}

/// AC-21.b: plugin auth on the collection `Shop` (or on a folder) instead of the
/// request also raises `format_version` to 11.
#[test]
fn ac21_b_plugin_auth_on_collection_or_folder_raises_format_version_to_11() {
    let dir = tempfile::tempdir().unwrap();
    shop(dir.path(), plugin_auth(), Auth::Inherit);
    let m = text(&manifest(dir.path()));
    assert!(m.contains("format_version: 11\n"), "collection:\n{m}");

    let dir = tempfile::tempdir().unwrap();
    let mut o = create(dir.path(), "Shop").unwrap();
    let mut f = folder("Users", vec![Item::Request(request("Get me"))]);
    f.auth = plugin_auth();
    o.workspace
        .collections
        .push(collection("Shop", vec![Item::Folder(f)]));
    save(&o.workspace, dir.path(), &mut o.file_index).unwrap();
    let m = text(&manifest(dir.path()));
    assert!(m.contains("format_version: 11\n"), "folder:\n{m}");
}

/// AC-21.c: version constants.
#[test]
fn ac21_c_format_version_constants() {
    assert_eq!(CURRENT_FORMAT_VERSION, 11);
    assert_eq!(PLUGIN_FORMAT_VERSION, 11);
    assert_eq!(MQTT_SOAP_FORMAT_VERSION, 10);
}

/// AC-21.d: a workspace with Bearer auth only stays at `AUTH_FORMAT_VERSION` (< 11).
#[test]
fn ac21_d_bearer_only_keeps_auth_format_version() {
    let dir = tempfile::tempdir().unwrap();
    shop(dir.path(), bearer(), Auth::Inherit);

    const { assert!(AUTH_FORMAT_VERSION < 11) };
    assert_eq!(format_version(dir.path()), AUTH_FORMAT_VERSION);
    let m = text(&manifest(dir.path()));
    assert!(
        m.contains(&format!("format_version: {AUTH_FORMAT_VERSION}\n")),
        "{m}"
    );
}

/// AC-21.d: manifest `format_version: 12` → opened read-only with
/// `workspace.format_too_new {found:"12", supported:"11"}`.
#[test]
fn ac21_d_manifest_12_opens_read_only_with_format_too_new() {
    let dir = tempfile::tempdir().unwrap();
    shop(dir.path(), bearer(), plugin_auth());
    let m = manifest(dir.path());
    let raised = text(&m).replace("format_version: 11\n", "format_version: 12\n");
    assert!(raised.contains("format_version: 12\n"), "{raised}");
    fs::write(&m, &raised).unwrap();

    let o = open(dir.path()).unwrap();
    assert!(o.read_only);
    let w = o
        .warnings
        .iter()
        .find(|d| d.code == "workspace.format_too_new")
        .unwrap_or_else(|| panic!("no format_too_new warning: {:?}", o.warnings));
    assert_eq!(w.args.get("found").map(String::as_str), Some("12"));
    assert_eq!(w.args.get("supported").map(String::as_str), Some("11"));
}
