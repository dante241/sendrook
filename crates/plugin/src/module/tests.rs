use sendrook_model::PluginManifest;

use crate::{PluginError, embedded_manifest, validate_module};

const AUTH_MANIFEST: &str = r#"{"schema":"sendrook.plugin/1","abi":1,"id":"auth-const","name":"Const Auth","version":"1.0.0","provides":{"auth":[{"type":"token","label":"Const Token","fields":[{"key":"key","label":"Key","secret":true}]}]},"permissions":{}}"#;
const FUNCTION_MANIFEST: &str = r#"{"schema":"sendrook.plugin/1","abi":1,"id":"faker","name":"Faker Functions","version":"1.0.0","provides":{"functions":["faker.name"]},"permissions":{}}"#;
const IMPORTER_MANIFEST: &str = r#"{"schema":"sendrook.plugin/1","abi":1,"id":"thunder","name":"Thunder Importer","version":"1.0.0","provides":{"importers":[{"label":"Thunder Client","extensions":[".json"]}]},"permissions":{}}"#;
const THEME_MANIFEST: &str = r##"{"schema":"sendrook.plugin/1","abi":1,"id":"aurora-themes","name":"Aurora Themes","version":"1.0.0","provides":{"themes":[{"schema":"sendrook.theme/1","name":"Aurora","dark":{"colors":{"bg":"#101820"}}}]},"permissions":{}}"##;
const NO_KIND_MANIFEST: &str = r#"{"schema":"sendrook.plugin/1","abi":1,"id":"probe","name":"Probe","version":"1.0.0","permissions":{}}"#;
const ALL_KINDS_MANIFEST: &str = r#"{"schema":"sendrook.plugin/1","abi":1,"id":"probe","name":"Probe","version":"1.0.0","provides":{"auth":[{"type":"t","label":"T"}],"functions":["faker.name"],"importers":[{"label":"X"}]},"permissions":{}}"#;

const LOG: &str = r#"(import "sendrook" "log" (func (param i32 i32)))"#;
const MEMORY: &str = r#"(memory (export "memory") 1)"#;
const ALLOC: &str = r#"(func (export "sr_alloc") (param i32) (result i32) (i32.const 0))"#;

/// An export `name` with the call signature `(i32 i32) -> i64`.
fn call_export(name: &str) -> String {
    format!(r#"(func (export "{name}") (param i32 i32) (result i64) (i64.const 0))"#)
}

/// A module of the WAT `body` items.
fn module(body: &[&str]) -> Vec<u8> {
    wat::parse_str(format!("(module {})", body.join(" "))).unwrap()
}

/// A module of `body` carrying `manifest` in its `sendrook-plugin` section.
fn plugin(manifest: &str, body: &[&str]) -> Vec<u8> {
    let escaped = manifest.replace('\\', r"\\").replace('"', r#"\""#);
    let section = format!(r#"(@custom "sendrook-plugin" "{escaped}")"#);
    let mut items = vec![section.as_str()];
    items.extend_from_slice(body);
    module(&items)
}

fn manifest(json: &str) -> PluginManifest {
    serde_json::from_str(json).unwrap()
}

/// Asserts `result` failed with `code` and the single argument `key` = `value`.
fn assert_err(result: Result<(), PluginError>, code: &str, key: &str, value: &str) {
    let err = result.unwrap_err();
    assert_eq!(err.code(), code, "{err:?}");
    assert_eq!(err.args()[key], value, "{err:?}");
}

// ---- AC-05.a: the embedded manifest ----

#[test]
fn ac05_a_the_embedded_manifest_is_the_section_bytes() {
    let wasm = plugin(
        AUTH_MANIFEST,
        &[LOG, MEMORY, ALLOC, &call_export("sr_auth")],
    );
    let bytes = embedded_manifest(&wasm).unwrap().unwrap();
    assert_eq!(bytes, AUTH_MANIFEST.as_bytes());
}

#[test]
fn ac05_a_a_module_without_the_section_has_none() {
    assert!(embedded_manifest(&module(&[])).unwrap().is_none());
    let other = module(&[r#"(@custom "other" "{}")"#]);
    assert!(embedded_manifest(&other).unwrap().is_none());
}

#[test]
fn ac05_a_of_two_sections_the_first_wins() {
    let wasm = module(&[
        r#"(@custom "sendrook-plugin" "first")"#,
        "(memory 1)",
        r#"(@custom "sendrook-plugin" "second")"#,
    ]);
    assert_eq!(embedded_manifest(&wasm).unwrap(), Some(b"first".to_vec()));
}

#[test]
fn ac05_a_broken_wasm_is_invalid_module() {
    let inputs: [&[u8]; 3] = [b"nope", b"", b"\0asm\x01\0\0\0\x00\xff"];
    for bytes in inputs {
        let err = embedded_manifest(bytes).unwrap_err();
        assert_eq!(err.code(), "plugin.invalid_module", "bytes {bytes:?}");
    }
}

// ---- AC-05.b: valid plugins of each kind ----

#[test]
fn ac05_b_an_auth_plugin_validates() {
    let wasm = plugin(
        AUTH_MANIFEST,
        &[LOG, MEMORY, ALLOC, &call_export("sr_auth")],
    );
    validate_module(&wasm, &manifest(AUTH_MANIFEST)).unwrap();
}

#[test]
fn ac05_b_a_function_plugin_validates() {
    let wasm = plugin(
        FUNCTION_MANIFEST,
        &[LOG, MEMORY, ALLOC, &call_export("sr_function")],
    );
    validate_module(&wasm, &manifest(FUNCTION_MANIFEST)).unwrap();
}

#[test]
fn ac05_b_an_importer_plugin_validates() {
    let wasm = plugin(
        IMPORTER_MANIFEST,
        &[
            MEMORY,
            ALLOC,
            &call_export("sr_import_detect"),
            &call_export("sr_import_parse"),
        ],
    );
    validate_module(&wasm, &manifest(IMPORTER_MANIFEST)).unwrap();
}

#[test]
fn ac05_b_a_theme_only_plugin_validates_without_exports() {
    let wasm = plugin(THEME_MANIFEST, &[]);
    validate_module(&wasm, &manifest(THEME_MANIFEST)).unwrap();
}

#[test]
fn ac05_b_every_host_import_with_its_signature_is_allowed() {
    let wasm = module(&[
        LOG,
        r#"(import "sendrook" "var_get" (func (param i32 i32) (result i64)))"#,
        r#"(import "sendrook" "var_set" (func (param i32 i32) (result i64)))"#,
        r#"(import "sendrook" "http" (func (param i32 i32) (result i64)))"#,
        MEMORY,
        ALLOC,
        &call_export("sr_auth"),
    ]);
    validate_module(&wasm, &manifest(AUTH_MANIFEST)).unwrap();
}

// ---- AC-05.c: unknown imports ----

#[test]
fn ac05_c_a_wasi_import_is_import_unknown() {
    let wasm = plugin(
        AUTH_MANIFEST,
        &[
            r#"(import "wasi_snapshot_preview1" "fd_write" (func (param i32 i32 i32 i32) (result i32)))"#,
            MEMORY,
            ALLOC,
            &call_export("sr_auth"),
        ],
    );
    assert_err(
        validate_module(&wasm, &manifest(AUTH_MANIFEST)),
        "plugin.import_unknown",
        "import",
        "wasi_snapshot_preview1.fd_write",
    );
}

#[test]
fn ac05_c_a_host_import_with_another_signature_is_import_unknown() {
    let cases = [
        (
            r#"(import "sendrook" "log" (func (param i64)))"#,
            "sendrook.log",
        ),
        (
            r#"(import "sendrook" "log" (func (param i32 i32) (result i32)))"#,
            "sendrook.log",
        ),
        (
            r#"(import "sendrook" "var_get" (func (param i32 i32)))"#,
            "sendrook.var_get",
        ),
        (
            r#"(import "sendrook" "var_set" (func (param i32 i32) (result i32)))"#,
            "sendrook.var_set",
        ),
        (
            r#"(import "sendrook" "http" (func (param i32) (result i64)))"#,
            "sendrook.http",
        ),
    ];
    for (import, name) in cases {
        let wasm = module(&[import, MEMORY, ALLOC, &call_export("sr_auth")]);
        assert_err(
            validate_module(&wasm, &manifest(AUTH_MANIFEST)),
            "plugin.import_unknown",
            "import",
            name,
        );
    }
}

#[test]
fn ac05_c_an_import_outside_the_host_table_is_import_unknown() {
    let cases = [
        (
            r#"(import "sendrook" "exec" (func (param i32 i32) (result i64)))"#,
            "sendrook.exec",
        ),
        (r#"(import "env" "log" (func (param i32 i32)))"#, "env.log"),
        (r#"(import "sendrook" "mem" (memory 1))"#, "sendrook.mem"),
    ];
    for (import, name) in cases {
        let wasm = module(&[import]);
        assert_err(
            validate_module(&wasm, &manifest(NO_KIND_MANIFEST)),
            "plugin.import_unknown",
            "import",
            name,
        );
    }
}

// ---- AC-05.d: missing exports ----

#[test]
fn ac05_d_an_auth_plugin_without_sr_auth_is_export_missing() {
    let wasm = plugin(AUTH_MANIFEST, &[MEMORY, ALLOC]);
    assert_err(
        validate_module(&wasm, &manifest(AUTH_MANIFEST)),
        "plugin.export_missing",
        "export",
        "sr_auth",
    );
}

#[test]
fn ac05_d_declared_functions_need_sr_function() {
    let wasm = module(&[MEMORY, ALLOC, &call_export("sr_auth")]);
    assert_err(
        validate_module(&wasm, &manifest(FUNCTION_MANIFEST)),
        "plugin.export_missing",
        "export",
        "sr_function",
    );
}

#[test]
fn ac05_d_a_kind_without_sr_alloc_is_export_missing() {
    let wasm = module(&[MEMORY, &call_export("sr_auth")]);
    assert_err(
        validate_module(&wasm, &manifest(AUTH_MANIFEST)),
        "plugin.export_missing",
        "export",
        "sr_alloc",
    );
}

#[test]
fn ac05_d_an_importer_needs_both_import_exports() {
    let detect_only = module(&[MEMORY, ALLOC, &call_export("sr_import_detect")]);
    assert_err(
        validate_module(&detect_only, &manifest(IMPORTER_MANIFEST)),
        "plugin.export_missing",
        "export",
        "sr_import_parse",
    );
    let parse_only = module(&[MEMORY, ALLOC, &call_export("sr_import_parse")]);
    assert_err(
        validate_module(&parse_only, &manifest(IMPORTER_MANIFEST)),
        "plugin.export_missing",
        "export",
        "sr_import_detect",
    );
}

#[test]
fn ac05_d_exports_are_checked_memory_then_alloc_then_by_kind() {
    let all_kinds = manifest(ALL_KINDS_MANIFEST);
    let auth = call_export("sr_auth");
    let function = call_export("sr_function");
    let steps: [(&[&str], &str); 5] = [
        (&[], "memory"),
        (&[MEMORY], "sr_alloc"),
        (&[MEMORY, ALLOC], "sr_auth"),
        (&[MEMORY, ALLOC, &auth], "sr_function"),
        (&[MEMORY, ALLOC, &auth, &function], "sr_import_detect"),
    ];
    for (body, export) in steps {
        assert_err(
            validate_module(&module(body), &all_kinds),
            "plugin.export_missing",
            "export",
            export,
        );
    }
    let full = module(&[
        MEMORY,
        ALLOC,
        &auth,
        &function,
        &call_export("sr_import_detect"),
        &call_export("sr_import_parse"),
    ]);
    validate_module(&full, &all_kinds).unwrap();
}

#[test]
fn ac05_d_a_module_without_kinds_needs_no_exports() {
    validate_module(&module(&[]), &manifest(NO_KIND_MANIFEST)).unwrap();
}

// ---- AC-05.e: not WebAssembly ----

#[test]
fn ac05_e_bytes_that_are_not_wasm_are_invalid_module_with_a_reason() {
    let err = validate_module(b"nope", &manifest(AUTH_MANIFEST)).unwrap_err();
    assert_eq!(err.code(), "plugin.invalid_module");
    assert!(!err.args()["reason"].is_empty());
}

#[test]
fn ac05_e_a_feature_outside_the_plugin_set_is_invalid_module() {
    let simd = module(&["(func (result v128) (v128.const i64x2 0 0))"]);
    let err = validate_module(&simd, &manifest(NO_KIND_MANIFEST)).unwrap_err();
    assert_eq!(err.code(), "plugin.invalid_module");
}

// ---- AR-71: no panic on any input ----

#[test]
fn ac05_ar71_truncated_modules_never_panic() {
    let wasm = plugin(
        AUTH_MANIFEST,
        &[LOG, MEMORY, ALLOC, &call_export("sr_auth")],
    );
    let auth = manifest(AUTH_MANIFEST);
    for len in 0..wasm.len() {
        let _ = embedded_manifest(&wasm[..len]);
        let _ = validate_module(&wasm[..len], &auth);
    }
}
