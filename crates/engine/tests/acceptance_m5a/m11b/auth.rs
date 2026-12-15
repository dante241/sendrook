//! The plugin auth type: the workspace format (`format_version` 11, the request file
//! layout, unknown keys and byte-stable re-saves through `sendrook_workspace`), a send
//! with `auth-const` (headers, query, origin, masked input and records), and the
//! failures before the network (not installed, not enabled, auth type gone).
//!
//! | Clause | Test |
//! |---|---|
//! | AC-21.a | `ac21_a_plugin_auth_saves_format_11` |
//! | AC-21.b | `ac21_b_request_file_layout_unknown_keys_and_stable_resave` |
//! | AC-21.c | `ac21_c_format_constants` |
//! | AC-21.d | `ac21_d_bearer_only_keeps_its_format_and_12_is_read_only` |
//! | AC-22.a | `ac22_a_auth_output_reaches_the_server` |
//! | AC-22.b | `ac22_b_plugin_headers_have_origin_auth` |
//! | AC-22.c | `ac22_c_input_carries_the_resolved_request` |
//! | AC-22.d | `ac22_d_records_hold_no_credentials` |
//! | AC-22.e | `ac22_e_own_header_wins_and_untrusted_scripts_do_not_stop_the_plugin` |
//! | AC-23.a | `ac23_a_not_installed_fails_before_the_network` |
//! | AC-23.b | `ac23_b_new_or_disabled_fails_before_the_network` |
//! | AC-23.c | `ac23_c_auth_type_gone_after_replace` |
//! | AC-23.d | `ac23_d_saving_without_the_plugin_keeps_the_file` |
//! | AC-23.e | `ac23_e_store_folder_gone_at_restart_is_not_installed` |

use std::fs;
use std::path::Path;

use sendrook_model::{
    Auth, BearerAuth, HeaderOriginKind, KeyValue, NewItem, ParentRef, PluginAuth, RequestEdit,
    Scripts, TrustDecision, WorkspaceTemplate,
};
use sendrook_workspace::{
    AUTH_FORMAT_VERSION, MQTT_SOAP_FORMAT_VERSION, PLUGIN_FORMAT_VERSION, open, read_request_file,
    save, uses_plugin_auth,
};
use serde_json::{Value, json};

use super::support::*;

/// `format_version` of the manifest of the workspace at `root`.
fn format_version(root: &Path) -> u32 {
    let text = fs::read_to_string(root.join("sendrook.yaml")).unwrap();
    text.lines()
        .find_map(|l| l.strip_prefix("format_version: "))
        .unwrap_or_else(|| panic!("no format_version in\n{text}"))
        .trim()
        .parse()
        .unwrap()
}

/// Opens the workspace at `root` with `sendrook_workspace` and saves it unchanged.
fn load_save(root: &Path) {
    let mut opened = open(root).unwrap();
    save(&opened.workspace, root, &mut opened.file_index).unwrap();
}

#[tokio::test]
async fn ac21_a_plugin_auth_saves_format_11() {
    let w = workspace_w().await;
    assert_eq!(format_version(&w.root), 11);
}

#[tokio::test]
async fn ac21_b_request_file_layout_unknown_keys_and_stable_resave() {
    let w = workspace_w().await;
    let text = w.text(W::GET_ME_FILE);
    let lines: Vec<&str> = text.lines().collect();
    let at = lines
        .iter()
        .position(|l| *l == "auth:")
        .expect("auth block");
    let block: Vec<&str> = lines[at + 1..]
        .iter()
        .take_while(|l| l.starts_with(' '))
        .copied()
        .collect();
    for want in [
        "  type: plugin",
        "  plugin: auth-const",
        "  auth_type: token",
        "  fields:",
    ] {
        assert!(block.contains(&want), "{want} in {block:?}");
    }
    let key = block
        .iter()
        .position(|l| l.starts_with("    key:"))
        .unwrap();
    let user = block
        .iter()
        .position(|l| l.starts_with("    user:"))
        .unwrap();
    assert!(key < user, "fields sorted by key: {block:?}");

    let path = w.root.join(W::GET_ME_FILE);
    fs::write(&path, text.replacen("auth:\n", "auth:\n  x: 1\n", 1)).unwrap();
    load_save(&w.root);
    match read_request_file(&path).unwrap().auth {
        Auth::Plugin(p) => assert_eq!(p.extra.get("x"), Some(&json!(1))),
        other => panic!("auth {other:?}"),
    }
    let before = w.files();
    load_save(&w.root);
    assert_eq!(w.files(), before, "load → save changed bytes");

    let engine = storeless();
    let root = w.m.base.join("w2");
    must(
        engine
            .create_workspace(&root, "Two", WorkspaceTemplate::Empty)
            .await,
    );
    let (shop, _) = must(
        engine
            .create_item(ParentRef::Workspace, NewItem::Collection, "Shop", None)
            .await,
    );
    let config = must(engine.item_config(shop).await);
    must(
        engine
            .set_item_config(shop, vec![], vec![], get_me_auth(), config.revision)
            .await,
    );
    assert_eq!(format_version(&root), 11, "plugin auth on the collection");
}

#[tokio::test]
async fn ac21_c_format_constants() {
    assert_eq!(sendrook_model::CURRENT_FORMAT_VERSION, 11);
    assert_eq!(PLUGIN_FORMAT_VERSION, 11);
    assert_eq!(MQTT_SOAP_FORMAT_VERSION, 10);
    let w = workspace_w().await;
    assert!(uses_plugin_auth(&open(&w.root).unwrap().workspace));
}

#[tokio::test]
async fn ac21_d_bearer_only_keeps_its_format_and_12_is_read_only() {
    let m = M::new();
    let engine = &m.engine;
    let root = m.base.join("bearer");
    must(
        engine
            .create_workspace(&root, "Bearer", WorkspaceTemplate::Empty)
            .await,
    );
    let (shop, _) = must(
        engine
            .create_item(ParentRef::Workspace, NewItem::Collection, "Shop", None)
            .await,
    );
    let (id, _) = must(
        engine
            .create_item(ParentRef::Collection(shop), NewItem::Request, "R", None)
            .await,
    );
    let bearer = Auth::Bearer(BearerAuth {
        token: "t".into(),
        prefix: None,
        extra: Default::default(),
    });
    must(engine.edit_request(id, RequestEdit::Auth(bearer)).await);
    must(engine.save_request(id).await);
    assert_eq!(format_version(&root), AUTH_FORMAT_VERSION);

    let manifest = root.join("sendrook.yaml");
    let text = fs::read_to_string(&manifest).unwrap();
    let old = format!("format_version: {AUTH_FORMAT_VERSION}");
    fs::write(&manifest, text.replacen(&old, "format_version: 12", 1)).unwrap();
    let opened = open(&root).unwrap();
    assert!(opened.read_only);
    assert!(
        has(
            &opened.warnings,
            "workspace.format_too_new",
            &[("found", "12"), ("supported", "11")]
        ),
        "{:?}",
        opened.warnings
    );
}

#[tokio::test]
async fn ac22_a_auth_output_reaches_the_server() {
    let w = workspace_w().await;
    w.m.install("auth_const", "auth_const", &[]).await;
    w.send(w.get_me).await;
    let got = w.s.got();
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0].header("x-const"), Some("c-1"));
    assert!(
        got[0].query.split('&').any(|p| p == "sig=s-1"),
        "{}",
        got[0].query
    );
    assert_eq!(got[0].header("accept"), Some("application/json"));
}

#[tokio::test]
async fn ac22_b_plugin_headers_have_origin_auth() {
    let w = workspace_w().await;
    w.m.install("auth_const", "auth_const", &[]).await;
    let sent = w.completed(w.get_me).await;
    let h = (sent.sent.headers.iter())
        .find(|h| h.name.eq_ignore_ascii_case("x-const"))
        .expect("X-Const sent");
    assert_eq!(h.origin.kind, HeaderOriginKind::Auth);
}

#[tokio::test]
async fn ac22_c_input_carries_the_resolved_request() {
    let w = workspace_w().await;
    w.m.install("auth_const", "auth_const", &[]).await;
    let sent = w.completed(w.get_me).await;
    let input: Value = serde_json::from_str(&sent.plugin_logs("auth-const")[0]).unwrap();
    assert_eq!(input["auth_type"], "token");
    assert_eq!(input["method"], "GET");
    assert_eq!(input["url"], w.s.url("/echo"));
    assert_eq!(input["fields"], json!({"key": "***", "user": "ada"}));
    let headers = input["headers"].as_array().expect("headers");
    assert!(
        headers.contains(&json!(["Accept", "application/json"])),
        "{headers:?}"
    );
}

#[tokio::test]
async fn ac22_d_records_hold_no_credentials() {
    let w = workspace_w().await;
    w.m.install("auth_const", "auth_const", &[]).await;
    // Only sends from a tab go to history.
    let cancel = sendrook_engine::CancellationToken::new();
    must(
        w.engine()
            .send_for_tab("t1", w.get_me, w.ctx(), cancel)
            .await,
    );
    let e = entry_json(&entry(w.engine(), w.get_me, "Get me"));
    let h = history_json(&history(w.engine(), w.get_me).await[0]);
    for (what, text) in [("console", &e), ("history", &h)] {
        for secret in ["c-1", "s-1", "k-secret-1"] {
            assert!(!text.contains(secret), "{what} holds {secret}");
        }
        assert!(text.contains("***"), "{what} masks nothing");
    }
}

#[tokio::test]
async fn ac22_e_own_header_wins_and_untrusted_scripts_do_not_stop_the_plugin() {
    let w = workspace_w().await;
    w.m.install("auth_const", "auth_const", &[]).await;
    let accept = KeyValue::new("Accept", "application/json");
    let mine = vec![accept.clone(), KeyValue::new("X-Const", "mine")];
    w.edit(w.get_me, vec![RequestEdit::Headers(mine)]).await;
    let sent = w.completed(w.get_me).await;
    assert_eq!(w.s.got()[0].header("x-const"), Some("mine"));
    assert!(
        !with_code(&sent.warnings, "auth.header_overridden").is_empty(),
        "{:?}",
        sent.warnings
    );

    let scripts = Scripts {
        pre_request: "console.log('pre');".into(),
        ..Scripts::default()
    };
    w.edit(
        w.get_me,
        vec![
            RequestEdit::Headers(vec![accept]),
            RequestEdit::Scripts(scripts),
        ],
    )
    .await;
    must(w.engine().set_workspace_trust(TrustDecision::Revoke).await);
    w.send(w.get_me).await;
    let last = w.s.got().pop().unwrap();
    assert_eq!(last.header("x-const"), Some("c-1"));
}

#[tokio::test]
async fn ac23_a_not_installed_fails_before_the_network() {
    let w = workspace_w().await;
    let (code, a) = fail(w.try_send(w.get_me).await);
    assert_eq!(
        (code.as_str(), a),
        ("plugin.not_installed", args(&[("plugin", "auth-const")]))
    );
    assert!(w.s.got().is_empty());
}

#[tokio::test]
async fn ac23_b_new_or_disabled_fails_before_the_network() {
    let w = workspace_w().await;
    w.m.install_new("auth_const", "auth_const", &[]).await;
    let disabled = (
        "plugin.disabled".to_owned(),
        args(&[("plugin", "auth-const")]),
    );
    assert_eq!(fail(w.try_send(w.get_me).await), disabled);
    must(w.engine().plugin_approve("auth-const", ALL).await);
    must(w.engine().plugin_set_enabled("auth-const", false).await);
    assert_eq!(fail(w.try_send(w.get_me).await), disabled);
    assert!(w.s.got().is_empty());
}

#[tokio::test]
async fn ac23_c_auth_type_gone_after_replace() {
    let w = workspace_w().await;
    w.m.install("auth_const", "auth_const", &[]).await;
    let mut manifest = manifest_of("auth_const", &[]);
    manifest["version"] = json!("2.0.0");
    manifest["provides"]["auth"][0]["type"] = json!("token2");
    let dir = w.m.folder("token2", &manifest, "auth_const", &[]);
    must(w.engine().plugin_install(dir, true).await);
    let (code, a) = fail(w.try_send(w.get_me).await);
    assert_eq!(
        (code.as_str(), a),
        (
            "plugin.auth_type_missing",
            args(&[("plugin", "auth-const"), ("auth_type", "token")])
        )
    );
    assert!(w.s.got().is_empty());
}

#[tokio::test]
async fn ac23_d_saving_without_the_plugin_keeps_the_file() {
    let w = workspace_w().await;
    let path = w.root.join(W::GET_ME_FILE);
    let before = fs::read(&path).unwrap();
    load_save(&w.root);
    assert_eq!(fs::read(&path).unwrap(), before);
    match read_request_file(&path).unwrap().auth {
        Auth::Plugin(PluginAuth { fields, .. }) => {
            assert_eq!(fields, args(&[("user", "{{user}}"), ("key", "k-secret-1")]));
        }
        other => panic!("auth {other:?}"),
    }
}

#[tokio::test]
async fn ac23_e_store_folder_gone_at_restart_is_not_installed() {
    let mut w = workspace_w().await;
    w.m.install("auth_const", "auth_const", &[]).await;
    fs::remove_dir_all(w.m.store().join("auth-const")).unwrap();
    w.restart().await;
    let (code, a) = fail(w.try_send(w.get_me).await);
    assert_eq!(
        (code.as_str(), a),
        ("plugin.not_installed", args(&[("plugin", "auth-const")]))
    );
    assert!(w.s.got().is_empty());
}
