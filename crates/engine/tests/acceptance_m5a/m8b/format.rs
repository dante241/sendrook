//! AC-02.a–g: `format_version` 10 on save only when an MQTT or SOAP request exists;
//! never lowered; a newer manifest stays read-only.

use std::fs;
use std::path::{Path, PathBuf};

use sendrook_model::{
    CURRENT_FORMAT_VERSION, Item, MqttSpec, Request, RequestEdit, RequestKind, SoapSpec, Workspace,
};
use serde_json::Value;
use tempfile::TempDir;

use super::support::*;

fn manifest_version(dir: &Path) -> u64 {
    let text = fs::read_to_string(dir.join("sendrook.yaml")).unwrap();
    let v: Value = sendrook_model::from_yaml(&text).unwrap();
    v["format_version"].as_u64().unwrap()
}

fn edit_and_save(dir: &Path, edit: impl FnOnce(&mut Workspace)) {
    let mut opened = sendrook_workspace::open(dir).unwrap();
    edit(&mut opened.workspace);
    sendrook_workspace::save(&opened.workspace, dir, &mut opened.file_index).unwrap();
}

/// A workspace at `format_version` 9 holding only `items`.
fn workspace_9(items: Vec<Request>) -> (TempDir, PathBuf) {
    let (mut ws, _) = model(
        "mqtt://127.0.0.1:1",
        "ws://127.0.0.1:2/mqtt",
        "http://127.0.0.1:3",
    );
    ws.format_version = 9;
    ws.collections[0].items = items.into_iter().map(Item::Request).collect();
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("ws");
    fs::create_dir_all(&dir).unwrap();
    save_workspace(&dir, &ws);
    (tmp, dir)
}

fn sio() -> Request {
    Request::new_of_kind("SIO Notifications", RequestKind::Socketio)
}

fn push(ws: &mut Workspace, r: Request) {
    ws.collections[0].items.push(Item::Request(r));
}

#[test]
fn ac02_a_socketio_only_stays_at_9() {
    let (_tmp, dir) = workspace_9(vec![sio()]);
    edit_and_save(&dir, |ws| ws.collections[0].name.push_str(" 2"));
    assert_eq!(manifest_version(&dir), 9);
}

#[test]
fn ac02_b_mqtt_or_soap_raises_to_10() {
    let (_tmp, dir) = workspace_9(vec![sio()]);
    edit_and_save(&dir, |ws| push(ws, sensors()));
    assert_eq!(manifest_version(&dir), 10);

    let (_tmp, dir) = workspace_9(vec![sio()]);
    edit_and_save(&dir, |ws| push(ws, currency()));
    assert_eq!(manifest_version(&dir), 10);
}

#[test]
fn ac02_c_removing_the_request_never_lowers() {
    let (_tmp, dir) = workspace_9(vec![sio()]);
    let r = sensors();
    let id = r.id;
    edit_and_save(&dir, |ws| push(ws, r));
    assert_eq!(manifest_version(&dir), 10);
    edit_and_save(&dir, |ws| {
        ws.collections[0]
            .items
            .retain(|i| !matches!(i, Item::Request(r) if r.id == id));
    });
    assert_eq!(manifest_version(&dir), 10);
}

#[test]
fn ac02_d_constants() {
    assert_eq!(sendrook_workspace::MQTT_SOAP_FORMAT_VERSION, 10);
    assert_eq!(
        CURRENT_FORMAT_VERSION,
        sendrook_workspace::PLUGIN_FORMAT_VERSION
    );
    assert_eq!(sendrook_workspace::WS_DIALECTS_FORMAT_VERSION, 9);
}

fn snapshot(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut out = vec![];
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                stack.push(p);
            } else {
                out.push((p.display().to_string(), fs::read(&p).unwrap()));
            }
        }
    }
    out.sort();
    out
}

#[tokio::test(flavor = "multi_thread")]
async fn ac02_e_newer_manifest_read_only() {
    let fx = fx().await;
    let manifest = fx.root.join("sendrook.yaml");
    let text: String = fs::read_to_string(&manifest)
        .unwrap()
        .lines()
        .map(|l| {
            if l.starts_with("format_version:") {
                format!("format_version: {}\n", CURRENT_FORMAT_VERSION + 1)
            } else {
                format!("{l}\n")
            }
        })
        .collect();
    fs::write(&manifest, &text).unwrap();
    let before = snapshot(&fx.root);

    let engine = sendrook_engine::Engine::with_shared(fx.shared.clone());
    let snap = engine.open_workspace(&fx.root).await.unwrap();
    assert!(snap.tree.read_only);
    assert!(
        codes(&snap.warnings).contains(&"workspace.format_too_new".to_string()),
        "{:?}",
        snap.warnings
    );
    let _ = engine
        .edit_request(fx.ids.sensors, RequestEdit::Name("Renamed".into()))
        .await;
    let (code, _) = err_of(engine.save_request(fx.ids.sensors).await);
    assert_eq!(code, "workspace.read_only");
    assert_eq!(snapshot(&fx.root), before);
}

#[test]
fn ac02_f_http_kind_with_mqtt_or_soap_block_does_not_raise() {
    let mut mqtt_block = Request::new_of_kind("Ping", RequestKind::Http);
    mqtt_block.mqtt = Some(MqttSpec {
        client_id: "c".into(),
        ..MqttSpec::default()
    });
    let mut soap_block = Request::new_of_kind("Pong", RequestKind::Http);
    soap_block.soap = Some(SoapSpec {
        service: "S".into(),
        ..SoapSpec::default()
    });
    let mut changed = sensors();
    changed.apply(RequestEdit::Kind(RequestKind::Http));
    assert!(changed.mqtt.is_some());
    let (_tmp, dir) = workspace_9(vec![sio()]);
    edit_and_save(&dir, |ws| {
        push(ws, mqtt_block);
        push(ws, soap_block);
        push(ws, changed);
    });
    assert_eq!(manifest_version(&dir), 9);
}

#[test]
fn ac02_g_newest_kinds_carry_the_current_version() {
    assert_eq!(RequestKind::Socketio.min_format_version(), Some(9));
    let newest = [
        RequestKind::Http,
        RequestKind::Graphql,
        RequestKind::Websocket,
        RequestKind::Sse,
        RequestKind::Grpc,
        RequestKind::Mcp,
        RequestKind::Socketio,
        RequestKind::Mqtt,
        RequestKind::Soap,
    ]
    .into_iter()
    .filter_map(|k| k.min_format_version())
    .max();
    assert_eq!(newest, Some(sendrook_workspace::MQTT_SOAP_FORMAT_VERSION));
}
