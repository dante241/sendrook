//! AC-18.a: every D21 command is registered, bound, permitted and thin;
//! `request_send` takes `prompt_answers`; the new DTOs are exported to TS.

use std::collections::BTreeSet;
use std::fs;

use serde_json::Value;

use crate::m3::crate_dir;

/// Commands this phase adds (D21).
const NEW_COMMANDS: &[&str] = &[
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
fn ac18_a_every_new_command_is_registered_bound_permitted_and_thin() {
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
fn ac18_a_request_send_takes_prompt_answers() {
    let bindings = read("../ui/src/lib/bindings.ts");
    assert!(
        bindings.contains("\"request_send\", { tabId, id, promptAnswers, remember }"),
        "bindings.ts request_send lacks promptAnswers"
    );
    let (_, lines) = commands_in_source()
        .into_iter()
        .find(|(n, _)| n == "request_send")
        .expect("request_send command");
    assert!(lines <= 20, "request_send spans {lines} lines");
}

#[test]
fn ac18_a_bindings_export_the_new_types() {
    let bindings = read("../ui/src/lib/bindings.ts");
    for ty in [
        "VariableContext",
        "EnvironmentSnapshot",
        "ItemConfig",
        "InheritedHeader",
        "PromptField",
        "SentHeader",
        "HeaderOrigin",
        "Environment",
        "Variable",
    ] {
        assert!(
            bindings.contains(&format!("export type {ty} =")),
            "bindings.ts lacks type {ty}"
        );
    }
}
