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

/// Model types of GraphQL subscriptions and Socket.IO sessions (AC-01.h).
const M8A_TYPES: &[&str] = &[
    "GraphqlWsSpec",
    "GraphqlWsProtocol",
    "SocketioSpec",
    "SavedEmit",
    "SioEmit",
];

/// IPC commands of Socket.IO sessions with their camelCase TS arguments, from the
/// contract: `session_emit(tab_id: String, emit: SioEmit)` (TS `{ tabId, emit }`).
const M8A_COMMANDS: &[(&str, &str)] = &[("session_emit", "{ tabId, emit }")];

#[test]
fn ac01_h_bindings_have_every_m8a_type_and_command() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui/src/lib/bindings.ts");
    let ts = std::fs::read_to_string(path).unwrap();
    let missing: Vec<&str> = M8A_TYPES
        .iter()
        .copied()
        .filter(|name| {
            ["", "_Serialize", "_Deserialize"]
                .iter()
                .all(|s| !ts.contains(&format!("export type {name}{s} ")))
        })
        .collect();
    assert!(missing.is_empty(), "bindings.ts lacks types {missing:?}");
    let missing: Vec<&str> = M8A_COMMANDS
        .iter()
        .filter(|(cmd, args)| !ts.contains(&format!(r#"("{cmd}", {args}, options)"#)))
        .map(|(cmd, _)| *cmd)
        .collect();
    assert!(missing.is_empty(), "bindings.ts lacks commands {missing:?}");
}

fn app_file(rel: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(rel);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// AC-19.d: `capabilities/default.json` gains `allow-session-emit` and nothing else (167
/// entries before), backed by the generated `permissions/autogenerated/session_emit.toml`
/// and `"session_emit"` in `COMMANDS` of `build.rs`; the IPC contract tests list
/// `session_emit` with TS arguments `{ tabId, emit }` (`contract.rs`) and in
/// `LATER_COMMANDS` (`acceptance_m2/contract.rs`, whose exact default.json set then holds).
#[test]
fn ac19_d_session_emit_is_allowed_by_the_default_capability_and_pinned() {
    let cap: serde_json::Value =
        serde_json::from_str(&app_file("capabilities/default.json")).unwrap();
    let perms: Vec<&str> = cap["permissions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p.as_str().unwrap())
        .collect();
    assert!(
        perms.contains(&"allow-session-emit"),
        "default.json lacks allow-session-emit"
    );
    assert_eq!(
        perms.len(),
        168,
        "default.json must add exactly one permission"
    );
    let toml = app_file("permissions/autogenerated/session_emit.toml");
    assert!(
        toml.contains(r#"identifier = "allow-session-emit""#),
        "{toml}"
    );
    assert!(
        toml.contains(r#"commands.allow = ["session_emit"]"#),
        "{toml}"
    );
    assert!(
        app_file("build.rs").contains(r#""session_emit","#),
        "build.rs COMMANDS"
    );
    assert!(
        app_file("tests/contract.rs").contains(r#"("session_emit", "null", "{ tabId, emit }")"#),
        "contract.rs does not pin session_emit {{ tabId, emit }}"
    );
    let m2 = app_file("tests/acceptance_m2/contract.rs");
    let later = &m2[m2.find("const LATER_COMMANDS").expect("LATER_COMMANDS")..];
    let later = &later[..later.find("];").unwrap()];
    assert!(
        later.contains(r#""session_emit","#),
        "LATER_COMMANDS lacks session_emit"
    );
}

/// Top-level `key = value` messages of a `.ftl` file (value as written, trimmed).
fn ftl(rel: &str) -> Vec<(String, String)> {
    app_file(rel)
        .lines()
        .filter(|l| !l.starts_with([' ', '#', '.', '[', '*', '}']))
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .collect()
}

/// The `en` strings of the UI › Fluent contract, per file.
const FLUENT_EN: &[(&str, &[(&str, &str)])] = &[
    (
        "protocols.ftl",
        &[
            ("request-kind-socketio", "Socket.IO"),
            (
                "graphql-subscription-hint",
                "Subscriptions run over WebSocket (graphql-ws)",
            ),
            ("graphql-subscribe", "Subscribe"),
            ("graphql-stop", "Stop"),
            ("graphql-ws-group", "Subscription"),
            ("graphql-ws-url", "WebSocket URL"),
            (
                "graphql-ws-url-placeholder",
                "Same as the request URL (ws or wss)",
            ),
            ("graphql-ws-protocol", "Protocol"),
            ("graphql-ws-protocol-auto", "Auto"),
            ("graphql-ws-protocol-transport-ws", "graphql-transport-ws"),
            ("graphql-ws-protocol-legacy", "graphql-ws (legacy)"),
            (
                "graphql-ws-protocol-hint",
                "graphql-ws is the legacy subscriptions-transport-ws protocol; graphql-transport-ws is the protocol of the graphql-ws library",
            ),
            ("graphql-ws-init", "Init payload"),
            ("sio-path", "Path"),
            ("sio-namespace", "Namespace"),
            ("sio-sid", "Session ID"),
            ("sio-auth", "Auth payload"),
            ("sio-event", "Event"),
            ("sio-event-placeholder", "Event name"),
            ("sio-args", "Arguments (JSON array)"),
            ("sio-ack", "Ack"),
            ("sio-listeners", "Listeners"),
            ("sio-listener-add", "Add listener"),
            ("realtime-log-ack", "ack { $id }"),
            ("realtime-log-sio-open", "{ $namespace } · sid { $sid }"),
        ],
    ),
    (
        "sidebar.ftl",
        &[
            ("sidebar-request-new-name-socketio", "New Socket.IO Request"),
            ("new-menu-request-socketio", "Socket.IO"),
            ("ctx-request-kind-socketio", "Socket.IO"),
        ],
    ),
    (
        "palette.ftl",
        &[("palette-cmd-new-request-socketio", "New Socket.IO request")],
    ),
];

/// AC-22.c: labels whose `vi` value differs from `en`.
const VI_DIFFERS: &[&str] = &[
    "graphql-subscribe",
    "graphql-stop",
    "sio-event",
    "sio-args",
    "sio-ack",
    "sio-path",
    "sio-namespace",
];

/// AC-22.a: every UI › Fluent key has its contract `en` value (including the changed
/// `graphql-subscription-hint`) and a `vi` value; full en/vi parity is
/// `cargo test -p sendrook-i18n` in the same verify.
#[test]
fn ac22_a_m8a_fluent_keys_have_en_and_vi() {
    for (file, keys) in FLUENT_EN {
        let en = ftl(&format!("../../locales/en/{file}"));
        let vi = ftl(&format!("../../locales/vi/{file}"));
        for (key, want) in *keys {
            let get =
                |m: &[(String, String)]| m.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone());
            assert_eq!(get(&en).as_deref(), Some(*want), "en/{file}: {key}");
            let v = get(&vi).unwrap_or_else(|| panic!("vi/{file} lacks {key}"));
            assert!(!v.is_empty(), "vi/{file}: {key} empty");
            if VI_DIFFERS.contains(key) {
                assert_ne!(v, *want, "vi/{file}: {key} not translated");
            }
        }
    }
}

/// AC-21.e: the IPC i18n pin no longer holds the old hint text.
#[test]
fn ac21_e_session_ipc_pins_the_new_subscription_hint() {
    let pins = app_file("tests/run_ipc/session_ipc.rs");
    assert!(
        !pins.contains("Subscriptions are not supported yet"),
        "old hint still pinned"
    );
    assert!(
        pins.contains("Subscriptions run over WebSocket (graphql-ws)"),
        "new hint not pinned"
    );
}

/// Task contract: `kindLook('socketio', …)` = `{cls: 'm-stream', short: 'SIO'}`, from the
/// `KINDS` entry `socketio: ['m-stream', 'SIO']` of `lib/ui/method.ts`.
#[test]
fn kind_look_socketio_is_stream_sio() {
    let ts = app_file("../ui/src/lib/ui/method.ts");
    assert!(
        ts.contains("socketio: ['m-stream', 'SIO']"),
        "method.ts KINDS lacks socketio"
    );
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
