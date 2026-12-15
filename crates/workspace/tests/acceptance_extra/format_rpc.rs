//! `format_version` 8: `save` raises it only for a request whose `kind` is
//! gRPC or MCP, never lowers it, and a newer manifest stays read-only.

use std::fs;
use std::path::Path;

use sendrook_model::{CURRENT_FORMAT_VERSION, GrpcSpec, Item, Request, RequestKind, Workspace};
use sendrook_workspace::{MANIFEST, Opened, RPC_FORMAT_VERSION, save};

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

fn say_hello() -> Request {
    let mut r = Request::new_of_kind("Greeter.SayHello", RequestKind::Grpc);
    r.grpc = Some(GrpcSpec {
        method: "helloworld.Greeter/SayHello".into(),
        ..Default::default()
    });
    r
}

/// HTTP + GraphQL workspace saved and reopened; it is at format 7 on disk.
fn http_and_graphql(dir: &Path) -> Opened {
    let mut o = demo(dir, vec![req_item("Login")]);
    auth_items_mut(&mut o.workspace).push(Item::Request(Request::new_of_kind(
        "Countries",
        RequestKind::Graphql,
    )));
    save(&o.workspace, dir, &mut o.file_index).unwrap();
    assert_eq!(manifest_version(dir), 7);
    open_ok(dir)
}

#[test]
fn ac02_d_rpc_format_version_stays_8_below_current() {
    assert_eq!(
        CURRENT_FORMAT_VERSION,
        sendrook_workspace::PLUGIN_FORMAT_VERSION
    );
    assert_eq!(RPC_FORMAT_VERSION, 8);
}

#[test]
fn ac02_a_http_and_graphql_only_stays_at_7_after_save() {
    let dir = tempfile::tempdir().unwrap();
    let mut o = http_and_graphql(dir.path());
    let Item::Request(r) = &mut auth_items_mut(&mut o.workspace)[0] else {
        unreachable!()
    };
    r.url = "http://127.0.0.1:1/changed".into();
    save(&o.workspace, dir.path(), &mut o.file_index).unwrap();
    assert_eq!(manifest_version(dir.path()), 7);
}

#[test]
fn ac02_b_grpc_or_mcp_request_raises_to_8_and_removing_it_never_lowers() {
    for added in [
        say_hello(),
        Request::new_of_kind("Local tools", RequestKind::Mcp),
    ] {
        let kind = added.kind;
        let dir = tempfile::tempdir().unwrap();
        let mut o = http_and_graphql(dir.path());
        auth_items_mut(&mut o.workspace).push(Item::Request(added));
        save(&o.workspace, dir.path(), &mut o.file_index).unwrap();
        assert_eq!(manifest_version(dir.path()), 8, "{kind:?}");

        auth_items_mut(&mut o.workspace).pop();
        save(&o.workspace, dir.path(), &mut o.file_index).unwrap();
        assert_eq!(manifest_version(dir.path()), 8, "{kind:?}");
    }
}

#[test]
fn ac02_c_http_kind_with_leftover_grpc_block_stays_at_7() {
    let dir = tempfile::tempdir().unwrap();
    let mut o = http_and_graphql(dir.path());
    let Item::Request(r) = &mut auth_items_mut(&mut o.workspace)[0] else {
        unreachable!()
    };
    assert_eq!(r.kind, RequestKind::Http);
    r.grpc = say_hello().grpc;
    let id = r.id;
    save(&o.workspace, dir.path(), &mut o.file_index).unwrap();
    assert_eq!(manifest_version(dir.path()), 7);

    let rel = o.file_index.path(id).unwrap().to_path_buf();
    let saved = sendrook_workspace::read_request_file(&dir.path().join(rel)).unwrap();
    assert_eq!(saved.kind, RequestKind::Http);
    assert_eq!(saved.grpc, say_hello().grpc);
}

#[test]
fn ac02_d_newer_manifest_is_read_only_and_save_refuses() {
    let dir = tempfile::tempdir().unwrap();
    let mut o = http_and_graphql(dir.path());
    auth_items_mut(&mut o.workspace).push(Item::Request(say_hello()));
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

    let Item::Request(r) = &mut auth_items_mut(&mut opened.workspace)[0] else {
        unreachable!()
    };
    r.name = "Sign in".into();
    let err = save(&opened.workspace, dir.path(), &mut opened.file_index)
        .expect_err("save must fail on newer format");
    assert_eq!(err.code(), "workspace.format_too_new");
    assert_eq!(
        changed(&before, &snapshot(dir.path())),
        Vec::<String>::new()
    );
}
