//! IPC contract: command names and size, registration in every place, capability
//! allowlist, CSP, error shape and tab id check.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use sendrook_app::AppOptions;
use serde_json::{Map, Value, json};
use tauri::WebviewWindow;
use tauri::test::{
    INVOKE_KEY, MockRuntime, get_ipc_response, mock_builder, mock_context, noop_assets,
};
use tauri::webview::InvokeRequest;

/// Commands added in M6B: load test, saved load tests, monitors, run history and the
/// LoadTest window (AC-01.d, AC-07.d).
const M6B_COMMANDS: &[&str] = &[
    "load_check",
    "load_start",
    "load_cancel",
    "load_report_name",
    "load_export",
    "load_report_list",
    "load_report_open",
    "load_test_list",
    "load_test_save",
    "load_test_delete",
    "monitor_list",
    "monitor_save",
    "monitor_delete",
    "monitor_mute",
    "monitor_show_run",
    "run_history_list",
    "run_history_get",
    "window_open_load_test",
];

/// Commands added in M7A: GraphQL schema and live WebSocket/SSE sessions.
const M7A_COMMANDS: &[&str] = &[
    "graphql_schema",
    "session_open",
    "session_send",
    "session_close",
    "session_message",
    "session_clear",
];

/// Same shape as `M2_SIGNATURES`, for every command new or changed in M7A.
const M7A_SIGNATURES: &[(&str, &str, &str)] = &[
    ("graphql_schema", "GraphqlSchemaInfo", "{ id, refresh }"),
    (
        "session_open",
        "null",
        "{ tabId, id, promptAnswers, remember }",
    ),
    ("session_send", "null", "{ tabId, message }"),
    ("session_close", "null", "{ tabId }"),
    ("session_message", "MessageBody", "{ tabId, seq }"),
    ("session_clear", "null", "{ tabId }"),
    (
        "item_create",
        ANY_RETURN,
        "{ parent, kind, name, index, requestKind }",
    ),
];

#[test]
fn ac18_g_m7a_commands_have_the_contract_ts_signature_and_are_wired() {
    assert_ts_signatures(M7A_SIGNATURES);
    assert_wired_into_invoke_handler(M7A_SIGNATURES);
    let ts = generated_bindings();
    assert!(
        ts.contains("export type SessionEvent "),
        "SessionEvent not exported"
    );
}

/// Commands added in M7B: gRPC services/skeletons, MCP list/call, gRPC half-close.
const M7B_COMMANDS: &[&str] = &[
    "session_end",
    "grpc_services",
    "grpc_skeleton",
    "mcp_list",
    "mcp_call",
];

/// Same shape as `M2_SIGNATURES`, for every command new in M7B.
const M7B_SIGNATURES: &[(&str, &str, &str)] = &[
    ("session_end", "null", "{ tabId }"),
    ("grpc_services", "GrpcServices", "{ id, refresh, draft }"),
    ("grpc_skeleton", "string", "{ id, method, draft }"),
    ("mcp_list", "McpEntry[]", "{ tabId, kind }"),
    ("mcp_call", "McpCallResult", "{ tabId, call }"),
];

#[test]
fn ac19_e_m7b_commands_have_the_contract_ts_signature_and_are_wired() {
    assert_ts_signatures(M7B_SIGNATURES);
    assert_wired_into_invoke_handler(M7B_SIGNATURES);
}

/// Commands added in M8A: Socket.IO emit on a live session.
const M8A_COMMANDS: &[&str] = &["session_emit"];

/// Same shape as `M2_SIGNATURES`, for every command new in M8A.
const M8A_SIGNATURES: &[(&str, &str, &str)] = &[("session_emit", "null", "{ tabId, emit }")];

#[test]
fn ac19_d_m8a_commands_have_the_contract_ts_signature_and_are_wired() {
    assert_ts_signatures(M8A_SIGNATURES);
    assert_wired_into_invoke_handler(M8A_SIGNATURES);
}

/// Commands of MQTT sessions (publish/subscribe/unsubscribe) and SOAP requests
/// (operations/envelope).
const M8B_COMMANDS: &[&str] = &[
    "session_publish",
    "session_subscribe",
    "session_unsubscribe",
    "soap_operations",
    "soap_envelope",
];

/// Same shape as `M2_SIGNATURES`, for every MQTT and SOAP command. One tuple per line:
/// `bindings.rs` looks the pins up by their text.
#[rustfmt::skip]
const M8B_SIGNATURES: &[(&str, &str, &str)] = &[
    ("session_publish", "null", "{ tabId, publish }"),
    ("session_subscribe", "null", "{ tabId, subscribe }"),
    ("session_unsubscribe", "null", "{ tabId, filter }"),
    ("soap_operations", "SoapServices", "{ id, refresh, draft }"),
    ("soap_envelope", "string", "{ id, service, port, operation, draft }"),
];

#[test]
fn ac15_g_m8b_commands_have_the_contract_ts_signature_and_are_wired() {
    assert_ts_signatures(M8B_SIGNATURES);
    assert_wired_into_invoke_handler(M8B_SIGNATURES);
}

/// Spec commands of the API Design window and the command opening it.
const M9A_COMMANDS: &[&str] = &[
    "spec_list",
    "spec_read",
    "spec_save",
    "spec_create",
    "spec_rename",
    "spec_delete",
    "spec_lint",
    "spec_doc",
    "spec_sync_preview",
    "spec_sync_commit",
    "spec_sync_undo",
    "window_open_api_design",
];

/// Same shape as `M2_SIGNATURES`, for every spec command (› IPC).
#[rustfmt::skip]
const M9A_SIGNATURES: &[(&str, &str, &str)] = &[
    ("spec_list", "SpecEntry[]", "undefined"),
    ("spec_read", "SpecText", "{ path }"),
    ("spec_save", "string", "{ path, text, expectedRevision }"),
    ("spec_create", "SpecText", "{ name }"),
    ("spec_rename", "string", "{ path, name }"),
    ("spec_delete", "null", "{ path }"),
    ("spec_lint", "SpecLint", "{ text }"),
    ("spec_doc", "SpecDoc", "{ text }"),
    ("spec_sync_preview", "SyncPlan", "{ path, collection }"),
    ("spec_sync_commit", "SyncReport", "{ id, include, theirs, expectedVarsRevision }"),
    ("spec_sync_undo", "SyncUndone", "{ undo }"),
    ("window_open_api_design", "string", "{ open }"),
];

/// Spec commands the main windows may call: only opening the API Design window.
const M9A_MAIN_COMMANDS: &[&str] = &["window_open_api_design"];

/// Commands the `apidesign-*` windows may call (› IPC).
const APIDESIGN_COMMANDS: &[&str] = &[
    "app_info",
    // Docs Preview opens description links.
    "app_open_link",
    "settings_get",
    "env_list",
    "workspace_tree",
    "workspace_relative_path",
    "spec_list",
    "spec_read",
    "spec_save",
    "spec_create",
    "spec_rename",
    "spec_delete",
    "spec_lint",
    "spec_doc",
    "spec_sync_preview",
    "spec_sync_commit",
    "spec_sync_undo",
    "mock_start",
    "mock_stop",
    "mock_list",
    "mock_traffic",
    "mock_update",
    "mock_server_list",
    "mock_server_create",
    "mock_server_delete",
    "window_open",
    "window_run_command",
    "window_close",
];

/// Mock commands of the API Design window.
const M9B_COMMANDS: &[&str] = &[
    "mock_start",
    "mock_stop",
    "mock_list",
    "mock_traffic",
    "mock_update",
    "mock_server_list",
    "mock_server_create",
    "mock_server_delete",
];

/// Same shape as `M2_SIGNATURES`, for every mock command (› IPC).
#[rustfmt::skip]
const M9B_SIGNATURES: &[(&str, &str, &str)] = &[
    ("mock_start", "MockInfo", "{ id }"),
    ("mock_stop", "boolean", "{ id }"),
    ("mock_list", "MockInfo[]", "undefined"),
    ("mock_traffic", "MockHit[]", "{ id }"),
    ("mock_update", "MockInfo", "{ id, knobs }"),
    ("mock_server_list", "SavedMock[]", "undefined"),
    ("mock_server_create", "SavedMock", "{ path }"),
    ("mock_server_delete", "null", "{ id }"),
];

#[test]
fn ac24_a_mock_commands_have_the_contract_ts_signature_and_are_wired() {
    assert_ts_signatures(M9B_SIGNATURES);
    assert_wired_into_invoke_handler(M9B_SIGNATURES);
    let ts = generated_bindings();
    for ty in ["MockDef", "MockEvent"] {
        assert!(
            ts.contains(&format!("export type {ty} ")),
            "{ty} not exported"
        );
    }
}

#[test]
fn ac22_a_spec_commands_have_the_contract_ts_signature_and_are_wired() {
    assert_ts_signatures(M9A_SIGNATURES);
    assert_wired_into_invoke_handler(M9A_SIGNATURES);
    let ts = generated_bindings();
    for ty in ["SpecChanged", "ApiDesignOpen"] {
        assert!(
            ts.contains(&format!("export type {ty} ")),
            "{ty} not exported"
        );
    }
}

/// Git commands and the command opening the Git window.
const M10_COMMANDS: &[&str] = &[
    "git_status",
    "git_init",
    "git_branches",
    "git_log",
    "git_diff",
    "git_stage",
    "git_unstage",
    "git_commit",
    "git_switch",
    "git_sync",
    "git_cancel",
    "git_conflict",
    "git_resolve",
    "git_merge_abort",
    "window_open_git",
];

/// Same shape as `M2_SIGNATURES`, for every Git command (› IPC).
#[rustfmt::skip]
const M10_SIGNATURES: &[(&str, &str, &str)] = &[
    ("git_status", "GitStatus", "undefined"),
    ("git_init", "null", "undefined"),
    ("git_branches", "GitBranch[]", "undefined"),
    ("git_log", "GitCommit[]", "{ limit }"),
    ("git_diff", "GitDiff", "{ path, staged }"),
    ("git_stage", "null", "{ paths }"),
    ("git_unstage", "null", "{ paths }"),
    ("git_commit", "GitCommit", "{ message }"),
    ("git_switch", "null", "{ branch, create }"),
    ("git_sync", "null", "{ kind, op }"),
    ("git_cancel", "boolean", "{ op }"),
    ("git_conflict", "GitConflict", "{ path }"),
    ("git_resolve", "null", "{ path, resolution }"),
    ("git_merge_abort", "null", "undefined"),
    ("window_open_git", "string", "undefined"),
];

/// Git commands the main windows may call: the status, creating the repository and
/// opening the Git window.
const M10_MAIN_COMMANDS: &[&str] = &["git_status", "git_init", "window_open_git"];

/// Commands the `git-*` windows may call (› IPC).
const GIT_WINDOW_COMMANDS: &[&str] = &[
    "app_info",
    "app_open_link",
    "settings_get",
    "window_open",
    "window_run_command",
    "window_close",
    "git_available",
    "git_status",
    "git_init",
    "git_branches",
    "git_log",
    "git_diff",
    "git_stage",
    "git_unstage",
    "git_commit",
    "git_switch",
    "git_sync",
    "git_cancel",
    "git_conflict",
    "git_resolve",
    "git_merge_abort",
];

#[test]
fn ac19_a_git_commands_have_the_contract_ts_signature_and_are_wired() {
    assert_ts_signatures(M10_SIGNATURES);
    assert_wired_into_invoke_handler(M10_SIGNATURES);
}

#[test]
fn ac19_b_git_capability_is_only_git_windows_with_exactly_the_pinned_permissions() {
    let perms = capability("git", &["git-*"]);
    assert_permissions("git", &perms, GIT_WINDOW_COMMANDS, CORE_PERMISSIONS);
}

/// Theme and template commands and the command opening the Extensions window.
const M11A_COMMANDS: &[&str] = &[
    "theme_list",
    "theme_preview",
    "theme_install",
    "theme_remove",
    "theme_export",
    "template_list",
    "template_read",
    "template_save_request",
    "template_save_snippet",
    "template_rename",
    "template_delete",
    "template_instantiate",
    "template_insert_snippet",
    "window_open_extensions",
];

/// Same shape as `M2_SIGNATURES`, for every theme and template command (› IPC).
#[rustfmt::skip]
const M11A_SIGNATURES: &[(&str, &str, &str)] = &[
    ("theme_list", "ThemeCatalog", "undefined"),
    ("theme_preview", "ThemePreview", "{ path }"),
    ("theme_install", "ThemeInfo", "{ path, replace }"),
    ("theme_remove", "ThemeRemoved", "{ id }"),
    ("theme_export", "null", "{ id, path }"),
    ("template_list", "TemplateList", "undefined"),
    ("template_read", "TemplateContent", "{ path }"),
    ("template_save_request", "TemplateSaved", "{ requestId, name, replace }"),
    ("template_save_snippet", "TemplateSaved", "{ name, snippet, replace }"),
    ("template_rename", "TemplateInfo", "{ path, name }"),
    ("template_delete", "null", "{ path }"),
    ("template_instantiate", "[Id, WorkspaceTree]", "{ path, parent, name, index }"),
    ("template_insert_snippet", "RequestDraft", "{ requestId, path }"),
    ("window_open_extensions", "null", "{ item }"),
];

/// M11A commands the main windows may call: reading and using templates, saving them,
/// and opening the Extensions window.
const M11A_MAIN_COMMANDS: &[&str] = &[
    "window_open_extensions",
    "template_list",
    "template_read",
    "template_save_request",
    "template_save_snippet",
    "template_instantiate",
    "template_insert_snippet",
];

/// Commands the `extensions` window may call (› IPC).
const EXTENSIONS_WINDOW_COMMANDS: &[&str] = &[
    "app_info",
    "settings_get",
    "settings_set",
    "window_run_command",
    "window_has_main",
    "window_close",
    "window_open_extensions",
    "theme_list",
    "theme_preview",
    "theme_install",
    "theme_remove",
    "theme_export",
    "template_list",
    "template_read",
    "template_rename",
    "template_delete",
    "plugin_list",
    "plugin_preview",
    "plugin_install",
    "plugin_approve",
    "plugin_set_enabled",
    "plugin_set_grants",
    "plugin_remove",
];

#[test]
fn ac18_a_theme_and_template_commands_have_the_contract_ts_signature_and_are_wired() {
    assert_ts_signatures(M11A_SIGNATURES);
    assert_wired_into_invoke_handler(M11A_SIGNATURES);
}

/// The plugin commands (› IPC).
const M11B_COMMANDS: &[&str] = &[
    "plugin_list",
    "plugin_preview",
    "plugin_install",
    "plugin_approve",
    "plugin_set_enabled",
    "plugin_set_grants",
    "plugin_remove",
];

/// Same shape as `M2_SIGNATURES`, for every plugin command (› IPC).
#[rustfmt::skip]
const M11B_SIGNATURES: &[(&str, &str, &str)] = &[
    ("plugin_list", "PluginCatalog", "undefined"),
    ("plugin_preview", "PluginPreview", "{ path }"),
    ("plugin_install", "PluginInfo", "{ path, replace }"),
    ("plugin_approve", "PluginInfo", "{ id, grants }"),
    ("plugin_set_enabled", "PluginInfo", "{ id, enabled }"),
    ("plugin_set_grants", "PluginInfo", "{ id, grants }"),
    ("plugin_remove", "PluginRemoved", "{ id }"),
];

/// M11B commands the main windows may call: the plugin list.
const M11B_MAIN_COMMANDS: &[&str] = &["plugin_list"];

#[test]
fn ac30_a_plugin_commands_have_the_contract_ts_signature_and_are_wired() {
    assert_ts_signatures(M11B_SIGNATURES);
    assert_wired_into_invoke_handler(M11B_SIGNATURES);
}

/// The assistant commands (› IPC); the main windows may call all of them.
const M12A_COMMANDS: &[&str] = &[
    "ai_prepare",
    "ai_send",
    "ai_cancel",
    "ai_key_state",
    "ai_open_request",
    "ai_models",
    "ai_test_connection",
];

/// Same shape as `M2_SIGNATURES`, for every assistant command (› IPC).
#[rustfmt::skip]
const M12A_SIGNATURES: &[(&str, &str, &str)] = &[
    ("ai_prepare", "AiPreview_Serialize", "{ ask }"),
    ("ai_send", "null", "{ previewId, streamId }"),
    ("ai_cancel", "boolean", "{ streamId }"),
    ("ai_key_state", "boolean", "{ provider }"),
    ("ai_open_request", "RequestDraft", "{ request, parent }"),
    ("ai_models", "AiModels", "{ provider }"),
    ("ai_test_connection", "AiConnection", "{ provider }"),
];

/// Assistant commands the settings window may call: key state, model list, connection test.
const M12A_SETTINGS_COMMANDS: &[&str] = &["ai_key_state", "ai_models", "ai_test_connection"];

#[test]
fn ac21_a_assistant_commands_have_the_contract_ts_signature_and_are_wired() {
    assert_ts_signatures(M12A_SIGNATURES);
    assert_wired_into_invoke_handler(M12A_SIGNATURES);
}

#[test]
fn ac21_b_only_default_and_settings_capabilities_grant_assistant_commands() {
    let allow = |c: &&str| format!("allow-{}", c.replace('_', "-"));
    let default = capability("default", &["main", "workspace-*"]);
    for want in M12A_COMMANDS.iter().map(allow) {
        assert!(default.contains(&want), "default.json lacks {want}");
    }
    let settings = capability("settings", &["settings"]);
    let granted: BTreeSet<String> = settings
        .iter()
        .filter(|p| p.starts_with("allow-ai-"))
        .cloned()
        .collect();
    let want: BTreeSet<String> = M12A_SETTINGS_COMMANDS.iter().map(allow).collect();
    assert_eq!(granted, want, "settings.json allow-ai-*");
    for id in [
        "apidesign",
        "extensions",
        "git",
        "loadtest",
        "runner",
        "workspaces",
    ] {
        let cap = read_json(&format!("capabilities/{id}.json"));
        let perms = cap["permissions"].as_array().unwrap();
        assert!(
            perms
                .iter()
                .all(|p| !p.as_str().unwrap().starts_with("allow-ai-")),
            "{id}.json grants an assistant command"
        );
    }
}

/// The assistant agent commands (› IPC); the main windows may call both, the settings
/// window neither.
const M12C_COMMANDS: &[&str] = &["ai_continue", "ai_conversation_end"];

/// Same shape as `M2_SIGNATURES`, for the assistant agent commands (› IPC).
#[rustfmt::skip]
const M12C_SIGNATURES: &[(&str, &str, &str)] = &[
    ("ai_continue", "AiPreview_Serialize", "{ conversationId }"),
    ("ai_conversation_end", "boolean", "{ conversationId }"),
];

#[test]
fn ac29_a_agent_commands_are_registered_built_permitted_and_granted_to_main_only() {
    let ts = generated_bindings();
    let build = build_rs_commands();
    let default = capability("default", &["main", "workspace-*"]);
    let settings = capability("settings", &["settings"]);
    for cmd in M12C_COMMANDS {
        assert!(
            invoke_shape(&ts, cmd).is_some(),
            "{cmd} not in specta_builder"
        );
        assert!(
            build.iter().any(|c| c == cmd),
            "build.rs COMMANDS lacks {cmd}"
        );
        let id = format!("allow-{}", cmd.replace('_', "-"));
        let toml = std::fs::read_to_string(
            crate_dir().join(format!("permissions/autogenerated/{cmd}.toml")),
        )
        .unwrap_or_else(|e| panic!("permissions/autogenerated/{cmd}.toml: {e}"));
        assert!(toml.contains(&format!(r#"identifier = "{id}""#)), "{toml}");
        assert!(
            toml.contains(&format!(r#"commands.allow = ["{cmd}"]"#)),
            "{toml}"
        );
        assert!(default.contains(&id), "default.json lacks {id}");
        assert!(!settings.contains(&id), "settings.json grants {id}");
    }
    let settings_ai = settings
        .iter()
        .filter(|p| p.starts_with("allow-ai-"))
        .count();
    assert_eq!(settings_ai, 3, "settings.json allow-ai-*");
}

#[test]
fn ac29_b_agent_commands_have_the_contract_ts_signature_and_are_wired() {
    assert_ts_signatures(M12C_SIGNATURES);
    assert_wired_into_invoke_handler(M12C_SIGNATURES);
    assert_ts_signatures(&[("ai_prepare", "AiPreview_Serialize", "{ ask }")]);
    let ai: Vec<&str> = all_commands()
        .into_iter()
        .filter(|c| c.starts_with("ai_"))
        .collect();
    assert_eq!(ai.len(), 9, "assistant commands: {ai:?}");
    let ts = generated_bindings();
    let specta_ai = ai.iter().filter(|c| invoke_shape(&ts, c).is_some()).count();
    assert_eq!(specta_ai, 9, "assistant commands in specta_builder");
    let build = build_rs_commands();
    let build_ai = build.iter().filter(|c| c.starts_with("ai_")).count();
    assert_eq!(build_ai, 9, "assistant commands in build.rs: {build:?}");
    let default = capability("default", &["main", "workspace-*"]);
    let default_ai = default
        .iter()
        .filter(|p| p.starts_with("allow-ai-"))
        .count();
    assert_eq!(default_ai, 9, "assistant permissions in default.json");
}

/// The updater commands (› IPC); the main windows may call all three, the settings
/// window none.
const M13_COMMANDS: &[&str] = &["update_check", "update_install", "update_pending"];

/// Same shape as `M2_SIGNATURES`, for the updater commands (› IPC).
#[rustfmt::skip]
const M13_SIGNATURES: &[(&str, &str, &str)] = &[
    ("update_check", "UpdateInfo | null", "undefined"),
    ("update_install", "null", "{ onProgress }"),
    ("update_pending", "UpdateInfo | null", "undefined"),
];

#[test]
fn ac04_f_update_commands_are_registered_built_and_granted_to_main_only() {
    let ts = generated_bindings();
    let build = build_rs_commands();
    let default = capability("default", &["main", "workspace-*"]);
    let settings = capability("settings", &["settings"]);
    for cmd in M13_COMMANDS {
        assert!(
            invoke_shape(&ts, cmd).is_some(),
            "{cmd} not in specta_builder"
        );
        assert!(
            build.iter().any(|c| c == cmd),
            "build.rs COMMANDS lacks {cmd}"
        );
        let id = format!("allow-{}", cmd.replace('_', "-"));
        assert!(default.contains(&id), "default.json lacks {id}");
        assert!(!settings.contains(&id), "settings.json grants {id}");
    }
    for entry in std::fs::read_dir(crate_dir().join("capabilities")).unwrap() {
        let path = entry.unwrap().path();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            !text.contains("updater:"),
            "{} grants an updater plugin permission",
            path.display()
        );
    }
}

#[test]
fn ac04_f_update_commands_have_the_contract_ts_signature_and_are_wired() {
    assert_ts_signatures(M13_SIGNATURES);
    assert_wired_into_invoke_handler(M13_SIGNATURES);
    let ts = generated_bindings();
    let info = if ts.contains("export type UpdateInfo_Serialize = ") {
        "UpdateInfo_Serialize"
    } else {
        "UpdateInfo"
    };
    assert_ts_fields(&ts, info, &["version", "current_version", "notes", "date"]);
    let progress = if ts.contains("export type UpdateProgress_Serialize = ") {
        "UpdateProgress_Serialize"
    } else {
        "UpdateProgress"
    };
    assert_ts_fields(&ts, progress, &["downloaded", "total"]);
}

#[test]
fn ac04_f_every_update_command_body_is_at_most_twenty_lines() {
    let src = std::fs::read_to_string(crate_dir().join("src/commands/update.rs")).unwrap();
    let mut rest = src.as_str();
    let mut seen = Vec::new();
    while let Some(at) = rest.find("fn update_") {
        let (name, body, tail) = parse_command(&rest[at..]).expect("parse update command");
        assert!(body <= MAX_BODY_LINES, "{name} body has {body} lines");
        seen.push(name);
        rest = tail;
    }
    for cmd in M13_COMMANDS {
        assert!(
            seen.iter().any(|n| n == cmd),
            "commands/update.rs lacks {cmd}: {seen:?}"
        );
    }
}

#[test]
fn ac02_i_the_app_checks_for_updates_when_it_starts() {
    let src = std::fs::read_to_string(crate_dir().join("src/lib.rs")).unwrap();
    assert!(
        fn_body(&src, "run").contains("check_on_launch"),
        "run() never calls update::check_on_launch"
    );
}

/// The `export type {name} = …` block of `ts`, up to the blank line ending it.
fn ts_type<'a>(ts: &'a str, name: &str) -> &'a str {
    let head = format!("export type {name} = ");
    let at = ts
        .find(&head)
        .unwrap_or_else(|| panic!("bindings.ts lacks {name}"));
    let block = &ts[at..];
    &block[..block.find("\n\n").unwrap_or(block.len())]
}

fn assert_ts_fields(ts: &str, ty: &str, fields: &[&str]) {
    let block = ts_type(ts, ty);
    for field in fields {
        assert!(
            block.contains(&format!("\n\t{field}: ")) || block.contains(&format!("\n\t{field}?: ")),
            "{ty} lacks {field}: {block}"
        );
    }
}

#[test]
fn ac29_c_committed_bindings_carry_the_agent_functions_and_types() {
    let ts = std::fs::read_to_string(crate_dir().join("../ui/src/lib/bindings.ts")).unwrap();
    for (func, cmd, ret) in [
        ("aiContinue", "ai_continue", "AiPreview_Serialize"),
        ("aiConversationEnd", "ai_conversation_end", "boolean"),
    ] {
        assert!(
            ts.contains(&format!("\n\t{func}: (")),
            "bindings.ts lacks {func}"
        );
        assert_eq!(
            invoke_shape(&ts, cmd).map(|(r, _)| r).as_deref(),
            Some(ret),
            "{func} return type"
        );
    }
    ts_type(&ts, "AiPreview_Serialize");
    ts_type(&ts, "AiPreview_Deserialize");
    assert_ts_fields(&ts, "AiPreview_Serialize", &["round", "appended_text"]);
    for ty in ["AiAsk_Serialize", "AiAsk_Deserialize"] {
        assert_ts_fields(&ts, ty, &["conversation_id", "agent"]);
    }
    assert_ts_fields(&ts, "McpAsk_Serialize", &["in_app"]);
    assert_ts_fields(&ts, "McpActivity_Serialize", &["in_app"]);
    let outcome = if ts.contains("export type AiToolOutcome = ") {
        ts_type(&ts, "AiToolOutcome")
    } else {
        ts_type(&ts, "AiToolOutcome_Serialize")
    };
    for value in ["ok", "error", "denied", "timeout", "cancelled"] {
        assert!(
            outcome.contains(&format!("\"{value}\"")),
            "AiToolOutcome lacks {value}: {outcome}"
        );
    }
    let event = ts_type(&ts, "AiEvent_Serialize");
    for tag in ["tool_call", "tool_result", "awaiting_continue"] {
        assert!(
            event.contains(&format!("type: \"{tag}\"")),
            "AiEvent lacks {tag}: {event}"
        );
    }
}

#[test]
fn ac29_d_every_assistant_command_body_is_at_most_twenty_lines() {
    let src = std::fs::read_to_string(crate_dir().join("src/commands/ai.rs")).unwrap();
    let mut rest = src.as_str();
    let mut seen = Vec::new();
    while let Some(at) = rest.find("pub async fn ai_") {
        let (name, body, tail) = parse_command(&rest[at..]).expect("parse ai command");
        assert!(body <= MAX_BODY_LINES, "{name} body has {body} lines");
        seen.push(name);
        rest = tail;
    }
    for cmd in M12C_COMMANDS {
        assert!(
            seen.iter().any(|n| n == cmd),
            "commands/ai.rs lacks {cmd}: {seen:?}"
        );
    }
}

/// The MCP server commands (› IPC); the main windows may call all of them.
const M12B_COMMANDS: &[&str] = &[
    "mcp_server_status",
    "mcp_server_activity",
    "mcp_server_answer",
    "mcp_server_token",
    "mcp_server_token_reset",
];

/// Same shape as `M2_SIGNATURES`, for every MCP server command (› IPC).
#[rustfmt::skip]
const M12B_SIGNATURES: &[(&str, &str, &str)] = &[
    ("mcp_server_status", "McpServerStatus", "undefined"),
    ("mcp_server_activity", "McpActivity[]", "undefined"),
    ("mcp_server_answer", "null", "{ id, allow }"),
    ("mcp_server_token", "string", "undefined"),
    ("mcp_server_token_reset", "string", "undefined"),
];

/// MCP server commands the settings window may call: status, token, token reset.
const M12B_SETTINGS_COMMANDS: &[&str] = &[
    "mcp_server_status",
    "mcp_server_token",
    "mcp_server_token_reset",
];

#[test]
fn ac25_a_mcp_server_commands_have_the_contract_ts_signature_and_are_wired() {
    assert_ts_signatures(M12B_SIGNATURES);
    assert_wired_into_invoke_handler(M12B_SIGNATURES);
}

#[test]
fn ac25_b_only_default_and_settings_capabilities_grant_mcp_server_commands() {
    let allow = |c: &&str| format!("allow-{}", c.replace('_', "-"));
    let default = capability("default", &["main", "workspace-*"]);
    for want in M12B_COMMANDS.iter().map(allow) {
        assert!(default.contains(&want), "default.json lacks {want}");
    }
    let settings = capability("settings", &["settings"]);
    let granted: BTreeSet<String> = settings
        .iter()
        .filter(|p| p.starts_with("allow-mcp-server-"))
        .cloned()
        .collect();
    let want: BTreeSet<String> = M12B_SETTINGS_COMMANDS.iter().map(allow).collect();
    assert_eq!(granted, want, "settings.json allow-mcp-server-*");
    for id in [
        "apidesign",
        "extensions",
        "git",
        "loadtest",
        "runner",
        "workspaces",
    ] {
        let cap = read_json(&format!("capabilities/{id}.json"));
        let perms = cap["permissions"].as_array().unwrap();
        assert!(
            perms
                .iter()
                .all(|p| !p.as_str().unwrap().starts_with("allow-mcp-server-")),
            "{id}.json grants an MCP server command"
        );
    }
}

#[test]
fn ac18_b_extensions_capability_is_only_the_extensions_window_with_the_pinned_permissions() {
    let perms = capability("extensions", &["extensions"]);
    let extra: Vec<&str> = CORE_PERMISSIONS
        .iter()
        .copied()
        .chain(["dialog:allow-open", "dialog:allow-save"])
        .collect();
    assert_permissions("extensions", &perms, EXTENSIONS_WINDOW_COMMANDS, &extra);
}

#[test]
fn ac22_c_apidesign_capability_is_only_apidesign_windows_with_exactly_the_pinned_permissions() {
    let perms = capability("apidesign", &["apidesign-*"]);
    assert_permissions("apidesign", &perms, APIDESIGN_COMMANDS, CORE_PERMISSIONS);
    for plugin in ["fs:", "shell:", "opener:", "notification:"] {
        assert!(perms.iter().all(|p| !p.starts_with(plugin)), "{perms:?}");
    }
}

#[test]
fn ac22_d_default_capability_does_not_match_apidesign_windows() {
    let cap = read_json("capabilities/default.json");
    let label = "apidesign-01ARZ3NDEKTSV4RRFFQ69G5FAV";
    for pattern in cap["windows"].as_array().unwrap() {
        let pattern = pattern.as_str().unwrap();
        assert!(!window_matches(pattern, label), "default.json: {pattern}");
    }
    // 197 plus the two assistant agent permissions `allow-ai-continue` and
    // `allow-ai-conversation-end`, plus the three updater permissions
    // `allow-update-check`, `allow-update-install` and `allow-update-pending`.
    assert_eq!(
        cap["permissions"].as_array().unwrap().len(),
        202,
        "default.json permission count"
    );
}

/// Same shape as `M2_SIGNATURES`, for every command new in M6B.
const M6B_SIGNATURES: &[(&str, &str, &str)] = &[
    ("load_check", "LoadPlan", "{ target, spec }"),
    ("load_start", "null", "{ runId, target, spec }"),
    ("load_cancel", "boolean", "undefined"),
    ("load_report_name", "string", "{ kind }"),
    ("load_export", "string", "{ kind, path }"),
    ("load_report_list", "ReportFile[]", "undefined"),
    ("load_report_open", "null", "{ name }"),
    ("load_test_list", "SavedLoadTest[]", "undefined"),
    ("load_test_save", "SavedLoadTest", "{ test }"),
    ("load_test_delete", "null", "{ id }"),
    ("monitor_list", "MonitorStatus[]", "undefined"),
    ("monitor_save", "Monitor", "{ monitor }"),
    ("monitor_delete", "null", "{ id }"),
    ("monitor_mute", "null", "{ id }"),
    ("monitor_show_run", "string", "{ monitorId, runId }"),
    ("run_history_list", "RunRecordSummary[]", "{ query }"),
    ("run_history_get", "RunRecord", "{ id }"),
    ("window_open_load_test", "string", "{ open }"),
];

/// M6B commands the main windows may call too (monitor cards in the main window).
const M6B_MAIN_COMMANDS: &[&str] = &["window_open_load_test", "monitor_show_run", "monitor_mute"];

/// Commands the `loadtest-*` windows may call (Hợp đồng chung › Capability).
const LOADTEST_COMMANDS: &[&str] = &[
    "app_info",
    "settings_get",
    "env_list",
    "workspace_dirty",
    "run_plan",
    "load_check",
    "load_start",
    "load_cancel",
    "load_report_name",
    "load_export",
    "load_report_list",
    "load_report_open",
    "load_test_list",
    "load_test_save",
    "load_test_delete",
    "monitor_list",
    "monitor_save",
    "monitor_delete",
    "monitor_mute",
    "monitor_show_run",
    "run_history_list",
    "run_history_get",
    "window_open",
    "window_run_command",
    "window_close",
    "workspace_relative_path",
    "workspace_tree",
];

/// Types of the M6B events (`load://<run_id>`, `loadtest://open`, `monitor://failed`,
/// `monitor://ran`).
const M6B_EVENT_TYPES: &[&str] = &[
    "LoadProgress",
    "LoadTestOpen",
    "MonitorFailed",
    "MonitorRan",
];

#[test]
fn ac07_d_loadtest_capability_is_only_loadtest_windows_with_exactly_the_pinned_permissions() {
    let extra: Vec<&str> = CORE_PERMISSIONS
        .iter()
        .copied()
        .chain(["dialog:allow-save"])
        .collect();
    let perms = capability("loadtest", &["loadtest-*"]);
    assert_permissions("loadtest", &perms, LOADTEST_COMMANDS, &extra);
    for plugin in ["fs:", "shell:", "opener:", "notification:"] {
        assert!(perms.iter().all(|p| !p.starts_with(plugin)), "{perms:?}");
    }
}

#[test]
fn ac07_d_default_capability_does_not_match_loadtest_windows() {
    let cap = read_json("capabilities/default.json");
    let label = "loadtest-01ARZ3NDEKTSV4RRFFQ69G5FAV";
    for pattern in cap["windows"].as_array().unwrap() {
        let pattern = pattern.as_str().unwrap();
        assert!(!window_matches(pattern, label), "default.json: {pattern}");
    }
}

#[test]
fn ac07_d_default_capability_adds_only_the_three_main_window_m6b_commands() {
    let perms = capability("default", &["main", "workspace-*"]);
    for cmd in M6B_COMMANDS {
        let allow = format!("allow-{}", cmd.replace('_', "-"));
        let want = M6B_MAIN_COMMANDS.contains(cmd);
        assert_eq!(perms.contains(&allow), want, "default.json: {allow}");
    }
}

#[test]
fn ac01_d_m6b_commands_have_the_contract_ts_signature() {
    assert_ts_signatures(M6B_SIGNATURES);
}

#[test]
fn ac01_d_m6b_ts_parameters_and_types_are_in_the_committed_bindings() {
    let committed = std::fs::read_to_string(crate_dir().join("../ui/src/lib/bindings.ts")).unwrap();
    let ts = committed.replace("_Deserialize", "");
    for params in [
        "loadStart: (runId: string, target: RunTarget, spec: LoadSpec, ",
        "loadExport: (kind: ReportKind, path: string | null, ",
        "monitorShowRun: (monitorId: Id, runId: Id, ",
        "runHistoryList: (query: RunQuery, ",
        "windowOpenLoadTest: (open: LoadTestOpen, ",
    ] {
        assert!(ts.contains(params), "bindings.ts lacks `{params}`");
    }
    for cmd in M6B_COMMANDS {
        assert!(
            invoke_shape(&committed, cmd).is_some(),
            "bindings.ts lacks {cmd}"
        );
    }
}

#[test]
fn ac01_d_m6b_event_types_are_exported() {
    let ts = generated_bindings();
    for ty in M6B_EVENT_TYPES {
        assert!(
            ts.contains(&format!("export type {ty} "))
                || ts.contains(&format!("export type {ty}_Serialize ")),
            "{ty} not exported"
        );
    }
}

#[test]
fn ac01_d_every_m6b_command_with_args_is_wired_into_the_invoke_handler() {
    assert_wired_into_invoke_handler(M6B_SIGNATURES);
}

/// Commands added in M5C: the Runner window and its run commands (AC-16).
const M5C_COMMANDS: &[&str] = &[
    "window_open_runner",
    "window_reveal_request",
    "run_plan",
    "run_data_load",
    "run_start",
    "run_cancel",
    "run_report_name",
    "run_export",
];

/// Same shape as `M2_SIGNATURES`, for every command new in M5C.
const M5C_SIGNATURES: &[(&str, &str, &str)] = &[
    ("window_open_runner", "string", "{ target }"),
    ("window_reveal_request", "boolean", "{ requestId }"),
    ("run_plan", "RunPlan", "{ target }"),
    ("run_data_load", "RunDataPreview", "{ path }"),
    ("run_start", "null", "{ runId, target, options }"),
    ("run_cancel", "boolean", "undefined"),
    ("run_report_name", "string", "{ kind }"),
    ("run_export", "string", "{ kind, path }"),
];

/// Commands the `runner-*` windows may call: only what the Runner uses.
const RUNNER_COMMANDS: &[&str] = &[
    "app_info",
    "settings_get",
    "env_list",
    "workspace_dirty",
    "request_save",
    "workspace_trust_get",
    "workspace_trust_set",
    "run_plan",
    "run_data_load",
    "run_start",
    "run_cancel",
    "run_report_name",
    "run_export",
    "window_open",
    "window_reveal_request",
    "window_run_command",
    "window_close",
    "workspace_relative_path",
];

/// Whether a capability window pattern (`label` or `prefix-*`) covers `label`.
fn window_matches(pattern: &str, label: &str) -> bool {
    match pattern.strip_suffix('*') {
        Some(prefix) => label.starts_with(prefix),
        None => pattern == label,
    }
}

#[test]
fn ac16_d_runner_capability_is_only_runner_windows_with_exactly_the_pinned_permissions() {
    let extra: Vec<&str> = CORE_PERMISSIONS
        .iter()
        .copied()
        .chain(["dialog:allow-open", "dialog:allow-save"])
        .collect();
    let perms = capability("runner", &["runner-*"]);
    assert_permissions("runner", &perms, RUNNER_COMMANDS, &extra);
    assert!(!perms.contains("allow-request-send"), "{perms:?}");
}

#[test]
fn ac16_d_default_capability_does_not_match_runner_windows() {
    let cap = read_json("capabilities/default.json");
    let label = "runner-01ARZ3NDEKTSV4RRFFQ69G5FAV";
    for pattern in cap["windows"].as_array().unwrap() {
        let pattern = pattern.as_str().unwrap();
        assert!(!window_matches(pattern, label), "default.json: {pattern}");
    }
}

#[test]
fn ac07_d_capability_files_are_every_window_kind() {
    let files: BTreeSet<String> = std::fs::read_dir(crate_dir().join("capabilities"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    let want = [
        "apidesign.json",
        "default.json",
        "extensions.json",
        "git.json",
        "loadtest.json",
        "runner.json",
        "settings.json",
        "workspaces.json",
    ];
    assert_eq!(
        files,
        BTreeSet::from(want.map(String::from)),
        "no other capability grants a window more"
    );
}

#[test]
fn ac16_i_default_capability_allows_every_new_runner_command() {
    let perms = capability("default", &["main", "workspace-*"]);
    for cmd in M5C_COMMANDS {
        let allow = format!("allow-{}", cmd.replace('_', "-"));
        assert!(perms.contains(&allow), "default.json lacks {allow}");
    }
}

#[test]
fn ac16_f_m5c_commands_have_the_contract_ts_signature() {
    assert_ts_signatures(M5C_SIGNATURES);
}

#[test]
fn ac16_f_m5c_ts_parameters_and_types_are_in_the_committed_bindings() {
    let committed = std::fs::read_to_string(crate_dir().join("../ui/src/lib/bindings.ts")).unwrap();
    for params in [
        "runStart: (runId: string, target: RunTarget, options: RunStartOptions, ",
        "runExport: (kind: ReportKind, path: string | null, ",
    ] {
        let ts = committed.replace("_Deserialize", "");
        assert!(ts.contains(params), "bindings.ts lacks `{params}`");
    }
    for cmd in M5C_COMMANDS {
        assert!(
            invoke_shape(&committed, cmd).is_some(),
            "bindings.ts lacks {cmd}"
        );
    }
    for ty in ["RunProgress", "RunPlan"] {
        assert!(
            committed.contains(&format!("export type {ty} "))
                || committed.contains(&format!("export type {ty}_Serialize ")),
            "bindings.ts lacks type {ty}"
        );
    }
}

#[test]
fn ac16_f_every_m5c_command_with_args_is_wired_into_the_invoke_handler() {
    assert_wired_into_invoke_handler(M5C_SIGNATURES);
}

/// Commands of M1/M1B (`settings_*`/`workspace_local_*` keep their names, new shapes).
const M1B_COMMANDS: &[&str] = &[
    "workspace_open",
    "workspace_create",
    "workspace_tree",
    "workspace_recent",
    "workspace_local_get",
    "workspace_local_set",
    "workspace_dirty",
    "workspace_relative_path",
    "workspace_file_size",
    "item_create",
    "item_rename",
    "item_delete",
    "item_restore",
    "item_duplicate",
    "item_move",
    "item_path",
    "item_reveal",
    "settings_explain",
    "settings_set_level",
    "request_get",
    "request_edit",
    "request_save",
    "request_discard",
    "request_resolve_conflict",
    "request_conflict_versions",
    "request_auto_headers",
    "request_bulk_to_text",
    "request_bulk_from_text",
    "request_format_body",
    "request_import_curl",
    "request_send",
    "request_cancel",
    "response_text",
    "response_bytes",
    "response_search",
    "response_save",
    "response_close",
    "settings_get",
    "settings_set",
    "app_info",
    "app_reveal_data_dir",
];

/// Commands added in M2.
const M2_COMMANDS: &[&str] = &[
    "window_open",
    "window_bootstrap",
    "window_detach",
    "window_ready",
    "window_close",
    "response_filter",
    "response_filter_text",
    "response_diff",
    "response_diff_page",
    "response_document_close",
    "response_transform_cancel",
    "example_save",
    "example_list",
    "example_rename",
    "example_delete",
    "example_open",
    "item_description",
    "item_set_description",
    "collection_docs",
    "console_list",
    "console_get",
    "console_clear",
    "console_copy",
    "app_open_link",
];

/// `(command, TS return type with `_Serialize` stripped, TS args object)` of every
/// command whose IPC shape is new or changed in M2; args are camelCase in JS.
const M2_SIGNATURES: &[(&str, &str, &str)] = &[
    ("settings_get", "SettingsSnapshot", "undefined"),
    (
        "settings_set",
        "SettingsSnapshot",
        "{ settings, expectedRevision }",
    ),
    ("workspace_local_get", "WindowLocalState", "undefined"),
    ("workspace_local_set", "null", "{ state }"),
    ("window_open", "WindowReceipt", "{ target }"),
    ("window_bootstrap", "WindowBootstrap", "undefined"),
    ("window_detach", "WindowReceipt", "{ tabId, draft }"),
    ("window_ready", "TabTransfer | null", "{ transferId }"),
    ("window_close", "null", "undefined"),
    (
        "response_filter",
        "TransformView | null",
        "{ job, source, spec }",
    ),
    (
        "response_filter_text",
        "TextPage",
        "{ document, start, count }",
    ),
    (
        "response_diff",
        "TransformView | null",
        "{ job, current, baseline, part }",
    ),
    (
        "response_diff_page",
        "DiffPage",
        "{ document, start, count }",
    ),
    ("response_document_close", "null", "{ document }"),
    ("response_transform_cancel", "boolean", "{ job }"),
    (
        "example_save",
        "ExampleSaved",
        "{ requestId, source, name, keepSensitive }",
    ),
    ("example_list", "ExampleSummary[]", "{ requestId }"),
    ("example_rename", "ExampleSummary", "{ id, name }"),
    ("example_open", "ResponseView", "{ viewId, id }"),
    ("item_description", "DescriptionView", "{ id }"),
    ("item_set_description", "DescriptionView", "{ id, value }"),
    ("collection_docs", "DocsPage", "{ id, cursor, count }"),
    ("console_list", "ConsoleSnapshot", "{ filter }"),
    ("console_get", "ConsoleEntry", "{ id }"),
    ("console_clear", "number", "undefined"),
    ("console_copy", "string", "{ ids }"),
    ("app_open_link", "null", "{ url }"),
];

/// Commands added in M3 (D21).
const M3_COMMANDS: &[&str] = &[
    "env_list",
    "env_select",
    "env_create",
    "env_save",
    "env_delete",
    "globals_set",
    "item_config_get",
    "item_config_set",
    "vars_context",
    "request_inherited_headers",
];

/// Same shape as `M2_SIGNATURES`, for every command new or changed in M3.
const M3_SIGNATURES: &[(&str, &str, &str)] = &[
    ("env_list", "EnvironmentSnapshot", "undefined"),
    ("env_select", "EnvironmentSnapshot", "{ id }"),
    (
        "env_create",
        "EnvironmentSnapshot",
        "{ name, expectedRevision }",
    ),
    (
        "env_save",
        "EnvironmentSnapshot",
        "{ environment, expectedRevision }",
    ),
    (
        "globals_set",
        "EnvironmentSnapshot",
        "{ variables, expectedRevision }",
    ),
    ("item_config_get", "ItemConfig", "{ id }"),
    ("vars_context", "VariableContext", "{ requestId }"),
    ("request_inherited_headers", "InheritedHeader[]", "{ id }"),
];

/// Commands added in M3B (AC-22.c).
const M3B_COMMANDS: &[&str] = &[
    "secret_set",
    "secret_reveal",
    "secret_unlock",
    "secret_extract",
    "auth_oauth2_authorize",
    "auth_oauth2_wait",
    "auth_oauth2_cancel",
    "auth_oauth2_token_get",
    "auth_oauth2_token_clear",
    "request_inherited_auth",
    "cookie_list",
    "cookie_set",
    "cookie_delete",
    "cookie_clear",
];

/// Same shape as `M2_SIGNATURES`, for every command new or changed in M3B. The
/// brief's Tauri contract states args only, so `ANY_RETURN` skips the return type;
/// `item_config_set` keeps the `ItemConfig` return frozen in M3.
const M3B_SIGNATURES: &[(&str, &str, &str)] = &[
    ("secret_set", ANY_RETURN, "{ scope, key, value }"),
    ("secret_reveal", ANY_RETURN, "{ scope, key }"),
    ("secret_unlock", ANY_RETURN, "{ passphrase }"),
    (
        "secret_extract",
        ANY_RETURN,
        "{ requestId, field, start, end, name, scope, expectedRevision }",
    ),
    ("request_inherited_auth", ANY_RETURN, "{ id }"),
    ("auth_oauth2_authorize", ANY_RETURN, "{ ownerId }"),
    ("auth_oauth2_wait", ANY_RETURN, "{ flowId }"),
    ("auth_oauth2_cancel", ANY_RETURN, "{ flowId }"),
    ("auth_oauth2_token_get", ANY_RETURN, "{ ownerId }"),
    ("auth_oauth2_token_clear", ANY_RETURN, "{ ownerId }"),
    ("cookie_list", ANY_RETURN, "undefined"),
    ("cookie_set", ANY_RETURN, "{ row, expectedRevision }"),
    (
        "cookie_delete",
        ANY_RETURN,
        "{ domain, path, name, expectedRevision }",
    ),
    ("cookie_clear", ANY_RETURN, "{ domain, expectedRevision }"),
    (
        "item_config_set",
        "ItemConfig",
        "{ id, variables, headers, auth, expectedRevision }",
    ),
];

/// Events added in M3B: `cookies://changed {revision}` to every window of the
/// workspace, `auth://<flow_id>` to the calling window (AC-22.c, D9).
const M3B_EVENTS: &[&str] = &["\"cookies://changed\"", "\"auth://"];

/// Commands added in M4 (AC-14.a); `request_export_snippet` replaces
/// `request_export_curl`.
const M4_COMMANDS: &[&str] = &[
    "request_export_snippet",
    "import_preview_paths",
    "import_preview_text",
    "import_commit",
    "collection_export",
];

/// Same shape as `M2_SIGNATURES`, for every command new in M4 (AC-14.a).
const M4_SIGNATURES: &[(&str, &str, &str)] = &[
    ("import_preview_paths", "ImportBatch", "{ paths }"),
    ("import_preview_text", "ImportBatch", "{ text }"),
    (
        "import_commit",
        "ImportReport",
        "{ id, parent, include, expectedVarsRevision }",
    ),
    ("collection_export", "ExportSaved", "{ id, format, path }"),
];

/// Commands added in M4R (Tauri commands of the redesign).
const M4R_COMMANDS: &[&str] = &[
    "env_restore",
    "example_restore",
    "workspace_reveal",
    "window_open_settings",
    "menu_set_bindings",
    "workspaces_list",
    "workspaces_info",
    "workspaces_rename",
    "workspaces_move",
    "workspaces_set_default_env",
    "workspaces_set_defaults",
    "workspaces_forget",
    "workspaces_relocate",
    "workspaces_trash",
    "workspaces_reveal",
    "workspaces_open",
    "window_open_workspaces",
    "env_duplicate",
    "env_usage",
    "env_set_local",
    "env_sources",
    "env_yaml",
    "cookies_import",
    "cookies_export",
    "workspaces_set_file_change",
    "git_available",
    "workspaces_set_reload",
];

/// Same shape as `M2_SIGNATURES`, for every command new or changed in M4R: deletes
/// return their receipt (undo + warnings) and have a restore; recent workspaces are
/// managed by path.
const M4R_SIGNATURES: &[(&str, &str, &str)] = &[
    ("env_delete", "EnvDeleteReceipt", "{ id, expectedRevision }"),
    ("env_restore", "EnvironmentSnapshot", "{ undo }"),
    ("example_delete", "ExampleDeleteReceipt", "{ id }"),
    ("example_restore", "ExampleSummary", "{ undo }"),
    ("workspace_reveal", "null", "undefined"),
    ("window_open_settings", "null", "{ section }"),
    ("menu_set_bindings", "null", "{ bindings }"),
    ("workspaces_list", "WorkspaceEntry[]", "undefined"),
    ("workspaces_info", "WorkspaceInfo", "{ path }"),
    ("workspaces_rename", "WorkspaceInfo", "{ path, name }"),
    ("workspaces_move", "WorkspaceInfo", "{ path, to }"),
    (
        "workspaces_set_default_env",
        "WorkspaceInfo",
        "{ path, env }",
    ),
    (
        "workspaces_set_defaults",
        "WorkspaceInfo",
        "{ path, settings }",
    ),
    ("workspaces_forget", "null", "{ path }"),
    ("workspaces_relocate", "WorkspaceEntry", "{ path, to }"),
    ("workspaces_trash", "null", "{ path }"),
    ("workspaces_reveal", "null", "{ path }"),
    ("workspaces_open", "null", "{ path }"),
    ("window_open_workspaces", "null", "{ path }"),
    ("env_duplicate", "Environment", "{ id }"),
    ("env_usage", "number", "{ id, name }"),
    (
        "env_set_local",
        "EnvironmentSnapshot",
        "{ envId, name, value }",
    ),
    ("env_sources", "EnvSources", "undefined"),
    ("env_yaml", "string", "{ id }"),
    ("cookies_import", "number", "{ path }"),
    ("cookies_export", "null", "{ path }"),
    (
        "workspaces_set_file_change",
        "WorkspaceInfo",
        "{ path, policy }",
    ),
    ("workspaces_set_reload", "WorkspaceInfo", "{ path, reload }"),
    (
        "request_send",
        "null",
        "{ tabId, id, promptAnswers, remember }",
    ),
    ("request_export_snippet", "Snippet", "{ id, lang, resolve }"),
    (
        "workspace_create",
        "WorkspaceSnapshot",
        "{ parent, name, template, git, gitignore }",
    ),
    ("git_available", "boolean", "undefined"),
];

/// Commands added in M4B (request history, data folder, main-window commands).
const M4B_COMMANDS: &[&str] = &[
    "history_list",
    "history_get",
    "history_view",
    "history_open",
    "history_save",
    "history_delete",
    "history_clear",
    "request_save_as",
    "app_data_dir_set",
    "app_data_dir_notice",
    "app_restart",
    "window_run_command",
    "window_has_main",
    "workspaces_history_clear",
];

/// Same shape as `M2_SIGNATURES`, for every command new in M4B.
const M4B_SIGNATURES: &[(&str, &str, &str)] = &[
    ("history_list", "HistoryPage", "{ query }"),
    ("history_get", "HistoryEntry", "{ id }"),
    ("history_view", "ResponseView | null", "{ viewId, id }"),
    ("history_open", "HistoryOpened", "{ viewId, id }"),
    ("history_save", "SavedAs", "{ id, parent, name }"),
    ("request_save_as", "SavedAs", "{ id, parent, name }"),
    ("history_delete", "number", "{ ids }"),
    ("history_clear", "number", "{ scope }"),
    (
        "app_data_dir_set",
        "PendingDataDir",
        "{ path, expectedRevision }",
    ),
    ("app_data_dir_notice", "DataDirNotice | null", "undefined"),
    ("app_restart", "null", "undefined"),
    ("window_run_command", "null", "{ command }"),
    ("window_has_main", "boolean", "undefined"),
    ("workspaces_history_clear", "number", "{ path }"),
];

/// Commands added in M5A: workspace trust and container scripts (AC-16.a).
const M5A_COMMANDS: &[&str] = &[
    "workspace_trust_get",
    "workspace_trust_set",
    "workspace_trust_roots",
    "item_scripts_set",
];

/// Same shape as `M2_SIGNATURES`, for every command new in M5A.
const M5A_SIGNATURES: &[(&str, &str, &str)] = &[
    ("workspace_trust_get", "WorkspaceTrust", "{ path }"),
    (
        "workspace_trust_set",
        "WorkspaceTrust",
        "{ decision, path }",
    ),
    ("workspace_trust_roots", "boolean[]", "{ roots }"),
    (
        "item_scripts_set",
        "ItemConfig",
        "{ id, scripts, expectedRevision }",
    ),
];

/// Event added in M4B: `history://changed` to every window.
const M4B_EVENTS: &[&str] = &["\"history://changed\""];

/// Commands removed by a later phase: gone from every registration place.
const REMOVED_COMMANDS: &[&str] = &["request_export_curl"];

/// Return-type placeholder in a signature table: only the args are checked.
const ANY_RETURN: &str = "_";

/// Types that only travel in events must still be exported to TypeScript.
const EVENT_TYPES: &[&str] = &[
    "ConsoleChanged",
    "SettingsSnapshot",
    "TabDetached",
    "ResponseEvent",
    "WorkspaceEvent",
    "HistoryChanged",
];

fn all_commands() -> BTreeSet<&'static str> {
    M1B_COMMANDS
        .iter()
        .chain(M2_COMMANDS)
        .chain(M3_COMMANDS)
        .chain(M3B_COMMANDS)
        .chain(M4_COMMANDS)
        .chain(M4R_COMMANDS)
        .chain(M4B_COMMANDS)
        .chain(M5A_COMMANDS)
        .chain(M5C_COMMANDS)
        .chain(M6B_COMMANDS)
        .chain(M7A_COMMANDS)
        .chain(M7B_COMMANDS)
        .chain(M8A_COMMANDS)
        .chain(M8B_COMMANDS)
        .chain(M9A_COMMANDS)
        .chain(M9B_COMMANDS)
        .chain(M10_COMMANDS)
        .chain(M11A_COMMANDS)
        .chain(M11B_COMMANDS)
        .chain(M12A_COMMANDS)
        .chain(M12B_COMMANDS)
        .chain(M12C_COMMANDS)
        .chain(M13_COMMANDS)
        .copied()
        .collect()
}

/// Commands the main windows may call: all but the M6B, spec, mock, Git, theme and
/// template ones only the LoadTest, API Design, Git and Extensions windows use.
fn main_window_commands() -> Vec<&'static str> {
    all_commands()
        .into_iter()
        .filter(|c| !M6B_COMMANDS.contains(c) || M6B_MAIN_COMMANDS.contains(c))
        .filter(|c| !M9A_COMMANDS.contains(c) || M9A_MAIN_COMMANDS.contains(c))
        .filter(|c| !M9B_COMMANDS.contains(c))
        .filter(|c| !M10_COMMANDS.contains(c) || M10_MAIN_COMMANDS.contains(c))
        .filter(|c| !M11A_COMMANDS.contains(c) || M11A_MAIN_COMMANDS.contains(c))
        .filter(|c| !M11B_COMMANDS.contains(c) || M11B_MAIN_COMMANDS.contains(c))
        .collect()
}

const CSP: &str = "default-src 'self'; img-src 'self' blob: data:; media-src 'self' blob:; frame-src 'self' blob:; object-src 'none'; style-src 'self' 'unsafe-inline'; connect-src ipc: http://ipc.localhost; script-src 'self'";

const MAX_BODY_LINES: usize = 20;

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read_json(rel: &str) -> Value {
    serde_json::from_str(&std::fs::read_to_string(crate_dir().join(rel)).unwrap()).unwrap()
}

/// `(name, body line count)` of every `#[tauri::command]` fn in `src/commands/`.
fn declared_commands() -> Vec<(String, usize)> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(crate_dir().join("src/commands")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "rs") {
            commands_in(&path, &mut found);
        }
    }
    found
}

fn commands_in(path: &Path, found: &mut Vec<(String, usize)>) {
    let src = std::fs::read_to_string(path).unwrap();
    let mut rest = src.as_str();
    while let Some(at) = rest.find("#[tauri::command") {
        let Some((name, body, tail)) = parse_command(&rest[at..]) else {
            panic!(
                "{}: cannot parse the command fn after `#[tauri::command`",
                path.display()
            );
        };
        found.push((name, body));
        rest = tail;
    }
}

/// Name, body line count and the source after the first fn following `src`
/// (attributes, visibility, `async` may sit between the attribute and `fn`).
fn parse_command(src: &str) -> Option<(String, usize, &str)> {
    let sig = &src[keyword_at(src, "fn")?..];
    let name: String = sig[2..]
        .trim_start()
        .chars()
        .take_while(|c| c.is_alphanumeric() || *c == '_')
        .collect();
    let open = sig.find('{')?;
    let close = open + matching_brace(&sig[open..])?;
    let body_lines = sig[open..close].matches('\n').count().saturating_sub(1);
    Some((name, body_lines, &sig[close + 1..]))
}

/// Byte offset of the first standalone keyword `kw` followed by whitespace.
fn keyword_at(src: &str, kw: &str) -> Option<usize> {
    let b = src.as_bytes();
    let ident = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    src.match_indices(kw).map(|(i, _)| i).find(|&i| {
        (i == 0 || !ident(b[i - 1])) && b.get(i + kw.len()).is_some_and(|c| c.is_ascii_whitespace())
    })
}

/// Offset of the `}` closing the `{` at the start of `s`, skipping braces in
/// string/char literals and comments.
fn matching_brace(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    let mut depth = 0usize;
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'{' => depth += 1,
            b'}' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(i);
                }
            }
            b'"' => i = string_end(b, i)?,
            b'/' if b.get(i + 1) == Some(&b'/') => {
                i = s[i..].find('\n').map_or(b.len(), |n| i + n);
            }
            b'/' if b.get(i + 1) == Some(&b'*') => i = i + s[i..].find("*/")? + 1,
            b'\'' if b.get(i + 2) == Some(&b'\'') => i += 2,
            b'\'' if b.get(i + 1) == Some(&b'\\') => i = i + 3 + s.get(i + 3..)?.find('\'')?,
            _ => {}
        }
        i += 1;
    }
    None
}

/// Offset of the `"` closing the string literal opened at `start`.
fn string_end(b: &[u8], start: usize) -> Option<usize> {
    let mut i = start + 1;
    while i < b.len() {
        match b[i] {
            b'\\' => i += 1,
            b'"' => return Some(i),
            _ => {}
        }
        i += 1;
    }
    None
}

fn is_command_name(name: &str) -> bool {
    let Some((domain, rest)) = name.split_once('_') else {
        return false;
    };
    !domain.is_empty()
        && domain.chars().all(|c| c.is_ascii_lowercase())
        && !rest.is_empty()
        && rest
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

#[test]
fn commands_are_exactly_the_contract_list() {
    let names: Vec<String> = declared_commands().into_iter().map(|(n, _)| n).collect();
    let unique: BTreeSet<&str> = names.iter().map(String::as_str).collect();
    assert_eq!(unique.len(), names.len(), "duplicate command: {names:?}");
    assert_eq!(unique, all_commands());
}

/// The string literals of `const COMMANDS: &[&str] = &[ … ];` in `build.rs`.
fn build_rs_commands() -> Vec<String> {
    let src = std::fs::read_to_string(crate_dir().join("build.rs")).unwrap();
    let start = src
        .find("const COMMANDS")
        .expect("build.rs declares COMMANDS");
    let list = &src[start..];
    let list = &list[list.find("&[").unwrap()..list.find("];").unwrap()];
    list.split('"')
        .skip(1)
        .step_by(2)
        .map(str::to_owned)
        .collect()
}

#[test]
fn ac26_e_build_rs_commands_are_exactly_the_contract_list() {
    let names = build_rs_commands();
    let unique: BTreeSet<&str> = names.iter().map(String::as_str).collect();
    assert_eq!(unique.len(), names.len(), "duplicate command: {names:?}");
    assert_eq!(unique, all_commands());
}

/// TypeScript generated from `specta_builder` right now.
fn generated_bindings() -> String {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bindings.ts");
    sendrook_app::specta_builder::<tauri::Wry>()
        .export(specta_typescript::Typescript::default(), &path)
        .unwrap();
    std::fs::read_to_string(path).unwrap()
}

/// `(return type as generated, args)` of the `__TAURI_INVOKE` call for `cmd`.
/// The invoke options argument is the last one on the line; specta renames it
/// (`_options`) when a command has its own `options` parameter.
fn invoke_shape(ts: &str, cmd: &str) -> Option<(String, String)> {
    let call = format!(">(\"{cmd}\", ");
    let at = ts.find(&call)?;
    let line_start = ts[..at].rfind('\n').map_or(0, |i| i + 1);
    let generic = "__TAURI_INVOKE<";
    let ret_at = line_start + ts[line_start..at].find(generic)? + generic.len();
    let ret = ts[ret_at..at].to_owned();
    let rest = &ts[at + call.len()..];
    let line = &rest[..rest.find('\n').unwrap_or(rest.len())];
    let (args, _) = line.rsplit_once(", ")?;
    Some((ret, args.to_owned()))
}

#[test]
fn ac26_e_specta_builder_registers_every_command() {
    let ts = generated_bindings();
    let missing: Vec<&str> = all_commands()
        .into_iter()
        .filter(|c| invoke_shape(&ts, c).is_none())
        .collect();
    assert!(missing.is_empty(), "not in specta_builder: {missing:?}");
}

/// A pinned return type naming `_Serialize` is compared verbatim; any other pin is
/// compared with `_Serialize` stripped from the generated type.
fn assert_ts_signatures(signatures: &[(&str, &str, &str)]) {
    let ts = generated_bindings();
    for (cmd, ret, args) in signatures {
        let shape = invoke_shape(&ts, cmd);
        let shape = shape.map(|(r, a)| {
            (
                if *ret == ANY_RETURN {
                    (*ret).to_owned()
                } else if ret.contains("_Serialize") {
                    r
                } else {
                    r.replace("_Serialize", "")
                },
                a,
            )
        });
        assert_eq!(
            shape,
            Some(((*ret).to_owned(), (*args).to_owned())),
            "{cmd}"
        );
    }
}

#[test]
fn ac26_e_new_and_changed_commands_have_the_contract_ts_signature() {
    assert_ts_signatures(M2_SIGNATURES);
}

#[test]
fn ac18_a_m3_new_and_changed_commands_have_the_contract_ts_signature() {
    assert_ts_signatures(M3_SIGNATURES);
}

#[test]
fn ac22_c_m3b_new_and_changed_commands_have_the_contract_ts_signature() {
    assert_ts_signatures(M3B_SIGNATURES);
}

#[test]
fn ac14_a_m4_new_commands_have_the_contract_ts_signature() {
    assert_ts_signatures(M4_SIGNATURES);
}

#[test]
fn ac08_h_m4r_new_and_changed_commands_have_the_contract_ts_signature() {
    assert_ts_signatures(M4R_SIGNATURES);
}

#[test]
fn ac13_a_m4b_new_commands_have_the_contract_ts_signature() {
    assert_ts_signatures(M4B_SIGNATURES);
}

#[test]
fn ac16_a_m5a_new_commands_have_the_contract_ts_signature() {
    assert_ts_signatures(M5A_SIGNATURES);
}

#[test]
fn ac14_a_removed_commands_are_gone_from_bindings_and_build_rs() {
    let ts = generated_bindings();
    let build = build_rs_commands();
    for cmd in REMOVED_COMMANDS {
        assert!(invoke_shape(&ts, cmd).is_none(), "{cmd} still in bindings");
        assert!(!build.iter().any(|c| c == cmd), "{cmd} still in build.rs");
    }
}

/// Concatenated source of every `.rs` file under `dir`.
fn rust_sources(dir: &Path, out: &mut String) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push_str(&std::fs::read_to_string(&path).unwrap());
        }
    }
}

#[test]
fn ac22_c_m3b_event_names_are_emitted_by_the_app() {
    let mut src = String::new();
    rust_sources(&crate_dir().join("src"), &mut src);
    for event in M3B_EVENTS {
        assert!(src.contains(event), "no {event} event in src/");
    }
}

#[test]
fn ac13_d_m4b_event_names_are_emitted_by_the_app() {
    let mut src = String::new();
    rust_sources(&crate_dir().join("src"), &mut src);
    for event in M4B_EVENTS {
        assert!(src.contains(event), "no {event} event in src/");
    }
}

#[test]
fn ac26_e_event_only_types_are_exported() {
    let ts = generated_bindings();
    for ty in EVENT_TYPES {
        assert!(
            ts.contains(&format!("export type {ty} "))
                || ts.contains(&format!("export type {ty}_Serialize ")),
            "{ty} not exported"
        );
    }
}

#[test]
fn ac26_e_committed_bindings_carry_every_command() {
    let committed = std::fs::read_to_string(crate_dir().join("../ui/src/lib/bindings.ts")).unwrap();
    let missing: Vec<&str> = all_commands()
        .into_iter()
        .filter(|c| invoke_shape(&committed, c).is_none())
        .collect();
    assert!(missing.is_empty(), "stale bindings.ts, missing {missing:?}");
}

#[test]
fn ac26_e_committed_bindings_equal_the_generated_bindings() {
    let committed = std::fs::read_to_string(crate_dir().join("../ui/src/lib/bindings.ts")).unwrap();
    assert_eq!(
        committed.replace("\r\n", "\n"),
        generated_bindings().replace("\r\n", "\n"),
        "bindings.ts is stale: run UPDATE_BINDINGS=1 cargo test -p sendrook-app --test it bindings::"
    );
}

/// Every command of `signatures` with args reaches the invoke handler: args of the
/// wrong type fail deserialization ("invalid args"), never "not found"/"not allowed",
/// and no command body runs. Zero-arg commands are covered by the specta list check.
fn assert_wired_into_invoke_handler(signatures: &[(&str, &str, &str)]) {
    for (cmd, _, args) in signatures {
        let names: Vec<&str> = args
            .trim_matches(|c| c == '{' || c == '}' || c == ' ')
            .split(", ")
            .filter(|n| !n.is_empty() && *n != "undefined")
            .collect();
        if names.is_empty() {
            continue;
        }
        let wrong: Map<String, Value> = names
            .iter()
            .map(|n| ((*n).to_owned(), Value::Bool(true)))
            .collect();
        let err = invoke(cmd, Value::Object(wrong)).expect_err(cmd);
        let text = err.to_string();
        assert!(text.contains("invalid args"), "{cmd}: {text}");
    }
}

#[test]
fn ac26_e_every_command_with_args_is_wired_into_the_invoke_handler() {
    assert_wired_into_invoke_handler(M2_SIGNATURES);
}

#[test]
fn ac18_a_every_m3_command_with_args_is_wired_into_the_invoke_handler() {
    assert_wired_into_invoke_handler(M3_SIGNATURES);
}

#[test]
fn ac22_c_every_m3b_command_with_args_is_wired_into_the_invoke_handler() {
    assert_wired_into_invoke_handler(M3B_SIGNATURES);
}

#[test]
fn ac14_a_every_m4_command_with_args_is_wired_into_the_invoke_handler() {
    assert_wired_into_invoke_handler(M4_SIGNATURES);
}

#[test]
fn ac08_h_every_m4r_command_with_args_is_wired_into_the_invoke_handler() {
    assert_wired_into_invoke_handler(M4R_SIGNATURES);
}

#[test]
fn ac13_a_every_m4b_command_with_args_is_wired_into_the_invoke_handler() {
    assert_wired_into_invoke_handler(M4B_SIGNATURES);
}

#[test]
fn ac16_a_every_m5a_command_with_args_is_wired_into_the_invoke_handler() {
    assert_wired_into_invoke_handler(M5A_SIGNATURES);
}

#[test]
fn command_names_are_domain_verb_and_bodies_are_thin() {
    for (name, body) in declared_commands() {
        assert!(is_command_name(&name), "{name} is not <domain>_<verb>");
        assert!(body <= MAX_BODY_LINES, "{name} body has {body} lines");
    }
}

/// Permissions of `capabilities/<id>.json`, after checking its identifier, its window
/// labels, that it has no remote access and no duplicate.
fn capability(id: &str, windows: &[&str]) -> BTreeSet<String> {
    let cap = read_json(&format!("capabilities/{id}.json"));
    assert_eq!(cap["identifier"], id);
    assert_eq!(cap["windows"], json!(windows));
    assert!(cap.get("remote").is_none(), "no remote access: {cap}");
    let perms: Vec<String> = cap["permissions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p.as_str().unwrap().to_owned())
        .collect();
    let unique: BTreeSet<String> = perms.iter().cloned().collect();
    assert_eq!(unique.len(), perms.len(), "duplicate permission: {perms:?}");
    unique
}

/// Asserts `actual` is exactly `commands` (as `allow-*`) plus the plugin/core `extra`.
fn assert_permissions(id: &str, actual: &BTreeSet<String>, commands: &[&str], extra: &[&str]) {
    let expected: BTreeSet<String> = commands
        .iter()
        .map(|c| format!("allow-{}", c.replace('_', "-")))
        .chain(extra.iter().map(|p| (*p).to_owned()))
        .collect();
    let missing: Vec<&String> = expected.difference(actual).collect();
    let surplus: Vec<&String> = actual.difference(&expected).collect();
    assert!(
        missing.is_empty() && surplus.is_empty(),
        "{id}: permission set differs: missing {missing:?}, extra {surplus:?}"
    );
}

/// Core permissions every window has: events, dragging the title bar, showing itself.
const CORE_PERMISSIONS: &[&str] = &[
    "core:default",
    "core:event:default",
    "core:window:allow-start-dragging",
    "core:window:allow-show",
];

#[test]
fn ac26_d_capability_allows_exactly_the_commands_core_dialog_and_window_permissions() {
    let perms = capability("default", &["main", "workspace-*"]);
    let all = main_window_commands();
    let extra: Vec<&str> = CORE_PERMISSIONS
        .iter()
        .copied()
        .chain(["dialog:allow-open", "dialog:allow-save"])
        .collect();
    assert_permissions("default", &perms, &all, &extra);
    assert!(
        perms
            .iter()
            .all(|p| !p.starts_with("fs:") && !p.starts_with("shell:")),
        "{perms:?}"
    );
    assert!(
        !perms.contains("core:webview:allow-create-webview-window"),
        "{perms:?}"
    );
}

#[test]
fn the_settings_and_workspaces_windows_have_only_the_commands_they_use() {
    let extra: Vec<&str> = CORE_PERMISSIONS
        .iter()
        .copied()
        .chain(["dialog:allow-open"])
        .collect();
    assert_permissions(
        "settings",
        &capability("settings", &["settings"]),
        &[
            "app_info",
            "app_reveal_data_dir",
            "settings_get",
            "settings_set",
            "secret_set",
            "app_data_dir_set",
            "app_restart",
            "history_clear",
            "window_run_command",
            "window_has_main",
            "theme_list",
            "window_open_extensions",
            "ai_key_state",
            "ai_models",
            "ai_test_connection",
            "mcp_server_status",
            "mcp_server_token",
            "mcp_server_token_reset",
        ],
        &extra,
    );
    let mut workspaces: Vec<&str> = all_commands()
        .into_iter()
        .filter(|c| c.starts_with("workspaces_"))
        .collect();
    // Workspace Settings shows and changes the trust of a workspace (AC-16, AC-23).
    workspaces.extend([
        "app_info",
        "settings_get",
        "workspace_trust_get",
        "workspace_trust_set",
        "workspace_trust_roots",
    ]);
    assert_permissions(
        "workspaces",
        &capability("workspaces", &["workspaces"]),
        &workspaces,
        &extra,
    );
}

#[test]
fn csp_is_the_contract_string() {
    assert_eq!(read_json("tauri.conf.json")["app"]["security"]["csp"], CSP);
}

/// The single `main` window of a config file; panics unless `app.windows` has exactly one entry.
fn only_window(conf: &Value) -> &Value {
    let windows = conf["app"]["windows"]
        .as_array()
        .expect("app.windows is an array");
    assert_eq!(windows.len(), 1, "expected exactly one window: {windows:?}");
    &windows[0]
}

#[test]
fn base_config_enables_private_api_and_starts_hidden_opaque_window() {
    let conf = read_json("tauri.conf.json");
    assert_eq!(conf["app"]["macOSPrivateApi"], json!(true));
    let win = only_window(&conf);
    assert_eq!(win["label"], "main");
    assert_eq!(win["visible"], json!(false));
    for key in ["transparent", "windowEffects", "titleBarStyle"] {
        assert!(
            win.get(key).is_none(),
            "base window must not set {key}: {win}"
        );
    }
}

#[test]
fn macos_config_repeats_the_full_main_window_with_overlay_titlebar_and_vibrancy() {
    let path = crate_dir().join("tauri.macos.conf.json");
    assert!(path.is_file(), "missing {}", path.display());
    let conf = read_json("tauri.macos.conf.json");
    let win = only_window(&conf);
    // The platform file replaces the whole windows array, so the base fields must be repeated.
    assert_eq!(win["label"], "main");
    assert_eq!(win["title"], "Sendrook");
    assert_eq!(win["width"], json!(1280));
    assert_eq!(win["height"], json!(800));
    assert_eq!(win["minWidth"], json!(800));
    assert_eq!(win["minHeight"], json!(500));
    assert_eq!(win["decorations"], json!(true));
    assert_eq!(win["titleBarStyle"], "Overlay");
    assert_eq!(win["hiddenTitle"], json!(true));
    let pos = &win["trafficLightPosition"];
    for axis in ["x", "y"] {
        let v = pos[axis]
            .as_f64()
            .unwrap_or_else(|| panic!("trafficLightPosition.{axis} is not a number: {pos}"));
        assert!(v > 0.0, "trafficLightPosition.{axis} must be positive: {v}");
    }
    assert_eq!(win["transparent"], json!(true));
    assert_eq!(win["backgroundColor"], "#00000000");
    assert_eq!(
        win["windowEffects"],
        json!({ "effects": ["sidebar"], "state": "followsWindowActiveState" })
    );
    assert_eq!(win["visible"], json!(false));
}

/// The value of `name = …` inside the `[section]` table of a TOML manifest (whitespace stripped).
fn manifest_entry(manifest: &Path, section: &str, name: &str) -> Option<String> {
    let src = std::fs::read_to_string(manifest).unwrap();
    let header = format!("[{section}]");
    let mut inside = false;
    for line in src.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            inside = line == header;
            continue;
        }
        if !inside {
            continue;
        }
        if let Some((key, value)) = line.split_once('=')
            && key.trim() == name
        {
            return Some(value.chars().filter(|c| !c.is_whitespace()).collect());
        }
    }
    None
}

#[test]
fn app_crate_enables_macos_private_api_on_its_own_tauri_dependency() {
    let app = manifest_entry(&crate_dir().join("Cargo.toml"), "dependencies", "tauri");
    assert_eq!(
        app.as_deref(),
        Some(r#"{workspace=true,features=["macos-private-api"]}"#)
    );
    let root = crate_dir().join("../../Cargo.toml");
    let workspace =
        manifest_entry(&root, "workspace.dependencies", "tauri").expect("workspace declares tauri");
    assert!(
        !workspace.contains("macos-private-api"),
        "workspace tauri must not enable macos-private-api: {workspace}"
    );
}

fn test_app() -> (tempfile::TempDir, sendrook_app::ReleaseOnDrop<MockRuntime>) {
    let data = tempfile::tempdir().unwrap();
    let options = AppOptions {
        data_dir: data.path().to_path_buf(),
        transform_worker: None,
        secret_stores: sendrook_test_support::memory_stores(),
        mcp: sendrook_app::McpAppOptions::new(std::sync::Arc::new(
            sendrook_storage::MemoryStore::default(),
        )),
    };
    let app = sendrook_app::build_app(mock_builder(), options)
        .build(mock_context(noop_assets()))
        .map(sendrook_app::ReleaseOnDrop)
        .unwrap();
    (data, app)
}

fn invoke_on(webview: &WebviewWindow<MockRuntime>, cmd: &str, args: Value) -> Result<Value, Value> {
    let request = InvokeRequest {
        cmd: cmd.into(),
        callback: tauri::ipc::CallbackFn(0),
        error: tauri::ipc::CallbackFn(1),
        url: LOCAL_ORIGIN.parse().unwrap(),
        body: tauri::ipc::InvokeBody::Json(args),
        headers: Default::default(),
        invoke_key: INVOKE_KEY.to_owned(),
    };
    get_ipc_response(webview, request).map(|b| b.deserialize::<Value>().unwrap())
}

fn invoke(cmd: &str, args: Value) -> Result<Value, Value> {
    let (_data, app) = test_app();
    let webview = tauri::WebviewWindowBuilder::new(&*app, "main", Default::default())
        .build()
        .unwrap();
    invoke_on(&webview, cmd, args)
}

#[test]
fn error_is_code_message_detail_from_engine_args() {
    let err = invoke("workspace_open", json!({ "path": "/nope" })).unwrap_err();
    let keys: BTreeSet<&str> = err
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(keys, BTreeSet::from(["code", "message", "detail"]));
    assert_eq!(err["code"], "workspace.not_found");
    assert!(err["message"].is_string(), "{err}");
    assert_eq!(err["detail"], json!({ "path": "/nope" }));
}

const SOME_ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAV";

#[test]
fn request_send_rejects_tab_id_outside_charset() {
    for tab in ["a/b", "", "a b"] {
        let args = json!({ "tabId": tab, "id": SOME_ID, "promptAnswers": {}, "remember": false });
        let err = invoke("request_send", args).unwrap_err();
        assert_eq!(err["code"], "engine.invalid_tab", "{tab:?}: {err}");
        assert_eq!(err["detail"], json!({ "tab": tab }));
    }
}

#[test]
fn request_send_accepts_ulid_and_charset_tab_ids() {
    for tab in [SOME_ID, "tab_1-A"] {
        let args = json!({ "tabId": tab, "id": SOME_ID, "promptAnswers": {}, "remember": false });
        if let Err(err) = invoke("request_send", args) {
            assert_ne!(err["code"], "engine.invalid_tab", "{tab:?}");
        }
    }
}

/// The command half of the clause: `workspace_reveal` exists (contract list and
/// signature above) and needs a workspace; with one it opens the root in the OS file
/// manager, which a test cannot observe. The `ws-reveal` button is the switcher's.
#[test]
fn ac16_e_workspace_reveal_without_a_workspace_is_no_workspace() {
    let err = invoke("workspace_reveal", json!({})).unwrap_err();
    assert_eq!(err["code"], "engine.no_workspace", "{err}");
}

/// Source of the body of the first `fn name(` in `src`.
fn fn_body<'a>(src: &'a str, name: &str) -> &'a str {
    let at = src
        .find(&format!("fn {name}("))
        .unwrap_or_else(|| panic!("no fn {name}"));
    let open = at + src[at..].find('{').unwrap();
    &src[open..=open + matching_brace(&src[open..]).unwrap()]
}

/// The real Trash cannot be touched by a test, so the startup wiring is read from
/// `run`: the app's engines get an `OsTrash` through `Engine::with_trash`, while
/// `build_app` (what tests build) stays without a bin.
#[test]
fn ac08_l_the_app_attaches_the_os_trash_at_startup() {
    let src = std::fs::read_to_string(crate_dir().join("src/lib.rs")).unwrap();
    assert!(
        fn_body(&src, "run").contains("OsTrash"),
        "run() never attaches OsTrash"
    );
    assert!(
        src.contains(".with_trash("),
        "lib.rs never calls Engine::with_trash"
    );
}

#[test]
fn ac08_h_trash_unavailable_is_a_warning_code_with_en_and_vi_messages() {
    let code = "workspace.trash_unavailable";
    assert!(sendrook_engine::WARNING_CODES.contains(&code));
    for lang in ["en", "vi"] {
        let ftl = crate_dir().join(format!("../../locales/{lang}/errors.ftl"));
        let ftl = std::fs::read_to_string(ftl).unwrap();
        let key = "workspace-trash_unavailable =";
        assert!(ftl.lines().any(|l| l.starts_with(key)), "{lang}: no {key}");
    }
}

/// Origin of the app's own pages: Tauri serves them from `http://tauri.localhost` on
/// Windows, and the capabilities grant commands only to that origin there.
#[cfg(any(windows, target_os = "android"))]
const LOCAL_ORIGIN: &str = "http://tauri.localhost";
#[cfg(not(any(windows, target_os = "android")))]
const LOCAL_ORIGIN: &str = "tauri://localhost";
