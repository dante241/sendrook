//! The server codes: registered once in `ERROR_CODES` (never a warning), every
//! `EngineError::McpServer*` variant with its `code()` and args, and `errors.ftl` keys
//! `mcp_server-<kind>` with the English sentence of the contract and a different
//! Vietnamese text, no `—`.
//!
//! | Clause | Test |
//! |---|---|
//! | AC-02.a | `ac02_a_codes_are_registered_once_as_errors` |
//! | AC-02.b | `ac02_b_engine_error_variants_have_code_and_args` |
//! | AC-02.c | `ac02_c_errors_ftl_has_the_english_sentence_and_a_different_vietnamese_one` |

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use sendrook_engine::{ERROR_CODES, EngineError, WARNING_CODES};

use super::support::args;

/// The codes with their args and English sentence.
const ERRORS: &[(&str, &[&str], &str)] = &[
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

fn ftl(lang: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../locales")
        .join(lang)
        .join("errors.ftl");
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// `id → value` of every message of a Fluent file, continuation lines joined by one
/// space.
fn messages(text: &str) -> BTreeMap<String, String> {
    let mut out: BTreeMap<String, String> = BTreeMap::new();
    let mut last: Option<String> = None;
    for line in text.lines() {
        if line.starts_with([' ', '\t']) {
            if let Some(v) = last.as_ref().and_then(|k| out.get_mut(k)) {
                let part = line.trim();
                if !part.is_empty() {
                    v.push(' ');
                    v.push_str(part);
                }
            }
            continue;
        }
        last = None;
        if line.starts_with(['#', '.']) {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            let key = k.trim().to_owned();
            out.insert(key.clone(), v.trim().to_owned());
            last = Some(key);
        }
    }
    out
}

#[test]
fn ac02_a_codes_are_registered_once_as_errors() {
    for (code, _, _) in ERRORS {
        let n = ERROR_CODES.iter().filter(|c| *c == code).count();
        assert_eq!(n, 1, "{code} in ERROR_CODES {n} times");
        assert!(!WARNING_CODES.contains(code), "{code} is also a warning");
    }
    assert!(
        !WARNING_CODES.iter().any(|c| c.starts_with("mcp_server.")),
        "an mcp_server.* warning"
    );
}

#[test]
fn ac02_b_engine_error_variants_have_code_and_args() {
    let s = String::from;
    type Case = (EngineError, &'static str, Vec<(&'static str, &'static str)>);
    let cases: Vec<Case> = vec![
        (
            EngineError::McpServerPortInUse { port: 7731 },
            "mcp_server.port_in_use",
            vec![("port", "7731")],
        ),
        (
            EngineError::McpServerBindFailed {
                port: 7800,
                reason: s("denied"),
            },
            "mcp_server.bind_failed",
            vec![("port", "7800"), ("reason", "denied")],
        ),
        (
            EngineError::McpServerPortInvalid { port: 80 },
            "mcp_server.port_invalid",
            vec![("port", "80")],
        ),
        (
            EngineError::McpServerTokenUnavailable,
            "mcp_server.token_unavailable",
            vec![],
        ),
        (
            EngineError::McpServerTokenRejected,
            "mcp_server.token_rejected",
            vec![],
        ),
        (
            EngineError::McpServerAppUnreachable { port: 7731 },
            "mcp_server.app_unreachable",
            vec![("port", "7731")],
        ),
        (
            EngineError::McpServerPermissionDenied {
                request: s("Post JSON"),
            },
            "mcp_server.permission_denied",
            vec![("request", "Post JSON")],
        ),
        (
            EngineError::McpServerPermissionTimeout {
                request: s("Post JSON"),
                seconds: 45,
            },
            "mcp_server.permission_timeout",
            vec![("request", "Post JSON"), ("seconds", "45")],
        ),
        (
            EngineError::McpServerPermissionUnavailable,
            "mcp_server.permission_unavailable",
            vec![],
        ),
        (EngineError::McpServerBusy, "mcp_server.busy", vec![]),
        (
            EngineError::McpServerKindUnsupported {
                kind: s("websocket"),
            },
            "mcp_server.kind_unsupported",
            vec![("kind", "websocket")],
        ),
        (
            EngineError::McpServerNotFound { id: s("Nope") },
            "mcp_server.not_found",
            vec![("id", "Nope")],
        ),
        (
            EngineError::McpServerInvalidArguments {
                detail: s("cursor"),
            },
            "mcp_server.invalid_arguments",
            vec![("detail", "cursor")],
        ),
    ];
    assert_eq!(cases.len(), ERRORS.len());
    for (e, code, pairs) in cases {
        assert_eq!(e.code(), code, "{e:?}");
        assert_eq!(e.args(), args(&pairs), "{code}");
    }
}

#[test]
fn ac02_c_errors_ftl_has_the_english_sentence_and_a_different_vietnamese_one() {
    let en = messages(&ftl("en"));
    let vi = messages(&ftl("vi"));
    for (code, names, sentence) in ERRORS {
        let key = code.replace('.', "-");
        let e = en
            .get(&key)
            .unwrap_or_else(|| panic!("en/errors.ftl lacks {key}"));
        assert_eq!(e, sentence, "en {key}");
        let v = vi
            .get(&key)
            .unwrap_or_else(|| panic!("vi/errors.ftl lacks {key}"));
        assert_ne!(v, e, "vi {key} equals en");
        assert!(!e.contains('—') && !v.contains('—'), "{key} has an em dash");
        for name in names.iter() {
            assert!(
                v.contains(&format!("${name}")),
                "vi {key} never uses ${name}: {v}"
            );
        }
    }
}
