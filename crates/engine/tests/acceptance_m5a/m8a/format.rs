//! AC-02.a–e, g: `format_version` 9 on save only when a Socket.IO request or a
//! `graphql_ws` block exists; never lowered; a newer manifest stays read-only.

use std::fs;
use std::path::{Path, PathBuf};

use sendrook_model::{
    Body, CURRENT_FORMAT_VERSION, GraphqlWsSpec, Item, Request, RequestEdit, RequestKind,
    SocketioSpec, Workspace,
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

/// A workspace at `format_version` `version` holding only `items`.
fn workspace_of(version: u32, items: Vec<Request>) -> (TempDir, PathBuf) {
    let (mut ws, _) = dialects_model("http://127.0.0.1:1", "http://127.0.0.1:2");
    ws.format_version = version;
    ws.collections[0].items = items.into_iter().map(Item::Request).collect();
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("ws");
    fs::create_dir_all(&dir).unwrap();
    save_workspace(&dir, &ws);
    (tmp, dir)
}

fn ping() -> Request {
    request("Ping", RequestKind::Http, "GET", "https://api.test/ping")
}

/// `Prices` without its `graphql_ws` block.
fn plain_prices() -> Request {
    let mut r = prices();
    r.graphql_ws = None;
    r
}

fn push(ws: &mut Workspace, r: Request) {
    ws.collections[0].items.push(Item::Request(r));
}

#[test]
fn ac02_a_http_and_graphql_stay_at_7_grpc_stays_at_8() {
    let (_tmp, dir) = workspace_of(7, vec![ping(), plain_prices()]);
    edit_and_save(&dir, |ws| ws.collections[0].name.push_str(" 2"));
    assert_eq!(manifest_version(&dir), 7);

    let grpc = Request::new_of_kind("G", RequestKind::Grpc);
    let (_tmp, dir) = workspace_of(8, vec![ping(), grpc]);
    edit_and_save(&dir, |ws| ws.collections[0].name.push_str(" 2"));
    assert_eq!(manifest_version(&dir), 8);
}

#[test]
fn ac02_b_socketio_raises_to_9_and_never_lowers() {
    let (_tmp, dir) = workspace_of(7, vec![ping(), plain_prices()]);
    let sio = sio_notifications();
    let id = sio.id;
    edit_and_save(&dir, |ws| push(ws, sio));
    assert_eq!(manifest_version(&dir), 9);
    edit_and_save(&dir, |ws| {
        ws.collections[0]
            .items
            .retain(|i| !matches!(i, Item::Request(r) if r.id == id));
    });
    assert_eq!(manifest_version(&dir), 9);
}

#[test]
fn ac02_c_empty_graphql_ws_block_raises_to_9() {
    let (_tmp, dir) = workspace_of(7, vec![ping()]);
    let mut r = plain_prices();
    r.graphql_ws = Some(GraphqlWsSpec::default());
    edit_and_save(&dir, |ws| push(ws, r));
    assert_eq!(manifest_version(&dir), 9);
}

#[test]
fn ac02_d_http_kind_with_socketio_block_stays_at_7() {
    let (_tmp, dir) = workspace_of(7, vec![ping(), plain_prices()]);
    let mut r = sio_notifications();
    r.apply(RequestEdit::Kind(RequestKind::Http));
    assert_eq!(r.kind, RequestKind::Http);
    assert!(r.socketio.is_some());
    edit_and_save(&dir, |ws| push(ws, r));
    assert_eq!(manifest_version(&dir), 7);
    let mut only_block = ping();
    only_block.socketio = Some(SocketioSpec::default());
    edit_and_save(&dir, |ws| push(ws, only_block));
    assert_eq!(manifest_version(&dir), 7);
}

#[test]
fn ac02_g_http_kind_with_graphql_ws_block_raises_to_9() {
    let (_tmp, dir) = workspace_of(7, vec![ping()]);
    let mut r = prices();
    r.apply(RequestEdit::Kind(RequestKind::Http));
    assert_eq!(r.kind, RequestKind::Http);
    assert!(r.graphql_ws.is_some());
    r.body = Body::None;
    edit_and_save(&dir, |ws| push(ws, r));
    assert_eq!(manifest_version(&dir), 9);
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
async fn ac02_e_constants_and_newer_manifest_read_only() {
    assert_eq!(sendrook_workspace::MQTT_SOAP_FORMAT_VERSION, 10);
    assert_eq!(
        CURRENT_FORMAT_VERSION,
        sendrook_workspace::PLUGIN_FORMAT_VERSION
    );
    assert_eq!(sendrook_workspace::WS_DIALECTS_FORMAT_VERSION, 9);
    let fx = dialects().await;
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
        .edit_request(fx.ids.sio, RequestEdit::Name("Renamed".into()))
        .await;
    let (code, _) = err_of(engine.save_request(fx.ids.sio).await);
    assert_eq!(code, "workspace.read_only");

    let mut opened = sendrook_workspace::open(&fx.root).unwrap();
    assert!(opened.read_only);
    let err = sendrook_workspace::save(&opened.workspace, &fx.root, &mut opened.file_index)
        .expect_err("save of a newer workspace");
    assert_eq!(err.code(), "workspace.format_too_new");
    assert_eq!(snapshot(&fx.root), before);
}
