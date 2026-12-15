//! M11B plugin codes: `EngineError::Plugin*` code and args, `ERROR_CODES` /
//! `WARNING_CODES` membership, `errors.ftl` sentences (AC-02), and the plugin
//! crate's `PluginError` code and args (AC-01.d).

use std::collections::{BTreeMap, BTreeSet};

use sendrook_engine::{ERROR_CODES, WARNING_CODES};

use super::{errors_ftl, sentence, variables};

/// Plugin error codes, their arguments and the exact English sentence.
const PLUGIN_ERROR_CODES: &[(&str, &[&str], &str)] = &[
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

/// Plugin warning codes, their arguments and the exact English sentence.
const PLUGIN_WARNING_CODES: &[(&str, &[&str], &str)] = &[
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

/// Every `EngineError::Plugin*` variant with sample fields and the args it must answer.
fn plugin_errors() -> Vec<(
    sendrook_engine::EngineError,
    Vec<(&'static str, &'static str)>,
)> {
    use sendrook_engine::EngineError as E;
    vec![
        (
            E::PluginManifestMissing {
                file: "auth.wasm".into(),
            },
            vec![("file", "auth.wasm")],
        ),
        (
            E::PluginManifestInvalid {
                file: "plugin.json".into(),
                reason: "id".into(),
            },
            vec![("file", "plugin.json"), ("reason", "id")],
        ),
        (E::PluginAbiUnsupported { abi: 2 }, vec![("abi", "2")]),
        (
            E::PluginExportMissing {
                export: "sr_auth".into(),
            },
            vec![("export", "sr_auth")],
        ),
        (
            E::PluginImportUnknown {
                import: "wasi_snapshot_preview1.fd_write".into(),
            },
            vec![("import", "wasi_snapshot_preview1.fd_write")],
        ),
        (
            E::PluginInvalidModule {
                reason: "magic header not detected".into(),
            },
            vec![("reason", "magic header not detected")],
        ),
        (
            E::PluginPathUnsafe {
                path: "/tmp/link.wasm".into(),
            },
            vec![("path", "/tmp/link.wasm")],
        ),
        (
            E::PluginTooLarge {
                file: "big.wasm".into(),
                bytes: 16_777_217,
                max: 16_777_216,
            },
            vec![
                ("file", "big.wasm"),
                ("bytes", "16777217"),
                ("max", "16777216"),
            ],
        ),
        (
            E::PluginExists {
                plugin: "token-auth".into(),
            },
            vec![("plugin", "token-auth")],
        ),
        (E::PluginNoStore, vec![]),
        (
            E::PluginPrefixTaken {
                prefix: "tok".into(),
                plugin: "token-auth".into(),
            },
            vec![("prefix", "tok"), ("plugin", "token-auth")],
        ),
        (
            E::PluginFunctionTaken {
                name: "faker.name".into(),
                plugin: "faker".into(),
            },
            vec![("name", "faker.name"), ("plugin", "faker")],
        ),
        (
            E::PluginNotInstalled {
                plugin: "token-auth".into(),
            },
            vec![("plugin", "token-auth")],
        ),
        (
            E::PluginDisabled {
                plugin: "token-auth".into(),
            },
            vec![("plugin", "token-auth")],
        ),
        (
            E::PluginApprovalRequired {
                plugin: "token-auth".into(),
            },
            vec![("plugin", "token-auth")],
        ),
        (
            E::PluginAuthTypeMissing {
                plugin: "token-auth".into(),
                auth_type: "hmac".into(),
            },
            vec![("plugin", "token-auth"), ("auth_type", "hmac")],
        ),
        (
            E::PluginFailed {
                plugin: "token-auth".into(),
                message: "bad creds".into(),
            },
            vec![("plugin", "token-auth"), ("message", "bad creds")],
        ),
        (
            E::PluginAbi {
                plugin: "token-auth".into(),
                reason: "output is not JSON".into(),
            },
            vec![("plugin", "token-auth"), ("reason", "output is not JSON")],
        ),
        (
            E::PluginTimeout {
                plugin: "loop".into(),
                ms: 200,
            },
            vec![("plugin", "loop"), ("ms", "200")],
        ),
        (
            E::PluginMemory {
                plugin: "grow".into(),
                max: 67_108_864,
            },
            vec![("plugin", "grow"), ("max", "67108864")],
        ),
        (
            E::PluginCancelled {
                plugin: "loop".into(),
            },
            vec![("plugin", "loop")],
        ),
        (
            E::PluginTrap {
                plugin: "trap".into(),
                reason: "unreachable".into(),
            },
            vec![("plugin", "trap"), ("reason", "unreachable")],
        ),
        (
            E::PluginNetworkLimit {
                plugin: "token-auth".into(),
                max: 16,
            },
            vec![("plugin", "token-auth"), ("max", "16")],
        ),
    ]
}

#[test]
fn ac02_a_plugin_codes_are_in_their_table_and_never_in_both() {
    for (code, _, _) in PLUGIN_ERROR_CODES {
        assert!(ERROR_CODES.contains(code), "ERROR_CODES lacks {code}");
        assert!(!WARNING_CODES.contains(code), "{code} is also a warning");
    }
    for (code, _, _) in PLUGIN_WARNING_CODES {
        assert!(WARNING_CODES.contains(code), "WARNING_CODES lacks {code}");
        assert!(!ERROR_CODES.contains(code), "{code} is also an error");
    }
    assert!(WARNING_CODES.contains(&"plugin.permission_denied"));
    assert!(!ERROR_CODES.contains(&"plugin.permission_denied"));
}

#[test]
fn ac02_b_every_plugin_error_variant_has_its_code_and_args() {
    let stated = |code: &str| {
        PLUGIN_ERROR_CODES
            .iter()
            .find(|(c, _, _)| *c == code)
            .map(|(_, names, _)| *names)
    };
    let mut seen = BTreeSet::new();
    for (error, expected) in plugin_errors() {
        let code = error.code();
        let names = stated(code).unwrap_or_else(|| panic!("unexpected code {code}"));
        assert!(seen.insert(code), "{code} returned twice");
        let args = error.args();
        assert_eq!(
            args.keys().map(String::as_str).collect::<BTreeSet<_>>(),
            names.iter().copied().collect::<BTreeSet<_>>(),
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
    assert_eq!(seen.len(), PLUGIN_ERROR_CODES.len());
}

#[test]
fn ac02_b_plugin_timeout_answers_its_ms_as_a_decimal_string() {
    let error = sendrook_engine::EngineError::PluginTimeout {
        plugin: "loop".into(),
        ms: 200,
    };
    assert_eq!(error.code(), "plugin.timeout");
    let args = error.args();
    assert_eq!(args.len(), 2, "{args:?}");
    assert_eq!(args.get("plugin").map(String::as_str), Some("loop"));
    assert_eq!(args.get("ms").map(String::as_str), Some("200"));
}

#[test]
fn ac02_c_plugin_keys_have_the_contract_sentence_in_en_and_a_translation_in_vi() {
    let en = errors_ftl("en");
    let vi = errors_ftl("vi");
    for (code, names, english) in PLUGIN_ERROR_CODES.iter().chain(PLUGIN_WARNING_CODES) {
        let line = sentence(&en, code);
        assert_eq!(line, *english, "en {code}");
        let used: BTreeSet<&str> = names.iter().copied().collect();
        assert_eq!(variables(line), used, "en {code} variables");
        assert!(!line.contains('—'), "en {code} has em dash: {line}");
        let local = sentence(&vi, code);
        assert!(!local.is_empty(), "vi {code} is empty");
        assert_ne!(local, *english, "vi {code} is the English sentence");
        assert!(!local.contains('—'), "vi {code} has em dash: {local}");
        assert_eq!(variables(local), used, "vi {code} variables");
    }
}

#[test]
fn ac01_d_plugin_error_code_and_args_name_their_fields() {
    use sendrook_engine::plugins::PluginError as P;
    let manifest = P::ManifestInvalid {
        file: "f".into(),
        reason: "id".into(),
    };
    assert_eq!(manifest.code(), "plugin.manifest_invalid");
    assert_eq!(manifest.args(), owned(&[("file", "f"), ("reason", "id")]));

    type Case = (P, &'static str, Vec<(&'static str, &'static str)>);
    let cases: Vec<Case> = vec![
        (
            P::ManifestMissing {
                file: "a.wasm".into(),
            },
            "plugin.manifest_missing",
            vec![("file", "a.wasm")],
        ),
        (
            P::AbiUnsupported { abi: 2 },
            "plugin.abi_unsupported",
            vec![("abi", "2")],
        ),
        (
            P::ExportMissing {
                export: "sr_alloc".into(),
            },
            "plugin.export_missing",
            vec![("export", "sr_alloc")],
        ),
        (
            P::ImportUnknown {
                import: "env.f".into(),
            },
            "plugin.import_unknown",
            vec![("import", "env.f")],
        ),
        (
            P::InvalidModule {
                reason: "bad".into(),
            },
            "plugin.invalid_module",
            vec![("reason", "bad")],
        ),
        (
            P::TooLarge {
                file: "m.wasm".into(),
                bytes: 300_000,
                max: 262_144,
            },
            "plugin.too_large",
            vec![("file", "m.wasm"), ("bytes", "300000"), ("max", "262144")],
        ),
        (
            P::Failed {
                message: "bad creds".into(),
            },
            "plugin.failed",
            vec![("message", "bad creds")],
        ),
        (
            P::Abi {
                reason: "json".into(),
            },
            "plugin.abi",
            vec![("reason", "json")],
        ),
        (
            P::Timeout { ms: 200 },
            "plugin.timeout",
            vec![("ms", "200")],
        ),
        (
            P::Memory { max: 67_108_864 },
            "plugin.memory",
            vec![("max", "67108864")],
        ),
        (P::Cancelled, "plugin.cancelled", vec![]),
        (
            P::Trap {
                reason: "unreachable".into(),
            },
            "plugin.trap",
            vec![("reason", "unreachable")],
        ),
    ];
    for (error, code, expected) in cases {
        assert_eq!(error.code(), code);
        assert_eq!(error.args(), owned(&expected), "{code}");
    }
}

fn owned(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}
