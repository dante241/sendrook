//! gRPC and MCP over IPC without a server: `item_create` / `request_edit` with the new
//! request kinds against workspace `shop-api` open in `main`, the error shape of the new
//! commands, their registration (invocable, capability, contract pins) and the Fluent
//! keys of the gRPC and MCP GUI.

use std::collections::{BTreeMap, BTreeSet};

use sendrook_model::Id;
use serde_json::{Value, json};

use crate::support::*;

/// The tree node with id `id`, searched depth-first.
fn node<'a>(nodes: &'a [Value], id: &str) -> Option<&'a Value> {
    nodes.iter().find_map(|n| {
        if n["id"] == id {
            Some(n)
        } else {
            node(n["children"].as_array().unwrap(), id)
        }
    })
}

fn opened() -> (Harness, Shop) {
    let h = harness();
    let ws = shop(&server());
    let path = ws.root().to_string_lossy().into_owned();
    ok(&h.main, "workspace_open", json!({ "path": path }));
    (h, ws)
}

/// Creates request `name` of `kind` in collection `Shop`; returns its id and the tree.
fn create_kind(h: &Harness, ws: &Shop, kind: &str, name: &str) -> (String, Value) {
    let made = ok(
        &h.main,
        "item_create",
        json!({
            "parent": { "Collection": ws.shop },
            "kind": "Request",
            "name": name,
            "index": null,
            "requestKind": kind,
        }),
    );
    (made[0].as_str().unwrap().to_string(), made[1].clone())
}

#[test]
fn ac03_e_item_create_with_grpc_and_mcp_kinds_puts_them_in_the_tree() {
    let (h, ws) = opened();
    for (kind, name) in [("grpc", "New gRPC Request"), ("mcp", "New MCP Request")] {
        let (id, tree) = create_kind(&h, &ws, kind, name);
        let created = node(tree["nodes"].as_array().unwrap(), &id)
            .unwrap_or_else(|| panic!("{id} not in tree {tree}"));
        assert_eq!(created["name"], name);
        assert_eq!(created["request_kind"], kind, "{created}");
    }
}

#[test]
fn ac03_e_request_edit_kind_mcp_emits_workspace_changed() {
    let (h, ws) = opened();
    let changed = record(&h.main, "workspace://changed");
    let draft = ok(
        &h.main,
        "request_edit",
        json!({ "id": ws.get_json, "edit": { "Kind": "mcp" } }),
    );
    assert_eq!(draft["request"]["kind"], "mcp", "{draft}");
    wait_until(|| !changed.lock().unwrap().is_empty());
}

/// Asserts `e` is the IPC error object `{code, message, detail}`.
fn assert_ipc_error(cmd: &str, e: &Value) {
    assert!(
        e["code"].as_str().is_some_and(|c| !c.is_empty()),
        "{cmd}: error lacks a code: {e}"
    );
    assert!(
        e["message"].is_string(),
        "{cmd}: error lacks a message: {e}"
    );
    assert!(
        e["detail"].is_object(),
        "{cmd}: detail is not an object: {e}"
    );
}

/// The new commands with arguments that cannot succeed without a server or session.
fn rpc_calls() -> Vec<(&'static str, Value)> {
    let ghost = Id::new();
    let tab = "no-session";
    vec![
        ("session_end", json!({ "tabId": tab })),
        (
            "grpc_services",
            json!({ "id": ghost, "refresh": false, "draft": null }),
        ),
        (
            "grpc_skeleton",
            json!({ "id": ghost, "method": "helloworld.Greeter/SayHello", "draft": null }),
        ),
        ("mcp_list", json!({ "tabId": tab, "kind": "tool" })),
        (
            "mcp_call",
            json!({ "tabId": tab, "call": { "kind": "tool", "name": "search_files" } }),
        ),
    ]
}

// Error shape only: the success values (`GrpcServices`, the skeleton string) and
// `grpc.reflection_unavailable` are measured against the gRPC engine and fixture in `rpc_live`.
#[test]
fn ac19_d_grpc_and_mcp_command_errors_are_code_message_detail_objects() {
    let (h, _ws) = opened();
    for (cmd, args) in rpc_calls().into_iter().skip(1) {
        assert_ipc_error(cmd, &err(&h.main, cmd, args));
    }
}

/// Permissions of the default capability before the gRPC and MCP commands.
const PREVIOUS_PERMISSIONS: &[&str] = &[
    "core:default",
    "core:event:default",
    "core:window:allow-start-dragging",
    "core:window:allow-show",
    "dialog:allow-open",
    "dialog:allow-save",
    "allow-workspace-open",
    "allow-workspace-create",
    "allow-git-available",
    "allow-workspace-tree",
    "allow-workspace-recent",
    "allow-workspace-reveal",
    "allow-workspace-local-get",
    "allow-workspace-local-set",
    "allow-workspace-dirty",
    "allow-workspace-relative-path",
    "allow-workspace-file-size",
    "allow-item-create",
    "allow-item-rename",
    "allow-item-delete",
    "allow-item-restore",
    "allow-item-duplicate",
    "allow-item-move",
    "allow-item-path",
    "allow-item-reveal",
    "allow-settings-explain",
    "allow-settings-set-level",
    "allow-request-get",
    "allow-request-edit",
    "allow-request-save",
    "allow-request-discard",
    "allow-request-resolve-conflict",
    "allow-request-conflict-versions",
    "allow-request-auto-headers",
    "allow-request-bulk-to-text",
    "allow-request-bulk-from-text",
    "allow-request-format-body",
    "allow-request-import-curl",
    "allow-request-export-snippet",
    "allow-request-send",
    "allow-request-cancel",
    "allow-response-text",
    "allow-response-bytes",
    "allow-response-search",
    "allow-response-save",
    "allow-response-close",
    "allow-settings-get",
    "allow-settings-set",
    "allow-app-info",
    "allow-app-reveal-data-dir",
    "allow-window-open",
    "allow-window-bootstrap",
    "allow-window-detach",
    "allow-window-ready",
    "allow-window-close",
    "allow-window-open-settings",
    "allow-menu-set-bindings",
    "allow-workspaces-list",
    "allow-workspaces-info",
    "allow-workspaces-rename",
    "allow-workspaces-move",
    "allow-workspaces-set-default-env",
    "allow-workspaces-set-defaults",
    "allow-workspaces-forget",
    "allow-workspaces-relocate",
    "allow-workspaces-trash",
    "allow-workspaces-reveal",
    "allow-workspaces-open",
    "allow-window-open-workspaces",
    "allow-history-list",
    "allow-history-get",
    "allow-history-view",
    "allow-history-open",
    "allow-history-save",
    "allow-history-delete",
    "allow-history-clear",
    "allow-request-save-as",
    "allow-app-data-dir-set",
    "allow-app-data-dir-notice",
    "allow-app-restart",
    "allow-window-run-command",
    "allow-window-has-main",
    "allow-workspaces-history-clear",
    "allow-response-filter",
    "allow-response-filter-text",
    "allow-response-diff",
    "allow-response-diff-page",
    "allow-response-document-close",
    "allow-response-transform-cancel",
    "allow-example-save",
    "allow-example-list",
    "allow-example-rename",
    "allow-example-delete",
    "allow-example-restore",
    "allow-example-open",
    "allow-item-description",
    "allow-item-set-description",
    "allow-collection-docs",
    "allow-console-list",
    "allow-console-get",
    "allow-console-clear",
    "allow-console-copy",
    "allow-app-open-link",
    "allow-env-list",
    "allow-env-select",
    "allow-env-create",
    "allow-env-save",
    "allow-env-delete",
    "allow-env-restore",
    "allow-env-duplicate",
    "allow-env-usage",
    "allow-env-set-local",
    "allow-env-sources",
    "allow-env-yaml",
    "allow-cookies-import",
    "allow-cookies-export",
    "allow-workspaces-set-file-change",
    "allow-workspaces-set-reload",
    "allow-globals-set",
    "allow-item-config-get",
    "allow-item-config-set",
    "allow-vars-context",
    "allow-request-inherited-headers",
    "allow-secret-set",
    "allow-secret-reveal",
    "allow-secret-unlock",
    "allow-secret-extract",
    "allow-auth-oauth2-authorize",
    "allow-auth-oauth2-wait",
    "allow-auth-oauth2-cancel",
    "allow-auth-oauth2-token-get",
    "allow-auth-oauth2-token-clear",
    "allow-request-inherited-auth",
    "allow-cookie-list",
    "allow-cookie-set",
    "allow-cookie-delete",
    "allow-cookie-clear",
    "allow-import-preview-paths",
    "allow-import-preview-text",
    "allow-import-commit",
    "allow-collection-export",
    "allow-workspace-trust-get",
    "allow-workspace-trust-set",
    "allow-workspace-trust-roots",
    "allow-item-scripts-set",
    "allow-window-open-runner",
    "allow-window-reveal-request",
    "allow-run-plan",
    "allow-run-data-load",
    "allow-run-start",
    "allow-run-cancel",
    "allow-run-report-name",
    "allow-run-export",
    "allow-window-open-load-test",
    "allow-monitor-show-run",
    "allow-monitor-mute",
    "allow-graphql-schema",
    "allow-session-open",
    "allow-session-send",
    "allow-session-close",
    "allow-session-message",
    "allow-session-clear",
];

#[test]
fn ac19_e_rpc_commands_are_registered_pinned_and_add_exactly_five_permissions() {
    let mut want: BTreeSet<String> = PREVIOUS_PERMISSIONS.iter().map(|p| p.to_string()).collect();
    want.extend(
        [
            "allow-session-end",
            "allow-grpc-services",
            "allow-grpc-skeleton",
            "allow-mcp-list",
            "allow-mcp-call",
        ]
        .map(String::from),
    );
    // Added later by the Socket.IO emit command (M8A AC-19.d): `session_emit`.
    want.insert("allow-session-emit".to_owned());
    // Added later by the MQTT and SOAP commands (AC-15.g).
    want.extend(
        [
            "allow-session-publish",
            "allow-session-subscribe",
            "allow-session-unsubscribe",
            "allow-soap-operations",
            "allow-soap-envelope",
        ]
        .map(String::from),
    );
    // Added later by the API Design window (AC-22.d).
    want.insert("allow-window-open-api-design".to_owned());
    // Added later by the git commands the main window uses (status, init, open the Git window).
    want.extend(
        [
            "allow-git-status",
            "allow-git-init",
            "allow-window-open-git",
        ]
        .map(String::from),
    );
    // Added later by the templates and the Extensions window the main window uses.
    want.extend(
        [
            "allow-window-open-extensions",
            "allow-template-list",
            "allow-template-read",
            "allow-template-save-request",
            "allow-template-save-snippet",
            "allow-template-instantiate",
            "allow-template-insert-snippet",
            // Added later by the plugin list.
            "allow-plugin-list",
        ]
        .map(String::from),
    );
    // Added later by the AI assistant commands.
    want.extend(
        [
            "allow-ai-prepare",
            "allow-ai-send",
            "allow-ai-cancel",
            "allow-ai-key-state",
            "allow-ai-open-request",
            "allow-ai-models",
            "allow-ai-test-connection",
            "allow-ai-continue",
            "allow-ai-conversation-end",
        ]
        .map(String::from),
    );
    // Added later by the MCP server commands.
    want.extend(
        [
            "allow-mcp-server-status",
            "allow-mcp-server-activity",
            "allow-mcp-server-answer",
            "allow-mcp-server-token",
            "allow-mcp-server-token-reset",
        ]
        .map(String::from),
    );
    // Added later by the updater commands.
    want.extend(
        [
            "allow-update-check",
            "allow-update-install",
            "allow-update-pending",
        ]
        .map(String::from),
    );
    assert_eq!(permissions(), want, "default.json permissions");
    let contract = read("tests/contract.rs");
    let (h, _ws) = opened();
    for (cmd, args) in rpc_calls() {
        assert!(
            contract.contains(&format!("\"{cmd}\"")),
            "contract.rs lacks {cmd}"
        );
        if let Err(e) = invoke(&h.main, cmd, args) {
            assert!(
                !e.as_str().is_some_and(|s| s.contains("Command not found")),
                "{cmd} is not registered: {e}"
            );
        }
    }
}

/// Every `key = value` entry of the `.ftl` files of `locales/<lang>/`; a multi-line
/// value (plural select) keeps only its first line.
fn ftl(lang: &str) -> BTreeMap<String, String> {
    let dir = crate_dir().join(format!("../../locales/{lang}"));
    let mut out = BTreeMap::new();
    for entry in std::fs::read_dir(&dir).unwrap_or_else(|e| panic!("{dir:?}: {e}")) {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "ftl") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        out.extend(
            text.lines()
                .filter(|l| l.starts_with(|c: char| c.is_ascii_alphanumeric()))
                .filter_map(|l| l.split_once('='))
                .map(|(k, v)| (k.trim().to_string(), v.trim().to_string())),
        );
    }
    out
}

/// Keys of `Hợp đồng chung › UI › Fluent`.
const RPC_KEYS: &[&str] = &[
    "request-kind-grpc",
    "request-kind-mcp",
    "sidebar-request-new-name-grpc",
    "sidebar-request-new-name-mcp",
    "new-menu-request-grpc",
    "new-menu-request-mcp",
    "ctx-request-kind-grpc",
    "ctx-request-kind-mcp",
    "palette-cmd-new-request-grpc",
    "palette-cmd-new-request-mcp",
    "grpc-invoke",
    "grpc-source-reflection",
    "grpc-source-proto",
    "grpc-services",
    "grpc-services-load",
    "grpc-services-refetch",
    "grpc-proto-add",
    "grpc-tab-message",
    "grpc-tab-metadata",
    "grpc-tab-auth",
    "grpc-message-type",
    "grpc-fill-example",
    "grpc-send",
    "grpc-end-stream",
    "grpc-tab-messages",
    "grpc-tab-trailers",
    "grpc-tab-timeline",
    "grpc-status",
    "grpc-kind-unary",
    "grpc-kind-server",
    "grpc-kind-client",
    "grpc-kind-bidi",
    "grpc-log-end",
    "mcp-transport-stdio",
    "mcp-transport-http",
    "mcp-connect",
    "mcp-restart",
    "mcp-disconnect",
    "mcp-status-connected",
    "mcp-status-connecting",
    "mcp-status-closed",
    "mcp-cap-tools",
    "mcp-cap-resources",
    "mcp-cap-prompts",
    "mcp-filter-tools",
    "mcp-call-tool",
    "mcp-read-resource",
    "mcp-get-prompt",
    "mcp-field-type",
    "mcp-field-required",
    "mcp-field-default",
    "mcp-result",
    "mcp-log",
    "mcp-log-count",
    "mcp-confirm-title",
    "mcp-confirm-body",
    "mcp-confirm-run",
    "mcp-env",
    "mcp-cwd",
    "trust-part-commands",
    "trust-hint-commands",
];

#[test]
fn ac22_a_grpc_mcp_and_trust_keys_exist_in_en_and_vi() {
    for lang in ["en", "vi"] {
        let strings = ftl(lang);
        let missing: Vec<&str> = RPC_KEYS
            .iter()
            .copied()
            .filter(|key| strings.get(*key).is_none_or(String::is_empty))
            .collect();
        assert!(missing.is_empty(), "{lang} lacks {missing:?}");
    }
    // Plural variants quoted in the contract:
    // `trust-part-commands = { $count -> [one] 1 local command *[other] { $count } local commands }`
    // `mcp-log-count` `{ $count -> [one] 1 message *[other] { $count } messages }`
    for (file, key, variants) in [
        (
            "trust.ftl",
            "trust-part-commands",
            [
                "[one] 1 local command",
                "*[other] { $count } local commands",
            ],
        ),
        (
            "mcp.ftl",
            "mcp-log-count",
            ["[one] 1 message", "*[other] { $count } messages"],
        ),
    ] {
        let path = crate_dir().join(format!("../../locales/en/{file}"));
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
        let entry: String = text
            .lines()
            .skip_while(|l| !l.starts_with(&format!("{key} =")))
            .take_while(|l| l.starts_with(key) || l.starts_with(' '))
            .collect::<Vec<_>>()
            .join("\n");
        for variant in variants {
            assert!(entry.contains(variant), "en {key} lacks {variant}: {entry}");
        }
    }
}
