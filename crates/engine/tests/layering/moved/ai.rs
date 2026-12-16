//! AI features leave the engine for sendrook-ai.

use std::collections::BTreeSet;

use sendrook_ai::{AiLimits, AiService};
use sendrook_engine::{CancellationToken, Engine, EngineError};
use sendrook_model::{AiAsk, AiConnection, AiEvent, AiModels, AiPreview, AiProvider};
use tokio::sync::mpsc;

use super::super::{allowed, cargo_metadata, normal_deps};
use super::common::{code, read, repo_root, rust_files};

const AI: &str = "sendrook-ai";

#[test]
fn moved_ai_left_the_engine() {
    for rel in [
        "crates/engine/src/ai.rs",
        "crates/engine/src/ai/artifacts.rs",
        "crates/engine/src/ai/context.rs",
        "crates/engine/src/ai/models.rs",
        "crates/engine/src/ai/output.rs",
        "crates/engine/src/ai/prompt.rs",
        "crates/engine/src/ai/wire.rs",
    ] {
        assert!(!repo_root().join(rel).exists(), "{rel} must be removed");
    }
}

#[test]
fn moved_ai_m1_engine_src_has_no_ai_methods_or_limits() {
    let items = regex::Regex::new(
        r"\bfn\s+(ai_prepare|ai_send|ai_models|ai_test_connection|ai_key_state)\b|\bstruct\s+AiLimits\b",
    )
    .unwrap();
    let mut files = Vec::new();
    rust_files(&repo_root().join("crates/engine/src"), &mut files);
    assert!(!files.is_empty(), "crates/engine/src has Rust sources");
    for file in files {
        let source = std::fs::read_to_string(&file).unwrap();
        if let Some(m) = items.find(&code(&source)) {
            panic!("{} still has `{}`", file.display(), m.as_str());
        }
    }
}

#[test]
fn moved_ai_m2_service_api_takes_the_engine_first() {
    let _: fn(AiLimits) -> AiService = AiService::new;

    // Compile-level: each method takes `&Engine` first, the rest as `Engine::ai_*` before the move.
    async fn signatures(
        ai: &AiService,
        engine: &Engine,
        ask: AiAsk,
        preview_id: &str,
        events: mpsc::Sender<AiEvent>,
        cancel: CancellationToken,
        provider: AiProvider,
    ) {
        let _: Result<AiPreview, EngineError> = ai.ai_prepare(engine, ask).await;
        let _: Result<(), EngineError> = ai.ai_send(engine, preview_id, events, cancel).await;
        let _: Result<AiModels, EngineError> = ai.ai_models(engine, provider).await;
        let _: Result<AiConnection, EngineError> = ai.ai_test_connection(engine, provider).await;
        let _: Result<bool, EngineError> = ai.ai_key_state(engine, provider).await;
    }
    let _ = signatures;
}

#[test]
fn moved_ai_m3_limits_keep_their_fields_and_defaults() {
    let limits = AiLimits {
        head_ms: 60_000,
        total_ms: 600_000,
        reply_bytes: 262_144,
        preview_ttl_ms: 600_000,
    };
    assert_eq!(AiLimits::default(), limits);
}

#[test]
fn moved_ai_m4_output_wire_prompt_are_public_modules() {
    #[allow(unused_imports)]
    use sendrook_ai::{output, prompt, wire};
}

#[test]
fn moved_ai_m5_manifest_edges_and_allowed_matrix() {
    let meta = cargo_metadata(true);
    let ai: BTreeSet<&str> = normal_deps(&meta, AI)
        .into_iter()
        .filter(|d| d.starts_with("sendrook-"))
        .collect();
    let allowed = allowed();
    let allowed_ai = allowed
        .get(AI)
        .unwrap_or_else(|| panic!("allowed() has a {AI} entry"));
    for dep in ["sendrook-engine", "sendrook-model"] {
        assert!(ai.contains(dep), "{AI} must depend on {dep}: {ai:?}");
        assert!(
            allowed_ai.contains(dep),
            "allowed()[{AI}] must contain {dep}"
        );
    }
    assert!(
        normal_deps(&meta, "sendrook-engine")
            .iter()
            .all(|d| *d != AI),
        "sendrook-engine must not depend on {AI}"
    );
    assert!(
        normal_deps(&meta, "sendrook-app").contains(AI),
        "sendrook-app must depend on {AI} (its state holds the AiService)"
    );
    assert!(
        allowed
            .get("sendrook-app")
            .is_some_and(|deps| deps.contains(AI)),
        "allowed()[sendrook-app] must contain {AI}"
    );
}

#[test]
fn moved_ai_m6_architecture_row_is_l5_and_matches_allowed() {
    let doc = read("ARCHITECTURE.md");
    let row = doc
        .lines()
        .find(|l| {
            l.split('|').nth(1).is_some_and(|c| {
                let c = c.replace('`', "");
                let c = c.trim();
                c == AI || c == "ai"
            })
        })
        .expect("ARCHITECTURE.md crate table has a sendrook-ai row");
    let cells: Vec<String> = row.split('|').map(|c| c.replace('`', "")).collect();
    assert!(
        cells.get(2).is_some_and(|c| c.contains("L5")),
        "layer of {AI}: {row}"
    );
    let deps: BTreeSet<String> = cells
        .get(3)
        .map(|c| {
            c.split([',', ' '])
                .map(str::trim)
                .filter(|d| !d.is_empty())
                .map(|d| d.strip_prefix("sendrook-").unwrap_or(d).to_owned())
                .collect()
        })
        .unwrap_or_default();
    let expected: BTreeSet<String> = allowed()
        .get(AI)
        .map(|deps| {
            deps.iter()
                .map(|d| d.strip_prefix("sendrook-").unwrap_or(d).to_owned())
                .collect()
        })
        .unwrap_or_default();
    for dep in ["engine", "model"] {
        assert!(deps.contains(dep), "dependencies of {AI} name {dep}: {row}");
    }
    assert_eq!(deps, expected, "dependencies of {AI} = allowed(): {row}");
}

#[test]
fn moved_ai_m7_app_state_holds_the_ai_service() {
    let field = regex::Regex::new(
        r"\bai\s*:\s*Option\s*<\s*(?:[\w:]+::)?Arc\s*<\s*(?:[\w:]+::)?AiService\s*>\s*>",
    )
    .unwrap();
    let mut files = Vec::new();
    rust_files(&repo_root().join("app/src-tauri/src"), &mut files);
    assert!(!files.is_empty(), "app/src-tauri/src has Rust sources");
    let found = files.iter().any(|file| {
        let source = std::fs::read_to_string(file).unwrap();
        field.is_match(&code(&source))
    });
    assert!(found, "AppState has `ai: Option<Arc<AiService>>`");
}

#[test]
fn moved_ai_m8_rust_dep_lists_name_ai() {
    for (rel, name) in [
        ("crates/model/tests/m2_model.rs", "M12R_RUST_DEPS"),
        (
            "app/src-tauri/tests/acceptance_m2/contract.rs",
            "LATER_RUST_DEPS",
        ),
    ] {
        let source = read(rel);
        let start = source
            .find(&format!("const {name}"))
            .unwrap_or_else(|| panic!("{rel} declares const {name}"));
        let decl = &source[start..];
        let end = decl
            .find("];")
            .or_else(|| decl.find(']'))
            .unwrap_or(decl.len());
        assert!(
            decl[..end].contains("\"sendrook-ai\""),
            "{name} in {rel} must list \"sendrook-ai\""
        );
    }
}
