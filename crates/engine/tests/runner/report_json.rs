//! `report::run_json`, `report::run_error_json` and `report::default_report_path`.

use std::path::Path;

use sendrook_engine::EngineError;
use sendrook_model::ReportKind;
use sendrook_report as report;

use crate::support::report::{broken, keys, shop};

#[test]
fn ac19_a_run_json_is_schema_then_the_report_keys_in_order() {
    for r in [broken(), shop()] {
        let doc = report::run_json(&r);
        let plain = serde_json::to_value(&r).unwrap();
        let mut want = vec!["schema"];
        want.extend(keys(&plain));
        assert_eq!(keys(&doc), want);
        assert_eq!(doc["schema"], "sendrook.run/1");
        for (k, v) in plain.as_object().unwrap() {
            assert_eq!(&doc[k], v, "key {k}");
        }
    }
}

#[test]
fn ac19_e_run_error_json_has_exactly_schema_and_error() {
    let e = EngineError::RunFolderNotFound {
        name: "Nope".into(),
    };
    let doc = report::run_error_json(&e);
    assert_eq!(keys(&doc), ["schema", "error"]);
    assert_eq!(doc["schema"], "sendrook.run/1");
    let mut error_keys = keys(&doc["error"]);
    error_keys.sort_unstable();
    assert_eq!(error_keys, ["args", "code", "message"]);
    assert_eq!(doc["error"]["code"], "run.folder_not_found");
    assert!(doc["error"]["args"].is_object(), "{doc}");
    assert!(
        !doc["error"]["message"].as_str().unwrap_or("").is_empty(),
        "{doc}"
    );
}

/// 2026-12-12T15:30:05Z
const AT: u64 = 1_797_089_405_000;

#[test]
fn ac19_g_default_report_path_is_slug_and_utc_stamp() {
    let dir = Path::new("d");
    assert_eq!(
        report::default_report_path(dir, "Shop API", AT, ReportKind::Junit),
        dir.join("shop-api-20261212-153005.xml")
    );
    assert_eq!(
        report::default_report_path(dir, "Shop API", AT, ReportKind::Json),
        dir.join("shop-api-20261212-153005.json")
    );
}

#[test]
fn ac19_g_default_report_path_edges() {
    let dir = Path::new("out");
    assert_eq!(
        report::default_report_path(dir, "!!!", AT, ReportKind::Junit),
        dir.join("run-20261212-153005.xml")
    );
    assert_eq!(
        report::default_report_path(dir, "", 0, ReportKind::Json),
        dir.join("run-19700101-000000.json")
    );
    // 2000-02-29T01:02:03Z: leap day of a century year.
    assert_eq!(
        report::default_report_path(dir, "x", 951_786_123_000, ReportKind::Junit),
        dir.join("x-20000229-010203.xml")
    );
    // 2024-12-31T23:59:59Z
    assert_eq!(
        report::default_report_path(dir, "x", 1_735_689_599_000, ReportKind::Junit),
        dir.join("x-20241231-235959.xml")
    );
}
