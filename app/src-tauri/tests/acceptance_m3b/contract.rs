//! AC-22.c: every new M3B command is registered, bound, permitted and thin;
//! `item_config_set` takes `auth`; the new DTOs are exported to TS.

use std::collections::BTreeSet;
use std::fs;

use serde_json::Value;

use crate::m3b::crate_dir;

/// Commands this phase adds (AC-22.c).
const NEW_COMMANDS: &[&str] = &[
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

fn allow(cmd: &str) -> String {
    format!("allow-{}", cmd.replace('_', "-"))
}

fn read(rel: &str) -> String {
    fs::read_to_string(crate_dir().join(rel)).unwrap()
}

fn permissions() -> BTreeSet<String> {
    let caps: Value = serde_json::from_str(&read("capabilities/default.json")).unwrap();
    caps["permissions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| match p {
            Value::String(s) => s.clone(),
            other => other["identifier"].as_str().unwrap_or_default().to_string(),
        })
        .collect()
}

/// `(name, body line count)` of every `#[tauri::command]` fn under `src/commands/`.
fn commands_in_source() -> Vec<(String, usize)> {
    let mut out = Vec::new();
    for entry in fs::read_dir(crate_dir().join("src/commands")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "rs") {
            continue;
        }
        let src = fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = src.lines().collect();
        let mut i = 0;
        while i < lines.len() {
            if !lines[i].trim_start().starts_with("#[tauri::command") {
                i += 1;
                continue;
            }
            let mut j = i + 1;
            while !lines[j].contains("fn ") {
                j += 1;
            }
            let after = lines[j].split("fn ").nth(1).unwrap();
            let name: String = after
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            let (mut depth, mut started, mut end) = (0i32, false, j);
            'outer: for (k, line) in lines.iter().enumerate().skip(j) {
                for c in line.chars() {
                    match c {
                        '{' => {
                            depth += 1;
                            started = true;
                        }
                        '}' => {
                            depth -= 1;
                            if started && depth == 0 {
                                end = k;
                                break 'outer;
                            }
                        }
                        _ => {}
                    }
                }
            }
            out.push((name, end - j + 1));
            i = end + 1;
        }
    }
    out
}

#[test]
fn ac22_c_every_new_command_is_registered_bound_permitted_and_thin() {
    let bindings = read("../ui/src/lib/bindings.ts");
    let build = read("build.rs");
    let contract = read("tests/contract.rs");
    let perms = permissions();
    let found = commands_in_source();
    for cmd in NEW_COMMANDS {
        let quoted = format!("\"{cmd}\"");
        assert!(bindings.contains(&quoted), "bindings.ts lacks {cmd}");
        assert!(build.contains(&quoted), "build.rs COMMANDS lacks {cmd}");
        assert!(contract.contains(&quoted), "tests/contract.rs lacks {cmd}");
        assert!(
            perms.contains(&allow(cmd)),
            "capability lacks {}",
            allow(cmd)
        );
        let (_, lines) = found
            .iter()
            .find(|(n, _)| n == cmd)
            .unwrap_or_else(|| panic!("no #[tauri::command] fn {cmd}"));
        assert!(*lines <= 20, "{cmd} spans {lines} lines");
    }
}

#[test]
fn ac22_c_item_config_set_binding_takes_auth() {
    let bindings = read("../ui/src/lib/bindings.ts");
    assert!(
        bindings
            .contains("\"item_config_set\", { id, variables, headers, auth, expectedRevision }"),
        "bindings.ts item_config_set lacks auth"
    );
    for (cmd, args) in [
        ("secret_set", "{ scope, key, value }"),
        ("secret_reveal", "{ scope, key }"),
        ("secret_unlock", "{ passphrase }"),
        (
            "secret_extract",
            "{ requestId, field, start, end, name, scope, expectedRevision }",
        ),
        ("request_inherited_auth", "{ id }"),
        ("auth_oauth2_authorize", "{ ownerId }"),
        ("auth_oauth2_wait", "{ flowId }"),
        ("auth_oauth2_cancel", "{ flowId }"),
        ("auth_oauth2_token_get", "{ ownerId }"),
        ("auth_oauth2_token_clear", "{ ownerId }"),
        ("cookie_set", "{ row, expectedRevision }"),
        ("cookie_delete", "{ domain, path, name, expectedRevision }"),
        ("cookie_clear", "{ domain, expectedRevision }"),
    ] {
        assert!(
            bindings.contains(&format!("\"{cmd}\", {args}")),
            "bindings.ts {cmd} lacks args {args}"
        );
    }
    let (_, lines) = commands_in_source()
        .into_iter()
        .find(|(n, _)| n == "item_config_set")
        .expect("item_config_set command");
    assert!(lines <= 20, "item_config_set spans {lines} lines");
}

#[test]
fn ac22_c_bindings_export_the_new_types() {
    let bindings = read("../ui/src/lib/bindings.ts");
    for ty in [
        "Auth",
        "BasicAuth",
        "OAuth2Auth",
        "SecretScope",
        "InheritedAuth",
        "TokenInfo",
        "OAuth2Flow",
        "CookieRow",
        "CookieSnapshot",
        "NetworkSettings",
        "ProxyMode",
        "HostClientCert",
    ] {
        assert!(
            bindings.contains(&format!("export type {ty} ="))
                || bindings.contains(&format!("export type {ty}_Serialize =")),
            "bindings.ts lacks type {ty}"
        );
    }
    assert!(
        bindings.contains("\"cookie_jar\""),
        "HeaderOriginKind lacks cookie_jar"
    );
}
