//! The committed TypeScript bindings must equal what the Rust command surface generates.
//! Regenerate with `UPDATE_BINDINGS=1 cargo test -p sendrook-app --test bindings`.

use std::path::Path;

use specta_typescript::Typescript;

/// Model types the M6B GUI reads: AC-01.b types plus the load report types.
const M6B_TYPES: &[&str] = &[
    "Monitor",
    "SavedLoadTest",
    "LoadSpec",
    "MonitorStatus",
    "RunRecordSummary",
    "RunRecord",
    "RunQuery",
    "LoadTestOpen",
    "MonitorFailed",
    "MonitorRan",
    "LoadProgress",
    "ReportFile",
    "Schedule",
    "RunKind",
    "RunSource",
    "RunRecordOutcome",
    "LoadTestSection",
    "LoadReport",
    "LoadEvent",
    "ChartAxis",
    "LoadPlan",
];

#[test]
fn ac01_d_bindings_report_kind_has_html_and_every_m6b_type() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui/src/lib/bindings.ts");
    let ts = std::fs::read_to_string(path).unwrap();
    assert!(
        ts.contains(r#"export type ReportKind = "junit" | "json" | "html""#),
        "ReportKind lacks html"
    );
    let missing: Vec<&str> = M6B_TYPES
        .iter()
        .copied()
        .filter(|name| {
            ["", "_Serialize", "_Deserialize"]
                .iter()
                .all(|s| !ts.contains(&format!("export type {name}{s} ")))
        })
        .collect();
    assert!(missing.is_empty(), "bindings.ts lacks {missing:?}");
}

/// Model types the GraphQL and realtime (WebSocket/SSE) GUI reads.
const M7A_TYPES: &[&str] = &[
    "RequestKind",
    "RealtimeSpec",
    "SavedMessage",
    "MessageFormat",
    "GraphqlSchemaInfo",
    "SessionEvent",
    "SessionHandshake",
    "SessionMessage",
    "MessageDir",
    "MessageKind",
    "CloseBy",
    "OutgoingMessage",
    "MessageBody",
];

/// IPC commands of the GraphQL and realtime GUI with their camelCase TS arguments.
const M7A_COMMANDS: &[(&str, &str)] = &[
    ("session_open", "{ tabId, id, promptAnswers, remember }"),
    ("session_send", "{ tabId, message }"),
    ("session_close", "{ tabId }"),
    ("session_message", "{ tabId, seq }"),
    ("session_clear", "{ tabId }"),
    ("graphql_schema", "{ id, refresh }"),
    ("item_create", "{ parent, kind, name, index, requestKind }"),
];

#[test]
fn ac01_h_bindings_have_every_m7a_type_and_command() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui/src/lib/bindings.ts");
    let ts = std::fs::read_to_string(path).unwrap();
    let missing: Vec<&str> = M7A_TYPES
        .iter()
        .copied()
        .filter(|name| {
            ["", "_Serialize", "_Deserialize"]
                .iter()
                .all(|s| !ts.contains(&format!("export type {name}{s} ")))
        })
        .collect();
    assert!(missing.is_empty(), "bindings.ts lacks types {missing:?}");
    let missing: Vec<&str> = M7A_COMMANDS
        .iter()
        .filter(|(cmd, args)| !ts.contains(&format!(r#"("{cmd}", {args}, options)"#)))
        .map(|(cmd, _)| *cmd)
        .collect();
    assert!(missing.is_empty(), "bindings.ts lacks commands {missing:?}");
}

/// Model types the gRPC and MCP GUI reads.
const M7B_TYPES: &[&str] = &[
    "GrpcSpec",
    "GrpcSource",
    "McpSpec",
    "McpTransport",
    "McpCall",
    "McpCallKind",
    "GrpcServices",
    "GrpcServiceInfo",
    "GrpcMethodInfo",
    "GrpcMethodKind",
    "GrpcStatus",
    "McpServerInfo",
    "McpEra",
    "McpEntry",
    "McpCallResult",
    "RpcInfo",
];

/// IPC commands of the gRPC and MCP GUI with their camelCase TS arguments, from the
/// contract: `session_end(tab_id: String)`; `grpc_services(id: Id, refresh: bool,
/// draft: Option<Request>)`; `grpc_skeleton(id: Id, method: String, draft:
/// Option<Request>)`; `mcp_list(tab_id: String, kind: McpCallKind)`; `mcp_call(tab_id:
/// String, call: McpCall)` (TS camelCase `tabId`).
const M7B_COMMANDS: &[(&str, &str)] = &[
    ("session_end", "{ tabId }"),
    ("grpc_services", "{ id, refresh, draft }"),
    ("grpc_skeleton", "{ id, method, draft }"),
    ("mcp_list", "{ tabId, kind }"),
    ("mcp_call", "{ tabId, call }"),
];

#[test]
fn ac01_h_bindings_have_every_m7b_type_and_command() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui/src/lib/bindings.ts");
    let ts = std::fs::read_to_string(path).unwrap();
    let missing: Vec<&str> = M7B_TYPES
        .iter()
        .copied()
        .filter(|name| {
            ["", "_Serialize", "_Deserialize"]
                .iter()
                .all(|s| !ts.contains(&format!("export type {name}{s} ")))
        })
        .collect();
    assert!(missing.is_empty(), "bindings.ts lacks types {missing:?}");
    let missing: Vec<&str> = M7B_COMMANDS
        .iter()
        .filter(|(cmd, args)| !ts.contains(&format!(r#"("{cmd}", {args}, options)"#)))
        .map(|(cmd, _)| *cmd)
        .collect();
    assert!(missing.is_empty(), "bindings.ts lacks commands {missing:?}");
}

#[test]
fn generated_bindings_equal_committed_file() {
    let committed = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui/src/lib/bindings.ts");
    let builder = sendrook_app::specta_builder::<tauri::Wry>();
    if std::env::var_os("UPDATE_BINDINGS").is_some() {
        builder.export(Typescript::default(), &committed).unwrap();
    }
    let dir = tempfile::tempdir().unwrap();
    let generated = dir.path().join("bindings.ts");
    builder.export(Typescript::default(), &generated).unwrap();
    assert_eq!(
        std::fs::read_to_string(&generated).unwrap(),
        std::fs::read_to_string(&committed).unwrap(),
        "bindings.ts is stale: run UPDATE_BINDINGS=1 cargo test -p sendrook-app --test bindings"
    );
}
