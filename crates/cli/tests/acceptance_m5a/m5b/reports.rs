//! Report files and `run --format json` (AC-18.h, AC-19.b–f, AC-19.h).

use std::fs;
use std::path::Path;

use super::support::*;

fn read_json(path: &Path) -> serde_json::Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

/// `<slug>-<8 digits>-<6 digits>.<ext>`.
fn is_report_name(name: &str, slug: &str, ext: &str) -> bool {
    let Some(stamp) = name
        .strip_prefix(&format!("{slug}-"))
        .and_then(|r| r.strip_suffix(&format!(".{ext}")))
    else {
        return false;
    };
    let digits = |s: &str, n: usize| s.len() == n && s.bytes().all(|b| b.is_ascii_digit());
    stamp
        .split_once('-')
        .is_some_and(|(d, t)| digits(d, 8) && digits(t, 6))
}

#[test]
fn ac18_h_junit_export_counts() {
    let fx = Shop::new();
    let j = fx.tmp.path().join("j.xml");
    let out = fx.run(&[
        &fx.path(BROKEN),
        "--reporter",
        "junit",
        "--reporter-junit-export",
        &j.to_string_lossy(),
    ]);
    assert_eq!(out.status.code(), Some(2), "stderr: {}", stderr(&out));
    let xml = fs::read_to_string(&j).unwrap();
    let at = xml.find("<testsuites ").expect("no <testsuites>");
    let root = &xml[at..at + xml[at..].find('>').unwrap()];
    for attr in [r#"tests="7""#, r#"failures="1""#, r#"errors="4""#] {
        assert!(root.contains(attr), "{attr} not in {root}");
    }
}

#[test]
fn ac19_b_format_json_prints_one_document() {
    let fx = Shop::new();
    let csv = fx.customers_csv();
    let out = fx.run(&[&fx.path(SHOP), "--format", "json", "--data", &csv]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    let doc = json_out(&out);
    assert_eq!(doc["schema"], "sendrook.run/1");
    assert_eq!(doc["iteration_count"], 2);
    assert_eq!(doc["data_file"], "customers.csv");
    assert_eq!(doc["data_rows"], 2);
    assert_eq!(doc["totals"]["tests_failed"], 0);
    assert!(!stdout(&out).contains("[test]"));
}

#[test]
fn ac19_c_default_report_files() {
    let fx = Shop::new();
    let out = fx.run(&[&fx.path(SHOP), "--reporter", "junit,json"]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    let names: Vec<String> = fs::read_dir(fx.cwd.path().join("sendrook-reports"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names.len(), 2, "{names:?}");
    let count = |ext| {
        names
            .iter()
            .filter(|n| is_report_name(n, "shop", ext))
            .count()
    };
    assert_eq!((count("xml"), count("json")), (1, 1), "{names:?}");
}

#[test]
fn ac19_d_json_export_creates_parents_and_matches_stdout() {
    let fx = Shop::new();
    let file = fx.tmp.path().join("out/r.json");
    let out = fx.run(&[
        &fx.path(SHOP),
        "--format",
        "json",
        "--reporter-json-export",
        &file.to_string_lossy(),
    ]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    let saved = read_json(&file);
    assert_eq!(saved["schema"], "sendrook.run/1");
    assert_eq!(saved, json_out(&out));

    let fx = Shop::new();
    let file = fx.tmp.path().join("out/r.json");
    let out = fx.run(&[
        &fx.path(SHOP),
        "--reporter-json-export",
        &file.to_string_lossy(),
    ]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    assert_eq!(read_json(&file)["schema"], "sendrook.run/1");
}

#[test]
fn ac19_e_error_before_the_run_as_json() {
    let fx = Shop::new();
    let out = fx.run(&[
        &fx.path(SHOP),
        "--folder",
        "Nope",
        "--format",
        "json",
        "--reporter",
        "junit,json",
    ]);
    assert_eq!(out.status.code(), Some(2), "stderr: {}", stderr(&out));
    let doc = json_out(&out);
    let keys: Vec<&String> = doc.as_object().unwrap().keys().collect();
    assert_eq!(keys, ["schema", "error"]);
    assert_eq!(doc["schema"], "sendrook.run/1");
    assert_eq!(doc["error"]["code"], "run.folder_not_found");
    assert!(!fx.cwd.path().join("sendrook-reports").exists());
}

#[cfg(unix)]
#[test]
fn ac19_f_cancelled_run_still_writes_the_report() {
    let fx = Shop::new();
    let c = fx.tmp.path().join("c.json");
    let (out, _) = fx.interrupted(&[
        "run",
        &fx.path(SLOW),
        "--reporter-json-export",
        &c.to_string_lossy(),
    ]);
    assert_eq!(out.status.code(), Some(130), "stderr: {}", stderr(&out));
    assert_eq!(read_json(&c)["cancelled"], true);
}

#[test]
fn ac19_h_bail_report_is_stopped() {
    let fx = Shop::new();
    let b = fx.tmp.path().join("b.json");
    let out = fx.run(&[
        &fx.path(BROKEN),
        "--bail",
        "--reporter-json-export",
        &b.to_string_lossy(),
    ]);
    assert_eq!(out.status.code(), Some(1), "stderr: {}", stderr(&out));
    let doc = read_json(&b);
    assert_eq!(doc["stopped"], true);
    let items = json_items(&doc);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["name"], "Missing");
}
