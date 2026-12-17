//! The MQTT protocol leaves the engine for sendrook-proto-mqtt.
//!
//! MQTT behaviour (codes, args, messages, sessions) stays covered by the
//! existing `runner mqtt_` and `acceptance_m5a m8b::` suites; these checks cover
//! the move itself.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use regex::Regex;
use sendrook_engine::{CancellationToken, Engine, SharedOptions, mpsc};
use sendrook_model::protocol_api::{Protocol, ProtocolRegistry};
use sendrook_model::{NewItem, ParentRef, RequestKind, SendContext, WorkspaceTemplate};
use sendrook_proto_mqtt::MqttProtocol;

use super::super::{FORBIDDEN_IN_PURE, allowed, cargo_metadata, normal_deps, package};
use super::common::{read, repo_root, rust_files};

const MQTT: &str = "sendrook-proto-mqtt";

/// `src` without its `#[cfg(test)] mod … { … }` blocks (production code only).
fn prod(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut rest = src;
    while let Some(at) = rest.find("#[cfg(test)]") {
        out.push_str(&rest[..at]);
        let after = &rest[at + "#[cfg(test)]".len()..];
        let trimmed = after.trim_start();
        let is_mod = trimmed.starts_with("mod ") || trimmed.starts_with("pub mod ");
        match (is_mod, trimmed.find('{'), trimmed.find(';')) {
            (true, Some(open), semi) if semi.is_none_or(|s| s > open) => {
                let body = &trimmed[open..];
                let mut depth = 0usize;
                let mut end = body.len();
                for (i, c) in body.char_indices() {
                    match c {
                        '{' => depth += 1,
                        '}' => {
                            depth -= 1;
                            if depth == 0 {
                                end = i + 1;
                                break;
                            }
                        }
                        _ => {}
                    }
                }
                rest = &body[end..];
            }
            // `#[cfg(test)] mod tests;` points at a test-only file: drop the line.
            (true, _, Some(semi)) => rest = &trimmed[semi + 1..],
            _ => rest = after,
        }
    }
    out.push_str(rest);
    out
}

/// Production `.rs` files under `rel` (files behind `#[cfg(test)] mod x;` are
/// skipped by name: `tests.rs` and anything under a `tests/` directory).
fn prod_files(rel: &str) -> Vec<PathBuf> {
    let mut files = Vec::new();
    rust_files(&repo_root().join(rel), &mut files);
    files.retain(|p| {
        !p.components().any(|c| c.as_os_str() == "tests")
            && p.file_name().is_none_or(|n| n != "tests.rs")
    });
    files
}

fn prod_source(path: &Path) -> String {
    let src =
        std::fs::read_to_string(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    prod(&src)
}

fn dev_deps<'a>(meta: &'a serde_json::Value, pkg: &str) -> BTreeSet<&'a str> {
    package(meta, pkg)["dependencies"]
        .as_array()
        .expect("dependencies array")
        .iter()
        .filter(|d| d["kind"] == "dev")
        .map(|d| d["name"].as_str().expect("dependency name"))
        .collect()
}

/// The cells of the `ARCHITECTURE.md` crate-table row of `krate`
/// (`sendrook-x` or `x`, backticks ignored): (layer, deps without `sendrook-`).
fn architecture_row(krate: &str) -> (String, BTreeSet<String>) {
    let short = krate.strip_prefix("sendrook-").unwrap_or(krate);
    let doc = read("ARCHITECTURE.md");
    let row = doc
        .lines()
        .find(|l| {
            l.split('|')
                .nth(1)
                .map(|c| c.trim().trim_matches('`'))
                .is_some_and(|c| c == krate || c == short)
        })
        .unwrap_or_else(|| panic!("ARCHITECTURE.md crate table has a {krate} row"));
    let cells: Vec<&str> = row.split('|').map(str::trim).collect();
    let layer = cells.get(2).copied().unwrap_or_default().replace('`', "");
    let deps = cells
        .get(3)
        .map(|c| {
            c.split([',', ' '])
                .map(|d| d.trim().trim_matches('`'))
                .filter(|d| !d.is_empty() && *d != "—")
                .map(|d| d.strip_prefix("sendrook-").unwrap_or(d).to_owned())
                .collect()
        })
        .unwrap_or_default();
    (layer, deps)
}

/// The MQTT session and codec sources are gone from the engine.
#[test]
fn moved_proto_mqtt_m1_engine_mqtt_sources_are_gone() {
    for rel in [
        "crates/engine/src/session/mqtt.rs",
        "crates/engine/src/session/mqtt/mod.rs",
        "crates/engine/src/session/mqtt/codec.rs",
        "crates/engine/src/session/mqtt/codec/mod.rs",
    ] {
        assert!(!repo_root().join(rel).is_file(), "{rel} must be removed");
    }
}

/// `MqttProtocol` is `Default`, implements `Protocol` and serves `RequestKind::Mqtt`.
#[test]
fn moved_proto_mqtt_m2_mqtt_protocol_is_the_mqtt_kind() {
    fn _impl<T: Protocol + Default>() {}
    _impl::<MqttProtocol>();
    assert_eq!(MqttProtocol::default().kind(), RequestKind::Mqtt);
}

/// `sendrook-proto-mqtt` lives in `crates/proto-mqtt`, depends on the model
/// only among workspace crates, carries the MQTT external deps (rumqttc without
/// default features), has no direct tokio, and the engine keeps it as a
/// dev-dependency only.
#[test]
fn moved_proto_mqtt_m3_manifest_edges_and_allowed_matrix() {
    let meta = cargo_metadata(true);
    let manifest = package(&meta, MQTT)["manifest_path"]
        .as_str()
        .expect("manifest_path")
        .replace('\\', "/");
    assert!(
        manifest.ends_with("crates/proto-mqtt/Cargo.toml"),
        "{MQTT} lives at crates/proto-mqtt: {manifest}"
    );

    let deps = normal_deps(&meta, MQTT);
    let workspace: BTreeSet<&str> = deps
        .iter()
        .copied()
        .filter(|d| d.starts_with("sendrook-"))
        .collect();
    assert_eq!(
        workspace,
        BTreeSet::from(["sendrook-model"]),
        "normal sendrook-* deps of {MQTT}"
    );
    for dep in ["rumqttc", "bytes", "base64", "serde_json", "url"] {
        assert!(deps.contains(dep), "{MQTT} must depend on {dep}");
    }
    assert!(
        !deps.contains("tokio"),
        "{MQTT} must not depend on tokio directly"
    );
    let rumqttc = package(&meta, MQTT)["dependencies"]
        .as_array()
        .expect("dependencies array")
        .iter()
        .find(|d| d["name"] == "rumqttc" && d["kind"].is_null())
        .expect("rumqttc dependency");
    assert_eq!(
        rumqttc["uses_default_features"], false,
        "{MQTT} uses rumqttc without default features"
    );

    let engine = normal_deps(&meta, "sendrook-engine");
    for dep in [MQTT, "rumqttc"] {
        assert!(
            !engine.contains(dep),
            "sendrook-engine [dependencies] must not contain {dep}"
        );
    }
    assert!(
        dev_deps(&meta, "sendrook-engine").contains(MQTT),
        "sendrook-engine [dev-dependencies] must contain {MQTT}"
    );
    assert!(
        normal_deps(&meta, "sendrook-platform").contains(MQTT),
        "sendrook-platform must depend on {MQTT}"
    );

    let allowed = allowed();
    assert_eq!(
        allowed.get(MQTT),
        Some(&BTreeSet::from(["sendrook-model"])),
        "allowed()[{MQTT}]"
    );
    assert!(
        allowed
            .get("sendrook-platform")
            .is_some_and(|deps| deps.contains(MQTT)),
        "allowed()[sendrook-platform] must contain {MQTT}"
    );
    assert!(
        FORBIDDEN_IN_PURE.contains(&(MQTT, "tokio")),
        "FORBIDDEN_IN_PURE must contain (\"{MQTT}\", \"tokio\")"
    );
}

/// The crate table has an L3 row for proto-mqtt over the model, the platform
/// row lists proto-mqtt, and the rule index names `crates/proto-mqtt/**` on the
/// protocol-crates row.
#[test]
fn moved_proto_mqtt_m4_architecture_row_and_rule_index() {
    let (layer, deps) = architecture_row(MQTT);
    assert!(layer.contains("L3"), "layer of {MQTT}: {layer}");
    assert_eq!(
        deps,
        BTreeSet::from(["model".to_owned()]),
        "dependencies of {MQTT} in ARCHITECTURE.md"
    );
    let (_, platform) = architecture_row("sendrook-platform");
    assert!(
        platform.contains("proto-mqtt"),
        "ARCHITECTURE.md sendrook-platform row must list {MQTT}"
    );

    let index = read(".omp/rules/architecture-index.md");
    assert!(
        index
            .lines()
            .any(|l| l.contains("`crates/proto-mqtt/**`") && l.contains("`rust-protocol-crates`")),
        ".omp/rules/architecture-index.md must map crates/proto-mqtt/** to rust-protocol-crates"
    );
}

/// The engine's production code no longer carries the MQTT session: no
/// `proto_mqtt`, `MqttState` or `rumqttc`, and no `Mqtt*` error variants.
#[test]
fn moved_proto_mqtt_m5_engine_production_code_has_no_mqtt_session() {
    for path in prod_files("crates/engine/src") {
        let src = prod_source(&path);
        for needle in ["proto_mqtt", "MqttState", "rumqttc"] {
            assert!(
                !src.contains(needle),
                "{} must not mention {needle}",
                path.display()
            );
        }
    }
    let error = prod(&read("crates/engine/src/error.rs"));
    let variant = Regex::new(r"(?m)^\s*Mqtt[A-Z]\w*\s*(\{|\(|,|$)|\bSelf::Mqtt[A-Z]\w*").unwrap();
    assert!(
        !variant.is_match(&error),
        "crates/engine/src/error.rs must not keep Mqtt* variants: {:?}",
        variant.find(&error).map(|m| m.as_str())
    );
}

/// MQTT is registered once, in `sendrook_platform::protocols::registry()`; app
/// and cli take their registry from it; no other production file names
/// `sendrook_proto_mqtt`.
#[test]
fn moved_proto_mqtt_registered_only_in_platform() {
    let registry: fn() -> ProtocolRegistry = sendrook_platform::protocols::registry;
    let registry = registry();
    let mqtt = registry
        .get(RequestKind::Mqtt)
        .expect("registry() registers MQTT");
    assert_eq!(mqtt.kind(), RequestKind::Mqtt);

    let protocols = prod(&read("crates/platform/src/protocols.rs"));
    let register = Regex::new(r"register\s*\([^;]*?\bMqttProtocol\b").unwrap();
    assert_eq!(
        register.find_iter(&protocols).count(),
        1,
        "crates/platform/src/protocols.rs registers MqttProtocol exactly once"
    );

    let called = Regex::new(r"\bsendrook_platform::protocols::registry\s*\(\s*\)").unwrap();
    let imported = Regex::new(r"\bsendrook_platform::protocols::(\{[^}]*\b)?registry\b").unwrap();
    let via_module = Regex::new(r"\bsendrook_platform::(\{[^}]*\b)?protocols\b").unwrap();
    let module_call = Regex::new(r"\bprotocols::registry\s*\(\s*\)").unwrap();
    let bare_call = Regex::new(r"\bregistry\s*\(\s*\)").unwrap();
    for rel in ["app/src-tauri/src/lib.rs", "crates/cli/src/main.rs"] {
        let src = prod(&read(rel));
        assert!(
            called.is_match(&src)
                || (imported.is_match(&src) && bare_call.is_match(&src))
                || (via_module.is_match(&src) && module_call.is_match(&src)),
            "{rel} must take its registry from sendrook_platform::protocols::registry()"
        );
    }

    let platform = repo_root().join("crates/platform");
    let mut files = Vec::new();
    let crates = std::fs::read_dir(repo_root().join("crates")).expect("crates dir");
    for entry in crates.flatten() {
        if entry.path() != platform {
            files.extend(prod_files(&format!(
                "crates/{}/src",
                entry.file_name().to_string_lossy()
            )));
        }
    }
    files.extend(prod_files("app/src-tauri/src"));
    for path in files {
        assert!(
            !prod_source(&path).contains("sendrook_proto_mqtt"),
            "{} must not mention sendrook_proto_mqtt (only crates/platform registers MQTT)",
            path.display()
        );
    }
}

/// An engine whose `SharedOptions` keep the default (empty) protocol registry
/// refuses to open an MQTT session with `send.kind_unsupported`; MQTT only
/// works once a composition root registers it.
#[tokio::test]
async fn moved_proto_mqtt_m7_empty_registry_refuses_an_mqtt_session() {
    let dir = tempfile::tempdir().unwrap();
    let options = SharedOptions::new(sendrook_test_support::memory_stores());
    assert!(
        options.protocols.get(RequestKind::Mqtt).is_none(),
        "SharedOptions::new keeps the protocol registry empty"
    );
    let engine = Engine::new(options).unwrap();
    engine
        .create_workspace(dir.path(), "ws", WorkspaceTemplate::Empty)
        .await
        .unwrap();
    let (collection, _) = engine
        .create_item(ParentRef::Workspace, NewItem::Collection, "Protocols", None)
        .await
        .unwrap();
    let (id, _) = engine
        .create_request(
            ParentRef::Collection(collection),
            "Sensors",
            None,
            RequestKind::Mqtt,
        )
        .await
        .unwrap();
    let (tx, _rx) = mpsc::channel(16);
    let err = engine
        .open_session(
            "t",
            id,
            SendContext::default(),
            tx,
            CancellationToken::new(),
        )
        .await
        .err()
        .expect("an MQTT session without a registered protocol fails to open");
    assert_eq!(err.code(), "send.kind_unsupported");
}

/// The dependency pins in `m2_model.rs` and the app's `contract.rs` know the new crate.
#[test]
fn moved_proto_mqtt_m6_dependency_pins_list_the_crate() {
    for (file, list) in [
        ("crates/model/tests/m2_model.rs", "M12R_RUST_DEPS"),
        (
            "app/src-tauri/tests/acceptance_m2/contract.rs",
            "LATER_RUST_DEPS",
        ),
    ] {
        let source = read(file);
        let block = source
            .split_once(&format!("const {list}"))
            .and_then(|(_, rest)| rest.split_once("];"))
            .map(|(body, _)| body)
            .unwrap_or_else(|| panic!("{file} declares `const {list}`"));
        assert!(
            block.contains(&format!("\"{MQTT}\"")),
            "{file}: {list} must list {MQTT}"
        );
    }
}
