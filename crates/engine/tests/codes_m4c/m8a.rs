//! GraphQL subscription and Socket.IO codes: registered with their arguments in
//! `en`/`vi` `errors.ftl` (AC-22.b); `Engine::send` refuses a `socketio` request;
//! a workspace newer than `CURRENT_FORMAT_VERSION` is read-only in the engine (AC-02.e).
//!
//! `Prepared.{graphql_ws, socketio}` is `pub(crate)` (contract: "`Prepared` thêm
//! `pub(crate) graphql_ws` … `pub(crate) socketio`") and D27 assigns its check to
//! the session task: "T5 chỉ đọc, kiểm JSON object sau `prepare`". It has no
//! public observer before `open_session` dials a dialect, so it is not asserted here.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use sendrook_engine::{CancellationToken, ERROR_CODES, Engine, EngineError, WARNING_CODES};
use sendrook_model::{
    CURRENT_FORMAT_VERSION, NewItem, ParentRef, RequestEdit, RequestKind, SendContext,
    SocketioSpec, WorkspaceTemplate,
};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Contract codes with the arguments their translation uses; `true` = error code.
const CODES: &[(&str, bool, &[&str])] = &[
    ("graphql.operation_not_found", true, &["name"]),
    ("graphql.init_payload_invalid", true, &["line", "column"]),
    ("graphql.ack_timeout", true, &["ms"]),
    ("graphql.subscription_rejected", true, &["code", "reason"]),
    ("graphql.subscription_error", true, &["message"]),
    ("sio.handshake_failed", true, &["status"]),
    ("sio.open_invalid", true, &[]),
    ("sio.connect_error", true, &["message"]),
    ("sio.connect_timeout", true, &["ms"]),
    ("sio.ping_timeout", true, &["ms"]),
    ("sio.packet_invalid", true, &["preview"]),
    ("sio.emit_invalid", true, &["reason"]),
    ("sio.payload_too_large", true, &["bytes", "max"]),
    ("sio.auth_invalid", true, &["line", "column"]),
    ("session.cmd_unsupported", true, &["cmd"]),
    ("sio.ack_timeout", false, &["id"]),
    ("import.value_coerced", false, &["location"]),
];

/// The full text of message `key` in `ftl`, including its indented lines.
fn message<'a>(ftl: &'a str, key: &str) -> Option<Vec<&'a str>> {
    let mut lines = ftl.lines().skip_while(|l| {
        l.starts_with(' ') || l.split_once('=').is_none_or(|(k, _)| k.trim() != key)
    });
    let first = lines.next()?;
    let rest = lines.take_while(|l| l.starts_with(' '));
    Some([first].into_iter().chain(rest).collect())
}

#[test]
fn ac22_b_new_codes_listed_with_args_in_en_and_vi() {
    for lang in ["en", "vi"] {
        let path = repo_root().join(format!("locales/{lang}/errors.ftl"));
        let ftl = fs::read_to_string(path).unwrap();
        for (code, error, args) in CODES {
            let list = if *error { ERROR_CODES } else { WARNING_CODES };
            assert!(list.contains(code), "{code} not listed");
            let key = code.replace('.', "-");
            let text = message(&ftl, &key).unwrap_or_else(|| panic!("{lang} has no `{key}`"));
            let text = text.join("\n");
            for arg in *args {
                assert!(
                    text.contains(&format!("${arg}")),
                    "{lang} {code} lacks ${arg}"
                );
            }
        }
    }
}

fn code_and_kind(r: Result<impl std::fmt::Debug, EngineError>) -> (String, Option<String>) {
    let e = r.expect_err("send must refuse");
    (e.code().to_owned(), e.args().get("kind").cloned())
}

#[tokio::test]
async fn ac16_a_engine_send_refuses_socketio() {
    let dir = tempfile::tempdir().unwrap();
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    let root = dir.path().join("ws");
    engine
        .create_workspace(&root, "ws", WorkspaceTemplate::Empty)
        .await
        .unwrap();
    let (rt, _) = engine
        .create_item(ParentRef::Workspace, NewItem::Collection, "Realtime", None)
        .await
        .unwrap();
    let (sio, _) = engine
        .create_request(
            ParentRef::Collection(rt),
            "SIO Notifications",
            None,
            RequestKind::Socketio,
        )
        .await
        .unwrap();
    let url = RequestEdit::Url("http://127.0.0.1:1/admin".into());
    engine.edit_request(sio, url).await.unwrap();
    let spec = SocketioSpec {
        listeners: vec!["notify".into()],
        ..SocketioSpec::default()
    };
    let edit = RequestEdit::Socketio(Some(spec));
    engine.edit_request(sio, edit).await.unwrap();

    let want = (
        "send.kind_unsupported".to_owned(),
        Some("socketio".to_owned()),
    );
    let ctx = SendContext::default();
    let sent = engine
        .execute(sio, ctx.clone(), CancellationToken::new())
        .await;
    assert_eq!(code_and_kind(sent), want);
    let tab = engine.send_for_tab("t", sio, ctx, CancellationToken::new());
    assert_eq!(code_and_kind(tab.await), want);
}

/// Every file under `dir` (path → bytes), skipping the local `.sendrook/` dir.
fn snapshot(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            if p.file_name().is_some_and(|n| n == ".sendrook") {
                continue;
            }
            if p.is_dir() {
                stack.push(p);
            } else {
                let bytes = fs::read(&p).unwrap();
                out.insert(p, bytes);
            }
        }
    }
    out
}

#[tokio::test(flavor = "multi_thread")]
async fn ac02_e_newer_manifest_read_only_and_engine_save_refused() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("ws");
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    engine
        .create_workspace(&root, "ws", WorkspaceTemplate::Empty)
        .await
        .unwrap();
    let (rt, _) = engine
        .create_item(ParentRef::Workspace, NewItem::Collection, "Realtime", None)
        .await
        .unwrap();
    let parent = ParentRef::Collection(rt);
    let (sio, _) = engine
        .create_request(parent, "SIO Notifications", None, RequestKind::Socketio)
        .await
        .unwrap();
    let url = RequestEdit::Url("http://127.0.0.1:1/admin".into());
    engine.edit_request(sio, url).await.unwrap();
    engine.save_request(sio).await.unwrap();
    drop(engine);

    let manifest = root.join("sendrook.yaml");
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
    let before = snapshot(&root);

    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    let snap = engine.open_workspace(&root).await.unwrap();
    assert!(snap.tree.read_only);
    let codes: Vec<&str> = snap.warnings.iter().map(|w| w.code.as_str()).collect();
    assert!(codes.contains(&"workspace.format_too_new"), "{codes:?}");
    let _ = engine
        .edit_request(sio, RequestEdit::Name("Renamed".into()))
        .await;
    let err = engine
        .save_request(sio)
        .await
        .expect_err("save must refuse");
    assert_eq!(err.code(), "workspace.read_only");
    assert_eq!(snapshot(&root), before);
}
