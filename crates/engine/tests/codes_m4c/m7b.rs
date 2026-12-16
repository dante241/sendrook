//! gRPC and MCP in the engine: contract codes listed with `en`/`vi` keys; AC-07.k
//! `Engine::send` refuses grpc/mcp before any network or process; AC-25.b layering
//! of the two new crates; AC-25.e the dependency lines of the contract and `cargo deny`.

use std::collections::BTreeSet;
use std::fs;
use std::io::ErrorKind;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;

use sendrook_engine::{CancellationToken, ERROR_CODES, Engine, EngineError, WARNING_CODES};
use sendrook_model::{
    Extra, GrpcSpec, McpSpec, NewItem, ParentRef, RequestEdit, RequestKind, SendContext,
    WorkspaceTemplate,
};
use serde_json::{Value, json};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Contract codes with the arguments their translation uses; `true` = error code.
const CODES: &[(&str, bool, &[&str])] = &[
    ("grpc.h2_required", true, &[]),
    ("grpc.reflection_unavailable", true, &["status"]),
    ("grpc.proto_not_found", true, &["file"]),
    (
        "grpc.proto_invalid",
        true,
        &["file", "line", "column", "message"],
    ),
    ("grpc.method_not_found", true, &["method"]),
    ("grpc.message_invalid", true, &["line", "column", "message"]),
    ("grpc.metadata_invalid", true, &["name"]),
    ("grpc.message_too_large", true, &["bytes", "max"]),
    ("grpc.compression_unsupported", true, &["encoding"]),
    ("mcp.spawn_failed", true, &["program", "reason"]),
    ("mcp.server_exited", true, &["code", "stderr"]),
    ("mcp.http_status", true, &["status"]),
    ("mcp.rpc_error", true, &["code", "message"]),
    ("mcp.arguments_invalid", true, &["line", "column"]),
    ("mcp.timeout", true, &["method"]),
    ("mcp.version_unsupported", true, &["version"]),
    ("mcp.call_missing", true, &[]),
    ("grpc.header_reserved", false, &["name"]),
    ("grpc.auth_unsupported", false, &["type"]),
    ("mcp.input_required", false, &[]),
    ("mcp.list_truncated", false, &["kind"]),
    ("import.grpc_proto_not_imported", false, &[]),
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
fn contract_codes_listed_with_en_and_vi_keys() {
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
        let trust = message(&ftl, "workspace-trust_required")
            .unwrap()
            .join("\n");
        assert!(trust.contains("$commands"), "{lang}: {trust}");
    }
}

fn code_and_kind(r: Result<impl std::fmt::Debug, EngineError>) -> (String, Option<String>) {
    let e = r.expect_err("send must refuse");
    (e.code().to_owned(), e.args().get("kind").cloned())
}

#[tokio::test]
async fn ac07_k_send_refuses_grpc_and_mcp_without_connecting_or_spawning() {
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
    let (rpc, _) = engine
        .create_item(ParentRef::Workspace, NewItem::Collection, "rpc", None)
        .await
        .unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    let marker = dir.path().join("spawned");

    let create = |name, kind| engine.create_request(ParentRef::Collection(rpc), name, None, kind);
    let (greeter, _) = create("Greeter.SayHello", RequestKind::Grpc).await.unwrap();
    let url = RequestEdit::Url(format!("grpc://127.0.0.1:{port}"));
    engine.edit_request(greeter, url).await.unwrap();
    let spec = GrpcSpec {
        method: "helloworld.Greeter/SayHello".into(),
        message: "{\"name\": \"Sendrook\"}".into(),
        ..GrpcSpec::default()
    };
    let edit = RequestEdit::Grpc(Some(spec));
    engine.edit_request(greeter, edit).await.unwrap();

    let (tools, _) = create("Local tools", RequestKind::Mcp).await.unwrap();
    let command = format!("touch {}", marker.display());
    let transport = json!({"type": "stdio", "command": command});
    let spec = McpSpec {
        transport: serde_json::from_value(transport).unwrap(),
        call: None,
        extra: Extra::new(),
    };
    engine
        .edit_request(tools, RequestEdit::Mcp(Some(spec)))
        .await
        .unwrap();

    for (id, kind) in [(greeter, "grpc"), (tools, "mcp")] {
        let want = ("send.kind_unsupported".to_owned(), Some(kind.to_owned()));
        let ctx = SendContext::default();
        let sent = engine
            .execute(id, ctx.clone(), CancellationToken::new())
            .await;
        assert_eq!(code_and_kind(sent), want);
        let tab = engine.send_for_tab("t", id, ctx, CancellationToken::new());
        assert_eq!(code_and_kind(tab.await), want);
    }
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    let accepted = listener.accept().map(|_| ()).map_err(|e| e.kind());
    assert_eq!(
        accepted,
        Err(ErrorKind::WouldBlock),
        "gRPC server got a connection"
    );
    assert!(!marker.exists(), "a process was spawned");
}

/// `cargo metadata --no-deps` of the workspace.
fn metadata() -> Value {
    let out = Command::new(env!("CARGO"))
        .args(["metadata", "--format-version", "1", "--no-deps"])
        .current_dir(repo_root())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

fn package<'a>(meta: &'a Value, name: &str) -> &'a Value {
    let packages = meta["packages"].as_array().unwrap();
    let found = packages.iter().find(|p| p["name"] == name);
    found.unwrap_or_else(|| panic!("{name} missing from the workspace"))
}

/// Normal (non-dev, non-build) dependency `dep` of `pkg`.
fn normal_dep<'a>(pkg: &'a Value, dep: &str) -> &'a Value {
    let deps = pkg["dependencies"].as_array().unwrap();
    let found = deps
        .iter()
        .find(|d| d["name"] == dep && d["kind"].is_null());
    found.unwrap_or_else(|| panic!("{} has no normal dependency {dep}", pkg["name"]))
}

fn strings(v: &Value) -> BTreeSet<&str> {
    v.as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect()
}

#[test]
fn ac25_b_rpc_crates_depend_on_model_and_http_only() {
    let meta = metadata();
    let internal = |name| -> BTreeSet<String> {
        let deps = package(&meta, name)["dependencies"].as_array().unwrap();
        (deps.iter())
            .filter(|d| d["kind"] != "dev")
            .filter_map(|d| d["name"].as_str())
            .filter(|n| n.starts_with("sendrook-"))
            .map(str::to_owned)
            .collect()
    };
    let want: BTreeSet<String> = ["sendrook-model", "sendrook-http"].map(String::from).into();
    for name in ["sendrook-grpc", "sendrook-mcp"] {
        assert_eq!(internal(name), want, "{name}");
    }
    let engine = internal("sendrook-engine");
    for name in ["sendrook-grpc", "sendrook-mcp"] {
        assert!(engine.contains(name), "engine lacks {name}");
    }
}

#[test]
fn ac25_e_contract_dependency_lines_and_cargo_deny() {
    let meta = metadata();
    let (grpc, mcp) = (
        package(&meta, "sendrook-grpc"),
        package(&meta, "sendrook-mcp"),
    );
    let engine = package(&meta, "sendrook-engine");
    for (pkg, name) in [(grpc, "sendrook-grpc"), (mcp, "sendrook-mcp")] {
        assert_eq!(pkg["version"], "0.1.0");
        let dep = normal_dep(engine, name);
        assert_eq!(
            (&dep["req"], dep["path"].is_string()),
            (&json!("^0.1.0"), true)
        );
    }
    // (dependency, version req, default features, required features)
    let lines: &[(&str, &str, bool, &[&str])] = &[
        ("tonic", "^0.14", false, &["codegen"]),
        ("tonic-reflection", "^0.14", false, &[]),
        ("prost-reflect", "^0.16", true, &["serde"]),
        ("protox", "^0.10", false, &[]),
        ("tower", "^0.5", false, &[]),
    ];
    for (name, req, default, features) in lines {
        let dep = normal_dep(grpc, name);
        assert_eq!(dep["req"], json!(req), "{name}");
        assert_eq!(dep["uses_default_features"], json!(default), "{name}");
        let have = strings(&dep["features"]);
        assert!(
            features.iter().all(|f| have.contains(f)),
            "{name}: {have:?}"
        );
    }
    let fixture = strings(&grpc["features"]["fixture"]);
    for f in ["dep:rcgen", "dep:tokio-rustls", "hyper/server"] {
        assert!(fixture.contains(f), "grpc fixture lacks {f}: {fixture:?}");
    }
    assert_eq!(mcp["features"]["fixture"], json!([]));
    let tokio = strings(&normal_dep(mcp, "tokio")["features"]);
    assert!(
        tokio.contains("process") && tokio.contains("io-util"),
        "{tokio:?}"
    );
    let tokio = strings(&normal_dep(engine, "tokio")["features"]);
    assert!(tokio.contains("process"), "engine tokio: {tokio:?}");

    let deny = Command::new(env!("CARGO"))
        .args(["deny", "check", "licenses", "bans", "sources"])
        .current_dir(repo_root())
        .output()
        .expect("cargo-deny is installed (cargo install cargo-deny)");
    let err = String::from_utf8_lossy(&deny.stderr);
    assert!(deny.status.success(), "cargo deny check failed:\n{err}");
}
