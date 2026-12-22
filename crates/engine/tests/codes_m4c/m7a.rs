//! Request kinds in the engine. AC-01.g `TreeNode.request_kind` on requests only;
//! AC-03.g `Engine::create_request` per kind (D56); AC-25.a codes listed + `en`/`vi`
//! keys, `sendrook_http::ws::accept_key` vector and limits; AC-28.b `tokio-tungstenite`
//! is a normal dependency of http/engine only and the normal tree has no banned crate.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use sendrook_engine::{ERROR_CODES, Engine, WARNING_CODES};
use sendrook_model::{
    Body, Extra, Id, NewItem, ParentRef, RealtimeSpec, Request, RequestKind, TreeNode,
    WorkspaceTemplate,
};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn find(nodes: &[TreeNode], id: Id) -> Option<&TreeNode> {
    nodes
        .iter()
        .find_map(|n| (n.id == id).then_some(n).or_else(|| find(&n.children, id)))
}

/// Empty workspace at `root` with collection "Users" holding folder "Auth".
async fn users_auth(engine: &Engine, root: &Path) -> (Id, Id) {
    engine
        .create_workspace(root, "ws", WorkspaceTemplate::Empty)
        .await
        .unwrap();
    let new = |parent, kind, name| engine.create_item(parent, kind, name, None);
    let (users, _) = new(ParentRef::Workspace, NewItem::Collection, "Users")
        .await
        .unwrap();
    let (auth, _) = new(ParentRef::Collection(users), NewItem::Folder, "Auth")
        .await
        .unwrap();
    (users, auth)
}

#[tokio::test]
async fn ac03_g_create_request_per_kind() {
    let dir = tempfile::tempdir().unwrap();
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    let (users, _) = users_auth(&engine, dir.path()).await;
    let create = |name, kind| engine.create_request(ParentRef::Collection(users), name, None, kind);

    let (gql, _) = create("Countries", RequestKind::Graphql).await.unwrap();
    let saved = engine.request(gql).await.unwrap().request;
    assert_eq!((saved.id, saved.kind), (gql, RequestKind::Graphql));
    assert_eq!(saved.method, "POST");
    let empty = Body::Graphql {
        query: String::new(),
        variables: String::new(),
        operation_name: None,
        extra: Extra::new(),
    };
    assert_eq!(saved.body, empty);

    for kind in [RequestKind::Websocket, RequestKind::Sse] {
        let (id, _) = create("Live", kind).await.unwrap();
        let r = engine.request(id).await.unwrap().request;
        assert_eq!((r.kind, r.method.as_str()), (kind, "GET"));
        assert_eq!(r.realtime, Some(RealtimeSpec::default()));
    }

    // `create_item` of a request is `create_request(.., RequestKind::Http)`.
    let (id, _) = create("Login", RequestKind::Http).await.unwrap();
    let http = engine.request(id).await.unwrap().request;
    assert_eq!((http.kind, &http.realtime), (RequestKind::Http, &None));
    let (old, _) = engine
        .create_item(
            ParentRef::Collection(users),
            NewItem::Request,
            "Signup",
            None,
        )
        .await
        .unwrap();
    let old = engine.request(old).await.unwrap().request;
    let same = Request {
        id: old.id,
        name: old.name.clone(),
        ..http
    };
    assert_eq!(same, old);
}

#[tokio::test]
async fn ac01_g_tree_request_kind_on_requests_only() {
    let dir = tempfile::tempdir().unwrap();
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    let (users, auth) = users_auth(&engine, dir.path()).await;
    let (plain, _) = engine
        .create_item(ParentRef::Folder(auth), NewItem::Request, "Plain", None)
        .await
        .unwrap();
    let (chat, tree) = engine
        .create_request(
            ParentRef::Collection(users),
            "Chat stream",
            None,
            RequestKind::Websocket,
        )
        .await
        .unwrap();
    let kind = |id| find(&tree.nodes, id).unwrap().request_kind;
    assert_eq!(kind(chat), Some(RequestKind::Websocket));
    assert_eq!(kind(plain), Some(RequestKind::Http));
    assert_eq!((kind(users), kind(auth)), (None, None));
}

/// Contract codes with the arguments their translation uses; `true` = error code.
const CODES: &[(&str, bool, &[&str])] = &[
    ("graphql.variables_invalid", true, &["line", "column"]),
    ("graphql.introspection_failed", true, &["status", "message"]),
    ("graphql.schema_too_large", true, &["bytes", "max"]),
    ("ws.handshake_failed", true, &["status"]),
    ("ws.accept_invalid", true, &[]),
    ("ws.subprotocol_invalid", true, &["protocol"]),
    ("ws.json_invalid", true, &["line", "column"]),
    ("ws.binary_invalid", true, &[]),
    ("ws.message_too_large", true, &["bytes", "max"]),
    ("sse.bad_response", true, &["status", "content_type"]),
    ("sse.event_too_large", true, &["bytes", "max"]),
    ("session.busy", true, &[]),
    ("session.not_open", true, &[]),
    ("session.receive_only", true, &[]),
    ("session.close_code_invalid", true, &["code"]),
    ("session.message_not_found", true, &["seq"]),
    ("send.kind_unsupported", true, &["kind"]),
    ("export.kind_unsupported", true, &["kind"]),
    ("http.cancelled", true, &[]),
    ("session.post_skipped", false, &[]),
    ("run.kind_skipped", false, &["kind"]),
    ("export.kind_skipped", false, &["kind"]),
    ("import.graphql_as_raw", false, &[]),
];

#[test]
fn ac25_a_codes_listed_with_en_and_vi_keys() {
    for lang in ["en", "vi"] {
        let ftl = fs::read_to_string(repo_root().join(format!("locales/{lang}/errors.ftl")));
        let ftl = ftl.unwrap();
        for (code, error, args) in CODES {
            let list = if *error { ERROR_CODES } else { WARNING_CODES };
            assert!(list.contains(code), "{code} not listed");
            let key = code.replace('.', "-");
            let line = ftl
                .lines()
                .find(|l| l.split_once('=').is_some_and(|(k, _)| k.trim() == key))
                .unwrap_or_else(|| panic!("{lang}/errors.ftl has no `{key}`"));
            assert!(!line.contains('—'), "{lang} {code}: {line}");
            for arg in *args {
                assert!(
                    line.contains(&format!("${arg}")),
                    "{lang} {code} lacks ${arg}"
                );
            }
        }
    }
}

#[test]
fn ac25_a_ws_accept_key_vector_and_limits() {
    use sendrook_http::ws::{MAX_FRAME_BYTES, MAX_MESSAGE_BYTES, accept_key};
    let key = accept_key("dGhlIHNhbXBsZSBub25jZQ==");
    assert_eq!(key, "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=");
    assert_eq!((MAX_MESSAGE_BYTES, MAX_FRAME_BYTES), (16 << 20, 16 << 20));
}

fn cargo_tree(args: &[&str]) -> String {
    let out = Command::new(env!("CARGO"))
        .arg("tree")
        .args(args)
        .current_dir(repo_root())
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "cargo tree {args:?}:\n{err}");
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn ac28_b_tungstenite_normal_only_in_http_and_engine() {
    let direct = |pkg| cargo_tree(&["-p", pkg, "-e", "normal", "--depth", "1"]);
    for pkg in ["sendrook-app", "sendrook-cli"] {
        assert!(!direct(pkg).contains("tungstenite"), "{pkg}");
    }
    for pkg in ["sendrook-http", "sendrook-engine"] {
        assert!(direct(pkg).contains("tokio-tungstenite"), "{pkg}");
    }
    let all = cargo_tree(&["--workspace", "-e", "normal"]);
    for banned in ["aws-lc-rs", "webpki-roots"] {
        assert!(!all.contains(banned), "{banned} in the normal tree");
    }
    // reqwest comes only with the app's updater plugin; the engine and the CLI never pull it.
    for pkg in ["sendrook-engine", "sendrook-cli"] {
        let tree = cargo_tree(&["-p", pkg, "-e", "normal"]);
        assert!(!tree.contains("reqwest"), "reqwest in {pkg}");
    }
}
