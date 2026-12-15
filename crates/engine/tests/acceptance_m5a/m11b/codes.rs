//! The plugin codes: registered in `ERROR_CODES`/`WARNING_CODES` (never both), every
//! `EngineError::Plugin*` variant with the right `code()` and args (numbers as decimal
//! strings), and `errors.ftl` keys (`.` → `-`) with the English sentence of the
//! contract and a Vietnamese text that differs from it, no `—`.
//!
//! | Clause | Test |
//! |---|---|
//! | AC-02.a | `ac02_a_codes_are_registered_once` |
//! | AC-02.b | `ac02_b_engine_error_variants_have_code_and_args` |
//! | AC-02.c | `ac02_c_errors_ftl_has_the_english_sentence_and_a_different_vietnamese_one` |

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use sendrook_engine::{ERROR_CODES, EngineError, WARNING_CODES};

use super::support::args;

/// › Mã: errors with their args and English sentence.
const ERRORS: &[(&str, &[&str], &str)] = &[
    (
        "plugin.manifest_missing",
        &["file"],
        "No plugin manifest was found in { $file }.",
    ),
    (
        "plugin.manifest_invalid",
        &["file", "reason"],
        "The plugin manifest in { $file } is not valid ({ $reason }).",
    ),
    (
        "plugin.abi_unsupported",
        &["abi"],
        "This plugin needs plugin interface version { $abi }, which this Sendrook does not support.",
    ),
    (
        "plugin.export_missing",
        &["export"],
        "The plugin does not provide { $export }.",
    ),
    (
        "plugin.import_unknown",
        &["import"],
        "The plugin asks for { $import }, which plugins cannot use.",
    ),
    (
        "plugin.invalid_module",
        &["reason"],
        "The plugin file is not a valid WebAssembly module ({ $reason }).",
    ),
    (
        "plugin.path_unsafe",
        &["path"],
        "{ $path } is a link or not a regular file and cannot be installed.",
    ),
    (
        "plugin.too_large",
        &["file", "bytes", "max"],
        "{ $file } is too large ({ $bytes } bytes, at most { $max }).",
    ),
    (
        "plugin.exists",
        &["plugin"],
        "A plugin with id { $plugin } is already installed.",
    ),
    (
        "plugin.no_store",
        &[],
        "Plugins cannot be installed: there is no settings folder.",
    ),
    (
        "plugin.prefix_taken",
        &["prefix", "plugin"],
        "Variable prefix { $prefix } is already used by plugin { $plugin }.",
    ),
    (
        "plugin.function_taken",
        &["name", "plugin"],
        "Template function { $name } is already provided by plugin { $plugin }.",
    ),
    (
        "plugin.not_installed",
        &["plugin"],
        "Plugin { $plugin } is not installed.",
    ),
    (
        "plugin.disabled",
        &["plugin"],
        "Plugin { $plugin } is not enabled.",
    ),
    (
        "plugin.approval_required",
        &["plugin"],
        "Review the permissions of plugin { $plugin } before enabling it.",
    ),
    (
        "plugin.auth_type_missing",
        &["plugin", "auth_type"],
        "Plugin { $plugin } has no auth type { $auth_type }.",
    ),
    (
        "plugin.failed",
        &["plugin", "message"],
        "Plugin { $plugin } failed: { $message }",
    ),
    (
        "plugin.abi",
        &["plugin", "reason"],
        "Plugin { $plugin } returned data Sendrook cannot read ({ $reason }).",
    ),
    (
        "plugin.timeout",
        &["plugin", "ms"],
        "Plugin { $plugin } did not finish within { $ms } ms.",
    ),
    (
        "plugin.memory",
        &["plugin", "max"],
        "Plugin { $plugin } needed more than { $max } bytes of memory.",
    ),
    (
        "plugin.cancelled",
        &["plugin"],
        "Plugin { $plugin } was cancelled.",
    ),
    (
        "plugin.trap",
        &["plugin", "reason"],
        "Plugin { $plugin } stopped with an error ({ $reason }).",
    ),
    (
        "plugin.network_limit",
        &["plugin", "max"],
        "Plugin { $plugin } sent more than { $max } requests in one call.",
    ),
];

/// › Mã: warnings with their args and English sentence.
const WARNINGS: &[(&str, &[&str], &str)] = &[
    (
        "plugin.permission_denied",
        &["plugin", "permission", "target"],
        "Plugin { $plugin } was not allowed to use { $permission } ({ $target }).",
    ),
    (
        "plugin.function_unknown",
        &["name"],
        "No enabled plugin provides the template function { $name }.",
    ),
    (
        "plugin.changed",
        &["plugin"],
        "Plugin { $plugin } changed on disk; review its permissions again.",
    ),
    (
        "plugin.missing",
        &["plugin"],
        "The files of plugin { $plugin } are missing or damaged.",
    ),
];

fn ftl(lang: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../locales")
        .join(lang)
        .join("errors.ftl");
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// `id → value` of every single-line message of a Fluent file.
fn messages(text: &str) -> BTreeMap<String, String> {
    text.lines()
        .filter(|l| !l.starts_with([' ', '\t', '#', '.']))
        .filter_map(|l| {
            l.split_once('=')
                .map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned()))
        })
        .collect()
}

#[test]
fn ac02_a_codes_are_registered_once() {
    for (code, _, _) in ERRORS {
        assert!(ERROR_CODES.contains(code), "ERROR_CODES lacks {code}");
    }
    for (code, _, _) in WARNINGS {
        assert!(WARNING_CODES.contains(code), "WARNING_CODES lacks {code}");
        assert!(!ERROR_CODES.contains(code), "{code} is also in ERROR_CODES");
    }
    for (code, _, _) in ERRORS {
        if *code != "plugin.network_limit" {
            assert!(!WARNING_CODES.contains(code), "{code} is also a warning");
        }
    }
    let plugin_errors = ERROR_CODES
        .iter()
        .filter(|c| c.starts_with("plugin."))
        .count();
    assert_eq!(plugin_errors, ERRORS.len(), "plugin.* in ERROR_CODES");
}

#[test]
fn ac02_b_engine_error_variants_have_code_and_args() {
    let s = String::from;
    type Case = (EngineError, &'static str, Vec<(&'static str, &'static str)>);
    let cases: Vec<Case> = vec![
        (
            EngineError::PluginManifestMissing { file: s("a.wasm") },
            "plugin.manifest_missing",
            vec![("file", "a.wasm")],
        ),
        (
            EngineError::PluginManifestInvalid {
                file: s("plugin.json"),
                reason: s("id"),
            },
            "plugin.manifest_invalid",
            vec![("file", "plugin.json"), ("reason", "id")],
        ),
        (
            EngineError::PluginAbiUnsupported { abi: 2 },
            "plugin.abi_unsupported",
            vec![("abi", "2")],
        ),
        (
            EngineError::PluginExportMissing {
                export: s("sr_auth"),
            },
            "plugin.export_missing",
            vec![("export", "sr_auth")],
        ),
        (
            EngineError::PluginImportUnknown {
                import: s("wasi_snapshot_preview1.fd_write"),
            },
            "plugin.import_unknown",
            vec![("import", "wasi_snapshot_preview1.fd_write")],
        ),
        (
            EngineError::PluginInvalidModule { reason: s("magic") },
            "plugin.invalid_module",
            vec![("reason", "magic")],
        ),
        (
            EngineError::PluginPathUnsafe { path: s("/in/x") },
            "plugin.path_unsafe",
            vec![("path", "/in/x")],
        ),
        (
            EngineError::PluginTooLarge {
                file: s("a.wasm"),
                bytes: 16_777_217,
                max: 16_777_216,
            },
            "plugin.too_large",
            vec![
                ("file", "a.wasm"),
                ("bytes", "16777217"),
                ("max", "16777216"),
            ],
        ),
        (
            EngineError::PluginExists {
                plugin: s("auth-const"),
            },
            "plugin.exists",
            vec![("plugin", "auth-const")],
        ),
        (EngineError::PluginNoStore, "plugin.no_store", vec![]),
        (
            EngineError::PluginPrefixTaken {
                prefix: s("demo"),
                plugin: s("auth-vars"),
            },
            "plugin.prefix_taken",
            vec![("prefix", "demo"), ("plugin", "auth-vars")],
        ),
        (
            EngineError::PluginFunctionTaken {
                name: s("faker.name"),
                plugin: s("faker"),
            },
            "plugin.function_taken",
            vec![("name", "faker.name"), ("plugin", "faker")],
        ),
        (
            EngineError::PluginNotInstalled { plugin: s("zz") },
            "plugin.not_installed",
            vec![("plugin", "zz")],
        ),
        (
            EngineError::PluginDisabled { plugin: s("p") },
            "plugin.disabled",
            vec![("plugin", "p")],
        ),
        (
            EngineError::PluginApprovalRequired { plugin: s("p") },
            "plugin.approval_required",
            vec![("plugin", "p")],
        ),
        (
            EngineError::PluginAuthTypeMissing {
                plugin: s("auth-const"),
                auth_type: s("token"),
            },
            "plugin.auth_type_missing",
            vec![("plugin", "auth-const"), ("auth_type", "token")],
        ),
        (
            EngineError::PluginFailed {
                plugin: s("fail"),
                message: s("bad creds"),
            },
            "plugin.failed",
            vec![("plugin", "fail"), ("message", "bad creds")],
        ),
        (
            EngineError::PluginAbi {
                plugin: s("bad-json"),
                reason: s("json"),
            },
            "plugin.abi",
            vec![("plugin", "bad-json"), ("reason", "json")],
        ),
        (
            EngineError::PluginTimeout {
                plugin: s("loop"),
                ms: 200,
            },
            "plugin.timeout",
            vec![("plugin", "loop"), ("ms", "200")],
        ),
        (
            EngineError::PluginMemory {
                plugin: s("grow"),
                max: 67_108_864,
            },
            "plugin.memory",
            vec![("plugin", "grow"), ("max", "67108864")],
        ),
        (
            EngineError::PluginCancelled { plugin: s("loop") },
            "plugin.cancelled",
            vec![("plugin", "loop")],
        ),
        (
            EngineError::PluginTrap {
                plugin: s("trap"),
                reason: s("unreachable"),
            },
            "plugin.trap",
            vec![("plugin", "trap"), ("reason", "unreachable")],
        ),
        (
            EngineError::PluginNetworkLimit {
                plugin: s("auth-http"),
                max: 20,
            },
            "plugin.network_limit",
            vec![("plugin", "auth-http"), ("max", "20")],
        ),
    ];
    assert_eq!(cases.len(), ERRORS.len());
    for (e, code, want) in cases {
        assert_eq!(e.code(), code);
        assert_eq!(e.args(), args(&want), "{code}");
        let (_, names, _) = ERRORS.iter().find(|(c, _, _)| *c == code).unwrap();
        let mut keys: Vec<&str> = names.to_vec();
        keys.sort_unstable();
        let mut got: Vec<&str> = want.iter().map(|(k, _)| *k).collect();
        got.sort_unstable();
        assert_eq!(got, keys, "args of {code} follow › Mã");
    }
}

#[test]
fn ac02_c_errors_ftl_has_the_english_sentence_and_a_different_vietnamese_one() {
    let en = messages(&ftl("en"));
    let vi = messages(&ftl("vi"));
    for (code, names, sentence) in ERRORS.iter().chain(WARNINGS) {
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
