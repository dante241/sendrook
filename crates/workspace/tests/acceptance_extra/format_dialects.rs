//! `format_version` 9: `save` raises it for a `socketio` request or any request
//! with a `graphql_ws` block, never lowers it, and a newer manifest stays read-only.

use std::fs;
use std::path::Path;

use sendrook_model::{
    Body, CURRENT_FORMAT_VERSION, Extra, GraphqlWsSpec, GrpcSpec, Item, Request, RequestKind,
    SocketioSpec, Workspace,
};
use sendrook_workspace::{MANIFEST, Opened, RPC_FORMAT_VERSION, WS_DIALECTS_FORMAT_VERSION, save};

use super::common::{changed, req_item, snapshot};
use super::{demo, open_ok};

/// `format_version` as written in the manifest on disk.
fn manifest_version(dir: &Path) -> u32 {
    let text = fs::read_to_string(dir.join(MANIFEST)).unwrap();
    text.lines()
        .find_map(|l| l.strip_prefix("format_version: "))
        .unwrap_or_else(|| panic!("no format_version in manifest:\n{text}"))
        .trim()
        .parse()
        .unwrap()
}

/// Rewrites the manifest's `format_version` line by hand.
fn set_manifest_version(dir: &Path, version: u32) {
    let path = dir.join(MANIFEST);
    let text = fs::read_to_string(&path).unwrap();
    let out: Vec<String> = text
        .lines()
        .map(|l| {
            if l.starts_with("format_version: ") {
                format!("format_version: {version}")
            } else {
                l.to_owned()
            }
        })
        .collect();
    fs::write(&path, out.join("\n") + "\n").unwrap();
}

fn auth_items_mut(ws: &mut Workspace) -> &mut Vec<Item> {
    let Item::Folder(f) = &mut ws.collections[0].items[0] else {
        panic!("expected folder Auth")
    };
    &mut f.items
}

/// `Prices`: a GraphQL subscription without a `graphql_ws` block.
fn prices() -> Request {
    let mut r = Request::new_of_kind("Prices", RequestKind::Graphql);
    r.url = "{{gqlUrl}}/graphql".into();
    r.body = Body::Graphql {
        query: "subscription OnPrice { price(symbol: \"BTC\") { value at } }".into(),
        variables: String::new(),
        operation_name: Some("OnPrice".into()),
        extra: Extra::new(),
    };
    r
}

fn sio_notifications() -> Request {
    let mut r = Request::new_of_kind("SIO Notifications", RequestKind::Socketio);
    r.url = "{{sioUrl}}/admin".into();
    r.socketio = Some(SocketioSpec {
        listeners: vec!["notify".into()],
        ..SocketioSpec::default()
    });
    r
}

/// HTTP + GraphQL workspace saved and reopened; it is at format 7 on disk.
fn http_and_prices(dir: &Path) -> Opened {
    let mut o = demo(dir, vec![req_item("Login")]);
    auth_items_mut(&mut o.workspace).push(Item::Request(prices()));
    save(&o.workspace, dir, &mut o.file_index).unwrap();
    assert_eq!(manifest_version(dir), 7);
    open_ok(dir)
}

/// The first request of `Auth` (the HTTP `Login`).
fn login(o: &mut Opened) -> &mut Request {
    let Item::Request(r) = &mut auth_items_mut(&mut o.workspace)[0] else {
        unreachable!()
    };
    assert_eq!(r.kind, RequestKind::Http);
    r
}

/// Saves `o` and returns the manifest version on disk.
fn saved_version(o: &mut Opened, dir: &Path) -> u32 {
    save(&o.workspace, dir, &mut o.file_index).unwrap();
    manifest_version(dir)
}

#[test]
fn ac02_a_http_and_graphql_stay_at_7_and_grpc_stays_at_8() {
    let dir = tempfile::tempdir().unwrap();
    let mut o = http_and_prices(dir.path());
    login(&mut o).url = "http://127.0.0.1:1/changed".into();
    assert_eq!(saved_version(&mut o, dir.path()), 7);

    let mut grpc = Request::new_of_kind("Greeter.SayHello", RequestKind::Grpc);
    grpc.grpc = Some(GrpcSpec::default());
    auth_items_mut(&mut o.workspace).push(Item::Request(grpc));
    assert_eq!(saved_version(&mut o, dir.path()), 8);
    login(&mut o).url = "http://127.0.0.1:1/again".into();
    assert_eq!(saved_version(&mut o, dir.path()), 8);
}

#[test]
fn ac02_b_socketio_request_raises_to_9_and_removing_it_never_lowers() {
    let dir = tempfile::tempdir().unwrap();
    let mut o = http_and_prices(dir.path());
    auth_items_mut(&mut o.workspace).push(Item::Request(sio_notifications()));
    assert_eq!(saved_version(&mut o, dir.path()), 9);
    auth_items_mut(&mut o.workspace).pop();
    assert_eq!(saved_version(&mut o, dir.path()), 9);
}

#[test]
fn ac02_c_graphql_with_empty_graphql_ws_block_raises_to_9() {
    let dir = tempfile::tempdir().unwrap();
    let mut o = http_and_prices(dir.path());
    let Item::Request(p) = &mut auth_items_mut(&mut o.workspace)[1] else {
        unreachable!()
    };
    assert_eq!(p.kind, RequestKind::Graphql);
    p.graphql_ws = Some(GraphqlWsSpec::default());
    assert_eq!(saved_version(&mut o, dir.path()), 9);
}

#[test]
fn ac02_d_http_kind_with_leftover_socketio_block_stays_at_7() {
    let dir = tempfile::tempdir().unwrap();
    let mut o = http_and_prices(dir.path());
    let r = login(&mut o);
    r.socketio = sio_notifications().socketio;
    let id = r.id;
    assert_eq!(saved_version(&mut o, dir.path()), 7);

    let rel = o.file_index.path(id).unwrap().to_path_buf();
    let saved = sendrook_workspace::read_request_file(&dir.path().join(rel)).unwrap();
    assert_eq!(saved.kind, RequestKind::Http);
    assert_eq!(saved.socketio, sio_notifications().socketio);
}

#[test]
fn ac02_e_versions_are_9_and_newer_manifest_is_read_only() {
    assert_eq!(
        CURRENT_FORMAT_VERSION,
        sendrook_workspace::PLUGIN_FORMAT_VERSION
    );
    assert_eq!(WS_DIALECTS_FORMAT_VERSION, 9);

    let dir = tempfile::tempdir().unwrap();
    let mut o = http_and_prices(dir.path());
    auth_items_mut(&mut o.workspace).push(Item::Request(sio_notifications()));
    save(&o.workspace, dir.path(), &mut o.file_index).unwrap();
    set_manifest_version(dir.path(), CURRENT_FORMAT_VERSION + 1);
    let before = snapshot(dir.path());

    let mut opened = open_ok(dir.path());
    assert!(opened.read_only);
    assert!(
        opened
            .warnings
            .iter()
            .any(|w| w.code == "workspace.format_too_new"),
        "{:?}",
        opened.warnings
    );

    login(&mut opened).name = "Sign in".into();
    let err = save(&opened.workspace, dir.path(), &mut opened.file_index)
        .expect_err("save must fail on newer format");
    assert_eq!(err.code(), "workspace.format_too_new");
    assert_eq!(
        changed(&before, &snapshot(dir.path())),
        Vec::<String>::new()
    );
}

/// The older pins this clause moves (`CURRENT_FORMAT_VERSION == 8` in the M7A/M7B
/// model, workspace and engine tests; "newest kind = `CURRENT_FORMAT_VERSION`" in
/// `m2_model.rs` / `scripts_types.rs`) run in this task's verify (`cargo test -p
/// sendrook-model`, `--test it acceptance_extra::`); here: what they move to.
#[test]
fn ac02_f_socketio_stays_9_and_rpc_version_stays_8() {
    use RequestKind::*;
    assert_eq!(RPC_FORMAT_VERSION, 8);
    assert_eq!(Grpc.min_format_version(), Some(8));
    assert_eq!(Mcp.min_format_version(), Some(8));
    assert_eq!(
        Socketio.min_format_version(),
        Some(WS_DIALECTS_FORMAT_VERSION)
    );
    assert_eq!(
        Mqtt.min_format_version(),
        Some(sendrook_workspace::MQTT_SOAP_FORMAT_VERSION)
    );
    let kinds = [
        Http, Graphql, Websocket, Sse, Grpc, Mcp, Socketio, Mqtt, Soap,
    ];
    let newest = kinds.iter().filter_map(|k| k.min_format_version()).max();
    assert_eq!(newest, Some(sendrook_workspace::MQTT_SOAP_FORMAT_VERSION));
}

#[test]
fn ac02_g_http_kind_with_leftover_graphql_ws_block_raises_to_9() {
    let dir = tempfile::tempdir().unwrap();
    let mut o = http_and_prices(dir.path());
    login(&mut o).graphql_ws = Some(GraphqlWsSpec::default());
    assert_eq!(saved_version(&mut o, dir.path()), 9);
}
