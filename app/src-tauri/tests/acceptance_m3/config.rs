//! D21 config commands over IPC: environments, globals, collection/folder
//! config, CAS on `vars_revision`, active environment and the read-only
//! queries (`vars_context`, `request_inherited_headers`). AC-03.a…AC-03.d.

use std::fs;

use serde_json::{Value, json};

use crate::m3::{
    Server, add_env, completed, create, env_named, files, files_named_containing, harness,
    revision, send, set_globals, templated_workspace, var, workspace,
};

fn code(e: &Value) -> &str {
    e["code"].as_str().unwrap_or_default()
}

#[test]
fn ac03_a_env_create_adds_env_file_and_bumps_revision() {
    let h = harness();
    let ws = workspace(&h.main, "http://127.0.0.1:9/");
    let r = revision(&h.main);
    let snap = h.ok(
        "env_create",
        json!({ "name": "Dev", "expectedRevision": r }),
    );
    assert_eq!(snap["revision"].as_u64(), Some(r + 1), "{snap}");
    let dev = env_named(&snap, "Dev");
    let id = dev["id"].as_str().unwrap();
    assert_eq!(id.len(), 26, "ULID id: {id}");
    assert_ne!(id, ws.request);
    assert!(ws.file("environments/dev.env.yaml").is_file());
    assert_eq!(revision(&h.main), r + 1);
}

#[test]
fn ac03_a_env_create_rejects_duplicate_and_blank_names() {
    let h = harness();
    let _ws = workspace(&h.main, "http://127.0.0.1:9/");
    add_env(&h.main, "Dev", json!([]));
    let r = revision(&h.main);
    let e = h.err(
        "env_create",
        json!({ "name": "dEV", "expectedRevision": r }),
    );
    assert_eq!(code(&e), "env.duplicate_name", "{e}");
    for blank in ["", "   "] {
        let e = h.err(
            "env_create",
            json!({ "name": blank, "expectedRevision": r }),
        );
        assert_eq!(code(&e), "env.invalid_name", "{blank:?}: {e}");
    }
    assert_eq!(revision(&h.main), r, "failed writes keep the revision");
}

#[test]
fn ac03_b_env_save_renames_file_and_env_delete_removes_it() {
    let h = harness();
    let ws = workspace(&h.main, "http://127.0.0.1:9/");
    let id = add_env(&h.main, "Dev", json!([]));
    let r = revision(&h.main);
    let env = json!({ "id": id, "name": "Staging", "variables": [var("host", "h1")] });
    let snap = h.ok(
        "env_save",
        json!({ "environment": env, "expectedRevision": r }),
    );
    assert_eq!(snap["revision"].as_u64(), Some(r + 1));
    assert_eq!(env_named(&snap, "Staging")["variables"][0]["value"], "h1");
    assert!(!ws.file("environments/dev.env.yaml").exists());
    let text = fs::read_to_string(ws.file("environments/staging.env.yaml")).unwrap();
    assert!(text.contains("host") && text.contains("h1"), "{text}");

    let snap =
        h.ok("env_delete", json!({ "id": id, "expectedRevision": r + 1 }))["snapshot"].clone();
    assert_eq!(snap["revision"].as_u64(), Some(r + 2));
    assert!(snap["environments"].as_array().unwrap().is_empty());
    assert!(!ws.file("environments/staging.env.yaml").exists());
}

#[test]
fn ac03_b_globals_set_writes_manifest() {
    let h = harness();
    let ws = workspace(&h.main, "http://127.0.0.1:9/");
    let r = revision(&h.main);
    let snap = set_globals(&h.main, json!([var("gkey", "gval")]));
    assert_eq!(snap["revision"].as_u64(), Some(r + 1));
    assert_eq!(snap["globals"][0]["key"], "gkey");
    let manifest = fs::read_to_string(ws.file("sendrook.yaml")).unwrap();
    assert!(
        manifest.contains("variables:") && manifest.contains("gkey"),
        "{manifest}"
    );
    assert_eq!(h.ok("env_list", json!({}))["globals"][0]["value"], "gval");
}

#[test]
fn ac03_b_item_config_set_writes_collection_and_folder_meta() {
    let h = harness();
    let ws = workspace(&h.main, "http://127.0.0.1:9/");
    let folder = create(
        &h.main,
        json!({ "Collection": ws.collection }),
        "Folder",
        "Admin",
    );
    let r = revision(&h.main);
    let header = json!({ "key": "X-Col", "value": "c1" });
    let cfg = h.ok(
        "item_config_set",
        json!({
            "id": ws.collection,
            "variables": [var("colvar", "1")],
            "headers": [header],
            "auth": { "type": "inherit" },
            "expectedRevision": r,
        }),
    );
    assert_eq!(cfg["revision"].as_u64(), Some(r + 1));
    assert_eq!(cfg["id"], ws.collection);
    assert_eq!(
        files_named_containing(&ws.root(), "_collection.yaml", "colvar").len(),
        1
    );

    let cfg = h.ok(
        "item_config_set",
        json!({
            "id": folder,
            "variables": [var("foldervar", "2")],
            "headers": [],
            "auth": { "type": "inherit" },
            "expectedRevision": r + 1,
        }),
    );
    assert_eq!(cfg["revision"].as_u64(), Some(r + 2));
    assert_eq!(
        files_named_containing(&ws.root(), "_folder.yaml", "foldervar").len(),
        1
    );

    let got = h.ok("item_config_get", json!({ "id": ws.collection }));
    assert_eq!(got["variables"][0]["key"], "colvar");
    assert_eq!(got["headers"][0]["key"], "X-Col");
    assert_eq!(got["revision"].as_u64(), Some(r + 2));
}

#[test]
fn ac03_b_request_inherited_headers_lists_collection_header() {
    let h = harness();
    let ws = workspace(&h.main, "http://127.0.0.1:9/");
    h.ok(
        "item_config_set",
        json!({
            "id": ws.collection,
            "variables": [],
            "headers": [{ "key": "X-Col", "value": "c1" }],
            "auth": { "type": "inherit" },
            "expectedRevision": revision(&h.main),
        }),
    );
    let inherited = h.ok("request_inherited_headers", json!({ "id": ws.request }));
    let row = inherited
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"] == "X-Col")
        .cloned()
        .unwrap_or_else(|| panic!("no X-Col in {inherited}"));
    assert_eq!(row["value"], "c1");
    assert_eq!(row["state"], "active");
    assert_eq!(row["origin"]["kind"], "collection");
    assert_eq!(row["origin"]["id"], ws.collection);
}

#[test]
fn ac03_c_stale_revision_is_rejected_without_touching_files() {
    let h = harness();
    let ws = workspace(&h.main, "http://127.0.0.1:9/");
    let id = add_env(&h.main, "Dev", json!([]));
    let r = revision(&h.main);
    let stale = r + 7;
    let before = files(&ws.root());
    let attempts = [
        (
            "env_create",
            json!({ "name": "Prod", "expectedRevision": stale }),
        ),
        (
            "env_save",
            json!({
                "environment": { "id": id, "name": "Dev", "variables": [var("k", "v")] },
                "expectedRevision": stale,
            }),
        ),
        ("env_delete", json!({ "id": id, "expectedRevision": stale })),
        (
            "globals_set",
            json!({ "variables": [var("g", "1")], "expectedRevision": stale }),
        ),
        (
            "item_config_set",
            json!({
                "id": ws.collection,
                "variables": [var("c", "1")],
                "headers": [],
                "auth": { "type": "inherit" },
                "expectedRevision": stale,
            }),
        ),
    ];
    for (cmd, args) in attempts {
        let e = h.err(cmd, args);
        assert_eq!(code(&e), "vars.stale_revision", "{cmd}: {e}");
    }
    assert_eq!(files(&ws.root()), before, "no file changed");
    assert_eq!(revision(&h.main), r, "revision unchanged");
}

fn local_yaml(ws: &crate::m3::Ws) -> String {
    fs::read_to_string(ws.file(".sendrook/local.yaml")).unwrap_or_default()
}

#[test]
fn ac03_d_env_select_persists_active_env_and_next_send_uses_it() {
    let h = harness();
    let srv = Server::start();
    let ws = templated_workspace(&h.main, &srv, "{{base}}/{{who}}");
    let dev = add_env(&h.main, "Dev", json!([var("who", "dev")]));
    let r = revision(&h.main);

    let snap = h.ok("env_select", json!({ "id": dev }));
    assert_eq!(snap["active"], dev);
    assert_eq!(snap["revision"].as_u64(), Some(r), "select keeps revision");
    assert!(
        local_yaml(&ws).contains(&format!("active_env: {dev}")),
        "{}",
        local_yaml(&ws)
    );
    assert_eq!(h.ok("env_list", json!({}))["active"], dev);
    let view = completed(&send(&h.main, &ws.request, json!({})));
    assert_eq!(view["status"], 200, "{view}");

    let snap = h.ok("env_select", json!({ "id": null }));
    assert!(snap["active"].is_null(), "{snap}");
    assert!(
        !local_yaml(&ws).contains("active_env"),
        "{}",
        local_yaml(&ws)
    );
    completed(&send(&h.main, &ws.request, json!({})));
    assert_eq!(srv.paths(), vec!["/dev".to_string(), "/global".to_string()]);
}

#[test]
fn ac03_d_vars_context_reports_active_env_layer() {
    let h = harness();
    let srv = Server::start();
    let ws = templated_workspace(&h.main, &srv, "{{base}}/{{who}}");
    let dev = add_env(&h.main, "Dev", json!([var("who", "dev")]));
    h.ok("env_select", json!({ "id": dev }));
    let ctx = h.ok("vars_context", json!({ "requestId": ws.request }));
    assert_eq!(ctx["request_id"], ws.request);
    assert_eq!(ctx["revision"].as_u64(), Some(revision(&h.main)));
    let who = ctx["variables"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["name"] == "who")
        .cloned()
        .unwrap_or_else(|| panic!("no `who` in {ctx}"));
    assert_eq!(who["layer"], "environment", "{who}");
    assert_eq!(who["value"], "dev", "{who}");
}
