//! MCP server error codes, a module of the existing `i18n_codes` binary:
//! `ERROR_CODES` / `WARNING_CODES` membership, `EngineError::McpServer*` code and args,
//! and the `errors.ftl` sentences in en and vi.
//!
//! Checks:
//! - every code is in `ERROR_CODES` once and never in `WARNING_CODES`
//! - every variant answers its code and exactly its args (numbers as decimal text)
//! - en key = the contract sentence; vi has the key, differs from en; no em dash
//! - the notify keys of `assistant.ftl` and the `cli-mcp-*` keys of
//!   `cli.ftl` have the contract sentence in en and a translation in vi (a value that is
//!   only a proper name may stay), no em dash

use std::collections::BTreeSet;

use sendrook_engine::{ERROR_CODES, EngineError, WARNING_CODES};

use super::{errors_ftl, sentence, variables};

/// MCP server error codes, their arguments and the exact English sentence.
const MCP_SERVER_CODES: &[(&str, &[&str], &str)] = &[
    (
        "mcp_server.port_in_use",
        &["port"],
        "Port { $port } is already in use. Pick another port for the MCP server.",
    ),
    (
        "mcp_server.bind_failed",
        &["port", "reason"],
        "The MCP server could not listen on port { $port }: { $reason }",
    ),
    (
        "mcp_server.port_invalid",
        &["port"],
        "Port { $port } can't be used. Pick a port from 1024 to 65535.",
    ),
    (
        "mcp_server.token_unavailable",
        &[],
        "No system keychain is available, so the MCP server can't keep its access token.",
    ),
    (
        "mcp_server.token_rejected",
        &[],
        "Sendrook rejected the access token. Copy the current token from Settings, Assistant.",
    ),
    (
        "mcp_server.app_unreachable",
        &["port"],
        "The Sendrook app isn't reachable on port { $port }.",
    ),
    (
        "mcp_server.permission_denied",
        &["request"],
        "You denied sending { $request }.",
    ),
    (
        "mcp_server.permission_timeout",
        &["request", "seconds"],
        "Nobody answered the request to send { $request } within { $seconds } seconds.",
    ),
    (
        "mcp_server.permission_unavailable",
        &[],
        "Sending needs an open Sendrook window to ask you first.",
    ),
    (
        "mcp_server.busy",
        &[],
        "Too many sends are waiting for your answer. Try again later.",
    ),
    (
        "mcp_server.kind_unsupported",
        &["kind"],
        "Requests of kind { $kind } can't be read or sent through the MCP server.",
    ),
    (
        "mcp_server.not_found",
        &["id"],
        "Nothing found for { $id }.",
    ),
    (
        "mcp_server.invalid_arguments",
        &["detail"],
        "Invalid arguments: { $detail }",
    ),
];

/// A variant with sample fields, its code and the args it must answer.
type Case = (EngineError, &'static str, Vec<(&'static str, &'static str)>);

/// Every `EngineError::McpServer*` variant with sample fields.
fn mcp_server_errors() -> Vec<Case> {
    use sendrook_engine::EngineError as E;
    vec![
        (
            E::McpServerPortInUse { port: 7731 },
            "mcp_server.port_in_use",
            vec![("port", "7731")],
        ),
        (
            E::McpServerBindFailed {
                port: 7800,
                reason: "denied".into(),
            },
            "mcp_server.bind_failed",
            vec![("port", "7800"), ("reason", "denied")],
        ),
        (
            E::McpServerPortInvalid { port: 80 },
            "mcp_server.port_invalid",
            vec![("port", "80")],
        ),
        (
            E::McpServerTokenUnavailable,
            "mcp_server.token_unavailable",
            vec![],
        ),
        (
            E::McpServerTokenRejected,
            "mcp_server.token_rejected",
            vec![],
        ),
        (
            E::McpServerAppUnreachable { port: 7731 },
            "mcp_server.app_unreachable",
            vec![("port", "7731")],
        ),
        (
            E::McpServerPermissionDenied {
                request: "Create order".into(),
            },
            "mcp_server.permission_denied",
            vec![("request", "Create order")],
        ),
        (
            E::McpServerPermissionTimeout {
                request: "Create order".into(),
                seconds: 45,
            },
            "mcp_server.permission_timeout",
            vec![("request", "Create order"), ("seconds", "45")],
        ),
        (
            E::McpServerPermissionUnavailable,
            "mcp_server.permission_unavailable",
            vec![],
        ),
        (E::McpServerBusy, "mcp_server.busy", vec![]),
        (
            E::McpServerKindUnsupported {
                kind: "websocket".into(),
            },
            "mcp_server.kind_unsupported",
            vec![("kind", "websocket")],
        ),
        (
            E::McpServerNotFound {
                id: "01J00000000000000000000000".into(),
            },
            "mcp_server.not_found",
            vec![("id", "01J00000000000000000000000")],
        ),
        (
            E::McpServerInvalidArguments {
                detail: "workspace".into(),
            },
            "mcp_server.invalid_arguments",
            vec![("detail", "workspace")],
        ),
    ]
}

fn stated(code: &str) -> &'static [&'static str] {
    MCP_SERVER_CODES
        .iter()
        .find(|(c, _, _)| *c == code)
        .map(|(_, names, _)| *names)
        .unwrap_or_else(|| panic!("unexpected code {code}"))
}

// ---- every code registered once, as an error ----

#[test]
fn ac02_a_mcp_server_codes_are_errors_and_never_warnings() {
    assert_eq!(MCP_SERVER_CODES.len(), 13);
    for (code, _, _) in MCP_SERVER_CODES {
        assert!(ERROR_CODES.contains(code), "ERROR_CODES lacks {code}");
    }
    let warnings: Vec<&str> = WARNING_CODES
        .iter()
        .copied()
        .filter(|code| code.starts_with("mcp_server."))
        .collect();
    assert!(warnings.is_empty(), "mcp_server warnings: {warnings:?}");
}

#[test]
fn ac02_a_mcp_server_codes_are_listed_once() {
    let listed: Vec<&str> = ERROR_CODES
        .iter()
        .copied()
        .filter(|code| code.starts_with("mcp_server."))
        .collect();
    let unique: BTreeSet<&str> = listed.iter().copied().collect();
    assert_eq!(listed.len(), unique.len(), "duplicates in {listed:?}");
}

// ---- every variant's code and args ----

#[test]
fn ac02_b_every_mcp_server_variant_has_its_code_and_args() {
    let mut seen = BTreeSet::new();
    for (error, code, expected) in mcp_server_errors() {
        assert_eq!(error.code(), code);
        assert!(seen.insert(code), "{code} returned twice");
        let args = error.args();
        assert_eq!(
            args.keys().map(String::as_str).collect::<BTreeSet<_>>(),
            stated(code).iter().copied().collect::<BTreeSet<_>>(),
            "{code} args"
        );
        for (key, value) in expected {
            assert_eq!(
                args.get(key).map(String::as_str),
                Some(value),
                "{code} {key}: {args:?}"
            );
        }
    }
    assert_eq!(seen.len(), MCP_SERVER_CODES.len());
}

#[test]
fn ac02_b_port_in_use_answers_its_port_as_text() {
    let error = EngineError::McpServerPortInUse { port: 7731 };
    assert_eq!(error.code(), "mcp_server.port_in_use");
    let args = error.args();
    assert_eq!(args.len(), 1, "{args:?}");
    assert_eq!(args.get("port").map(String::as_str), Some("7731"));
}

/// `locales/<lang>/<file>`.
fn ftl(lang: &str, file: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../locales")
        .join(lang)
        .join(file);
    std::fs::read_to_string(path).unwrap()
}

/// The value of message `key` in `source`; empty when absent.
fn value<'s>(source: &'s str, key: &str) -> &'s str {
    source
        .lines()
        .filter_map(|line| line.split_once('='))
        .find(|(id, _)| id.trim() == key)
        .map(|(_, v)| v.trim())
        .unwrap_or_default()
}

/// File, key, English value, and whether vi must differ (`false` for a proper name).
const FLUENT_KEYS: &[(&str, &str, &str, bool)] = &[
    (
        "assistant.ftl",
        "assistant-mcp-notify-title",
        "Sendrook",
        false,
    ),
    (
        "assistant.ftl",
        "assistant-mcp-notify-body",
        "{ $client } wants to send { $request }",
        true,
    ),
    (
        "cli.ftl",
        "cli-mcp-about",
        "Serve Sendrook to AI apps over stdio (MCP)",
        true,
    ),
    (
        "cli.ftl",
        "cli-mcp-path",
        "Workspace folder used when the app is not running",
        true,
    ),
    (
        "cli.ftl",
        "cli-mcp-fallback",
        "Serving read-only tools for { $root }",
        true,
    ),
];

// ---- the notify and `cli-mcp-*` keys in en and vi ----

#[test]
fn ac30_a_notify_and_cli_keys_have_the_contract_text_in_en_and_vi() {
    for (file, key, english, translated) in FLUENT_KEYS {
        let en = ftl("en", file);
        let line = value(&en, key);
        assert_eq!(line, *english, "en {file} {key}");
        assert!(!line.contains('—'), "en {key} has em dash: {line}");
        let vi = ftl("vi", file);
        let local = value(&vi, key);
        assert!(!local.is_empty(), "vi {file} lacks {key}");
        assert!(!local.contains('—'), "vi {key} has em dash: {local}");
        assert_eq!(variables(local), variables(line), "vi {key} variables");
        if *translated {
            assert_ne!(local, *english, "vi {key} is the English text");
        }
    }
}

/// `(file name, text)` of every `.ftl` file of `locales/<lang>`.
fn locale_files(lang: &str) -> Vec<(String, String)> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../locales")
        .join(lang);
    let mut files: Vec<(String, String)> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "ftl"))
        .map(|path| {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            (name, std::fs::read_to_string(&path).unwrap())
        })
        .collect();
    files.sort();
    files
}

/// Message ids of `source` (an identifier at the start of a line, then `=`).
fn message_ids(source: &str) -> BTreeSet<String> {
    source
        .lines()
        .filter(|line| line.starts_with(|c: char| c.is_ascii_alphabetic()))
        .filter_map(|line| line.split_once('='))
        .map(|(id, _)| id.trim().to_owned())
        .collect()
}

#[test]
fn ac30_a_every_locale_file_has_the_same_keys_in_en_and_vi() {
    let en = locale_files("en");
    let vi = locale_files("vi");
    let names = |files: &[(String, String)]| -> Vec<String> {
        files.iter().map(|(name, _)| name.clone()).collect()
    };
    assert_eq!(names(&en), names(&vi), "locale file sets");
    for ((name, en_text), (_, vi_text)) in en.iter().zip(&vi) {
        let (en_ids, vi_ids) = (message_ids(en_text), message_ids(vi_text));
        let only_en: Vec<&String> = en_ids.difference(&vi_ids).collect();
        let only_vi: Vec<&String> = vi_ids.difference(&en_ids).collect();
        assert!(
            only_en.is_empty() && only_vi.is_empty(),
            "{name}: missing in vi {only_en:?}, extra in vi {only_vi:?}"
        );
    }
}

#[test]
fn ac30_b_no_em_dash_in_any_locale_file() {
    for lang in ["en", "vi"] {
        for (name, text) in locale_files(lang) {
            let dashed: Vec<&str> = text.lines().filter(|line| line.contains('—')).collect();
            assert!(dashed.is_empty(), "{lang}/{name} has em dash: {dashed:?}");
        }
    }
}

/// `mcp-` keys belong to the MCP client only: its screen file `mcp.ftl` and the
/// `errors.ftl` keys of its `mcp.*` codes. MCP server keys use other prefixes.
#[test]
fn ac30_b_no_mcp_prefixed_key_outside_the_mcp_client() {
    let client_codes: BTreeSet<String> = ERROR_CODES
        .iter()
        .chain(WARNING_CODES)
        .filter(|code| code.starts_with("mcp."))
        .map(|code| code.replace('.', "-"))
        .collect();
    for lang in ["en", "vi"] {
        for (name, text) in locale_files(lang) {
            if name == "mcp.ftl" {
                continue;
            }
            let stray: Vec<String> = message_ids(&text)
                .into_iter()
                .filter(|id| id.starts_with("mcp-"))
                .filter(|id| name != "errors.ftl" || !client_codes.contains(id))
                .collect();
            assert!(stray.is_empty(), "{lang}/{name} has mcp- keys: {stray:?}");
        }
    }
}

// ---- the `errors.ftl` sentences in en and vi ----

#[test]
fn ac02_c_mcp_server_keys_have_the_contract_sentence_in_en_and_a_translation_in_vi() {
    let en = errors_ftl("en");
    let vi = errors_ftl("vi");
    for (code, names, english) in MCP_SERVER_CODES {
        let used: BTreeSet<&str> = names.iter().copied().collect();
        let line = sentence(&en, code);
        assert_eq!(line, *english, "en {code}");
        assert_eq!(variables(line), used, "en {code} variables");
        assert!(!line.contains('—'), "en {code} has em dash: {line}");
        let local = sentence(&vi, code);
        assert!(!local.is_empty(), "vi {code} is empty");
        assert_ne!(local, *english, "vi {code} is the English sentence");
        assert!(!local.contains('—'), "vi {code} has em dash: {local}");
        assert_eq!(variables(local), used, "vi {code} variables");
    }
}
