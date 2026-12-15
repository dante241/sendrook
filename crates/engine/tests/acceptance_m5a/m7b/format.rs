//! AC-02: `format_version` 8 on save only when a gRPC / MCP request exists.

use std::fs;
use std::path::Path;

use sendrook_model::{
    Body, CURRENT_FORMAT_VERSION, Extra, GrpcSpec, Item, Request, RequestEdit, RequestKind,
    Workspace,
};
use serde_json::Value;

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

/// A workspace at `format_version` 7 with one HTTP and one GraphQL request.
fn http_and_graphql() -> (tempfile::TempDir, std::path::PathBuf) {
    let (mut ws, _) = rpc_model("127.0.0.1:1", "http://127.0.0.1:2");
    ws.format_version = 7;
    let http = request("Ping", RequestKind::Http, "GET", "https://api.test/ping");
    let mut gql = request(
        "Q",
        RequestKind::Graphql,
        "POST",
        "https://api.test/graphql",
    );
    gql.body = Body::Graphql {
        query: "{ a }".into(),
        variables: String::new(),
        operation_name: None,
        extra: Extra::new(),
    };
    ws.collections[0].items = vec![Item::Request(http), Item::Request(gql)];
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("ws");
    fs::create_dir_all(&dir).unwrap();
    save_workspace(&dir, &ws);
    (tmp, dir)
}

fn push(ws: &mut Workspace, r: Request) {
    ws.collections[0].items.push(Item::Request(r));
}

#[test]
fn ac02_a_http_and_graphql_stay_at_7() {
    let (_tmp, dir) = http_and_graphql();
    edit_and_save(&dir, |ws| ws.collections[0].name.push_str(" 2"));
    assert_eq!(manifest_version(&dir), 7);
}

#[test]
fn ac02_b_grpc_or_mcp_raises_to_8_and_never_lowers() {
    let (model, ids) = rpc_model("127.0.0.1:1", "http://127.0.0.1:2");
    for id in [ids.say_hello, ids.local_tools] {
        let (_tmp, dir) = http_and_graphql();
        let r = req_mut(&mut model.clone(), id).clone();
        edit_and_save(&dir, |ws| push(ws, r));
        assert_eq!(manifest_version(&dir), 8);
        edit_and_save(&dir, |ws| {
            ws.collections[0]
                .items
                .retain(|i| !matches!(i, Item::Request(r) if r.id == id));
        });
        assert_eq!(manifest_version(&dir), 8);
    }
    assert_eq!(sendrook_workspace::RPC_FORMAT_VERSION, 8);
}

#[test]
fn ac02_c_http_kind_with_grpc_block_stays_at_7() {
    let (_tmp, dir) = http_and_graphql();
    let mut r = grpc_request("Was gRPC", "helloworld.Greeter/SayHello", "");
    r.apply(RequestEdit::Kind(RequestKind::Http));
    assert_eq!(r.kind, RequestKind::Http);
    assert!(r.grpc.is_some());
    edit_and_save(&dir, |ws| push(ws, r));
    assert_eq!(manifest_version(&dir), 7);
    let mut only_block = request("Raw", RequestKind::Http, "GET", "http://h/");
    only_block.grpc = Some(GrpcSpec::default());
    edit_and_save(&dir, |ws| push(ws, only_block));
    assert_eq!(manifest_version(&dir), 7);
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
async fn ac02_d_newer_manifest_read_only_and_save_refused() {
    assert_eq!(sendrook_workspace::MQTT_SOAP_FORMAT_VERSION, 10);
    assert_eq!(
        CURRENT_FORMAT_VERSION,
        sendrook_workspace::PLUGIN_FORMAT_VERSION
    );
    let fx = rpc().await;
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
        .edit_request(fx.ids.say_hello, RequestEdit::Name("Renamed".into()))
        .await;
    // AC-02.d (amended): the open warning names the format; writes refuse with
    // `workspace.read_only`, the shipped rule for every read-only workspace (M1 AC-16.e).
    let (code, _) = err_of(engine.save_request(fx.ids.say_hello).await);
    assert_eq!(code, "workspace.read_only");
    assert_eq!(snapshot(&fx.root), before);
}
