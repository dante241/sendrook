//! Monitors and schedules live in sendrook-monitor, outside the engine.

use std::collections::BTreeSet;

use sendrook_engine::Engine;
use sendrook_monitor::{MonitorEngine, MonitorRun};

use super::super::{allowed, cargo_metadata, normal_deps};
use super::common::{read, repo_root};

const MONITOR: &str = "sendrook-monitor";

#[test]
fn moved_monitor_m1_engine_monitor_and_schedule_sources_are_gone() {
    for rel in [
        "crates/engine/src/monitor.rs",
        "crates/engine/src/schedule.rs",
    ] {
        assert!(!repo_root().join(rel).exists(), "{rel} must be removed");
    }
}

#[test]
fn moved_monitor_m2_public_api_and_engine_implements_monitor_engine() {
    fn _impl<T: MonitorEngine>() {}
    _impl::<Engine>();
    let _ = std::any::type_name::<MonitorRun>();
    // Importing the names is the check; their signatures are not part of the contract.
    #[allow(unused_imports)]
    use sendrook_monitor::{MAX_INTERVAL_MINUTES, next_fire, next_fire_in, validate};
}

#[test]
fn moved_monitor_m3_manifest_edges_and_allowed_matrix() {
    let meta = cargo_metadata(true);
    let monitor: BTreeSet<&str> = normal_deps(&meta, MONITOR)
        .into_iter()
        .filter(|d| d.starts_with("sendrook-"))
        .collect();
    assert_eq!(
        monitor,
        BTreeSet::from(["sendrook-engine", "sendrook-model"]),
        "normal sendrook-* deps of {MONITOR}"
    );
    assert!(
        !normal_deps(&meta, "sendrook-engine").contains("croner"),
        "sendrook-engine must not depend on croner"
    );
    let allowed = allowed();
    assert_eq!(
        allowed.get(MONITOR),
        Some(&BTreeSet::from(["sendrook-engine", "sendrook-model"])),
        "allowed()[{MONITOR}]"
    );
    assert!(
        allowed
            .get("sendrook-app")
            .is_some_and(|deps| deps.contains(MONITOR)),
        "allowed()[sendrook-app] must contain {MONITOR}"
    );
}

#[test]
fn moved_monitor_m4_architecture_row_is_l5_over_engine_and_model() {
    let doc = read("ARCHITECTURE.md");
    let row = doc
        .lines()
        .find(|l| {
            l.split('|')
                .nth(1)
                .is_some_and(|c| c.trim().trim_matches('`') == MONITOR)
        })
        .expect("ARCHITECTURE.md crate table has a sendrook-monitor row");
    let cells: Vec<&str> = row.split('|').map(str::trim).collect();
    assert_eq!(cells.get(2), Some(&"L5"), "layer of {MONITOR}: {row}");
    let deps: BTreeSet<&str> = cells
        .get(3)
        .map(|c| c.split(',').map(|d| d.trim().trim_matches('`')).collect())
        .unwrap_or_default();
    assert_eq!(
        deps,
        BTreeSet::from(["sendrook-engine", "sendrook-model"]),
        "dependencies of {MONITOR}: {row}"
    );
}

#[test]
fn moved_monitor_m5_engine_surface_used_by_monitor_is_public() {
    let _ = std::any::type_name::<sendrook_engine::settings::Scope>();
    let _ = (
        Engine::saved_scope,
        Engine::workspace_of,
        Engine::target_label,
        Engine::run_history_list,
        Engine::run_history_get,
        Engine::record_run_record,
    );
}
