//! The sample plugin in `examples/plugins/` (AC-37.a): the committed `.wasm`
//! is exactly the compiled `.wat`, and its manifest section matches the contract.

use std::path::PathBuf;

use serde_json::{Value, json};
use wasmparser::{Parser, Payload};

use crate::MANIFEST_SECTION;

fn example(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/plugins")
        .join(name)
}

/// The JSON of every `sendrook-plugin` custom section of the committed module.
fn manifest_sections() -> Vec<Value> {
    let bytes = std::fs::read(example("token-auth.wasm")).expect("read token-auth.wasm");
    Parser::new(0)
        .parse_all(&bytes)
        .filter_map(|payload| match payload.expect("parse token-auth.wasm") {
            Payload::CustomSection(section) if section.name() == MANIFEST_SECTION => {
                Some(serde_json::from_slice(section.data()).expect("manifest is JSON"))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn ac37_a_wasm_is_compiled_wat_byte_for_byte() {
    let compiled = wat::parse_file(example("token-auth.wat")).expect("compile token-auth.wat");
    let committed = std::fs::read(example("token-auth.wasm")).expect("read token-auth.wasm");
    assert!(
        compiled == committed,
        "examples/plugins/token-auth.wasm is not wat::parse_file(token-auth.wat): rebuild it"
    );
}

#[test]
fn ac37_a_manifest_section_declares_token_auth() {
    let sections = manifest_sections();
    assert_eq!(sections.len(), 1, "exactly one {MANIFEST_SECTION} section");
    let manifest = &sections[0];
    assert_eq!(manifest["id"], "token-auth");
    assert_eq!(manifest["provides"]["auth"][0]["type"], "token");
    assert_eq!(
        manifest["provides"]["auth"][0]["fields"][0]["key"],
        "token_url"
    );
    assert_eq!(
        manifest["permissions"]["network"]["hosts"],
        json!(["localhost", "127.0.0.1"])
    );
}

#[test]
fn ac37_a_manifest_section_is_the_contract_manifest() {
    let expected = json!({
        "schema": "sendrook.plugin/1",
        "abi": 1,
        "id": "token-auth",
        "name": "Token Auth",
        "version": "1.0.0",
        "description": "Fetches a token from a URL and sends it as a Bearer token.",
        "provides": {
            "auth": [{
                "type": "token",
                "label": "Token from URL",
                "fields": [{"key": "token_url", "label": "Token URL"}]
            }]
        },
        "permissions": {
            "network": {"hosts": ["localhost", "127.0.0.1"], "reason": "Fetches the token"}
        }
    });
    assert_eq!(manifest_sections(), vec![expected]);
}
