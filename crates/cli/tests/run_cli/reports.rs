//! Report files and `--format json` of `sendrook run`.

use std::fs;

use crate::support::*;

#[test]
fn ac18_h_junit_export_counts() {
    let fx = Shop::new();
    let report = fx.tmp.path().join("j.xml");
    let out = fx.run(&[
        &fx.path(BROKEN),
        "--reporter",
        "junit",
        "--reporter-junit-export",
        &report.to_string_lossy(),
    ]);
    assert_eq!(out.status.code(), Some(2), "stderr: {}", stderr(&out));
    let xml = fs::read_to_string(&report).unwrap();
    let root = xml
        .split("<testsuites")
        .nth(1)
        .and_then(|r| r.split('>').next())
        .unwrap_or_else(|| panic!("no <testsuites>: {xml}"));
    for attr in [r#"tests="7""#, r#"failures="1""#, r#"errors="4""#] {
        assert!(root.contains(attr), "{attr}: {root}");
    }
}

#[test]
fn ac19_b_format_json_prints_one_run_document() {
    let fx = Shop::new();
    let out = fx.run(&[
        &fx.path(SHOP),
        "--format",
        "json",
        "--data",
        &fx.customers_csv(),
    ]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    let doc = json_out(&out);
    assert_eq!(doc["schema"], "sendrook.run/1", "{doc}");
    assert_eq!(doc["iteration_count"], 2, "{doc}");
    assert_eq!(doc["data_file"], "customers.csv", "{doc}");
    assert_eq!(doc["data_rows"], 2, "{doc}");
    assert_eq!(doc["totals"]["tests_failed"], 0, "{doc}");
    assert!(!stdout(&out).contains("[test]"), "{}", stdout(&out));
}

#[test]
fn ac19_c_default_report_paths() {
    let fx = Shop::new();
    let out = fx.run(&[&fx.path(SHOP), "--reporter", "junit,json"]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    let names = file_names(&fx.cwd.path().join("sendrook-reports"));
    assert_eq!(names.len(), 2, "{names:?}");
    for ext in ["xml", "json"] {
        assert_eq!(
            names
                .iter()
                .filter(|n| is_report_name(n, "shop", ext))
                .count(),
            1,
            "{ext}: {names:?}"
        );
    }
}

#[test]
fn ac19_d_json_export_matches_format_json() {
    let fx = Shop::new();
    let out = fx.run(&[
        &fx.path(CUSTOMERS),
        "--format",
        "json",
        "--reporter-json-export",
        "out/r.json",
    ]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    let file = fs::read_to_string(fx.cwd.path().join("out/r.json")).unwrap();
    let file: serde_json::Value = serde_json::from_str(&file).unwrap();
    assert_eq!(file["schema"], "sendrook.run/1", "{file}");
    assert_eq!(file, json_out(&out));
}

#[test]
fn ac19_e_setup_error_as_json() {
    let fx = Shop::new();
    let out = fx.run(&[
        &fx.path(SHOP),
        "--folder",
        "Nope",
        "--format",
        "json",
        "--reporter",
        "json",
    ]);
    assert_eq!(out.status.code(), Some(2), "stderr: {}", stderr(&out));
    let doc = json_out(&out);
    let keys: Vec<&String> = doc.as_object().unwrap().keys().collect();
    assert_eq!(keys.len(), 2, "{doc}");
    assert_eq!(doc["schema"], "sendrook.run/1", "{doc}");
    assert_eq!(doc["error"]["code"], "run.folder_not_found", "{doc}");
    assert!(
        !fx.cwd.path().join("sendrook-reports").exists(),
        "a report was written"
    );
}

#[cfg(unix)]
#[test]
fn ac19_f_cancelled_run_report() {
    let fx = Shop::new();
    let report = fx.tmp.path().join("c.json");
    let (out, _) = fx.interrupted(&[
        "run",
        &fx.path(SLOW),
        "--reporter-json-export",
        &report.to_string_lossy(),
    ]);
    assert_eq!(out.status.code(), Some(130), "stderr: {}", stderr(&out));
    let doc: serde_json::Value = serde_json::from_slice(&fs::read(&report).unwrap()).unwrap();
    assert_eq!(doc["cancelled"], true, "{doc}");
}

#[test]
fn ac19_h_bail_report_is_stopped_at_missing() {
    let fx = Shop::new();
    let report = fx.tmp.path().join("b.json");
    let out = fx.run(&[
        &fx.path(BROKEN),
        "--bail",
        "--reporter-json-export",
        &report.to_string_lossy(),
    ]);
    assert_eq!(out.status.code(), Some(1), "stderr: {}", stderr(&out));
    let doc: serde_json::Value = serde_json::from_slice(&fs::read(&report).unwrap()).unwrap();
    assert_eq!(doc["stopped"], true, "{doc}");
    let items = json_items(&doc);
    assert_eq!(items.len(), 1, "{doc}");
    assert_eq!(items[0]["name"], "Missing", "{doc}");
}
